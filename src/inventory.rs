//! Parse provider inventories and plan minimal, ordered HTTP byte ranges.
use anyhow::{Context, Result, bail, ensure};
use regex::Regex;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Field {
    pub variable: String,
    pub level: String,
    pub offset: u64,
    /// Unknown for the last record of a plain text inventory.
    pub length: Option<u64>,
    pub description: String,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ByteRange {
    pub start: u64,
    /// Inclusive, or through EOF when absent.
    pub end: Option<u64>,
}

impl ByteRange {
    pub fn header(&self) -> String {
        match self.end {
            Some(end) => format!("bytes={}-{end}", self.start),
            None => format!("bytes={}-", self.start),
        }
    }

    pub fn size(&self) -> Option<u64> {
        self.end?.checked_sub(self.start)?.checked_add(1)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Inventory {
    pub fields: Vec<Field>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Plan {
    pub matches: usize,
    pub ranges: Vec<ByteRange>,
    pub bytes: Option<u64>,
}

impl Plan {
    /// Resolve a trailing open-ended range with a probed object length and
    /// check that the inventory offsets fit this particular object.
    pub fn bytes_for_object(&self, size: u64) -> Result<u64> {
        self.ranges.iter().try_fold(0u64, |sum, range| {
            ensure!(
                range.start < size && range.end.is_none_or(|end| end >= range.start && end < size),
                "inventory range outside object of {size} bytes"
            );
            sum.checked_add(range.size().unwrap_or(size - range.start))
                .context("range size overflow")
        })
    }
}

fn value(v: &serde_json::Value, key: &str) -> String {
    match &v[key] {
        serde_json::Value::Null => String::new(),
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn json_field(line: &str) -> Result<Field> {
    let v: serde_json::Value = serde_json::from_str(line)?;
    json_record(&v, line)
}

fn json_record(v: &serde_json::Value, line: &str) -> Result<Field> {
    let offset: u64 = value(v, "_offset").parse().context("invalid _offset")?;
    let length: u64 = value(v, "_length").parse().context("invalid _length")?;
    ensure!(
        length > 0 && offset.checked_add(length).is_some(),
        "invalid message length"
    );
    let variable = value(v, "param");
    ensure!(!variable.is_empty(), "missing param");
    let level = [value(v, "levelist"), value(v, "levtype")]
        .join(" ")
        .trim()
        .to_owned();
    let description = format!(
        ":{variable}:{level}:step={}:type={}:number={}: {line}",
        value(v, "step"),
        value(v, "type"),
        value(v, "number")
    );
    Ok(Field {
        variable,
        level,
        offset,
        length: Some(length),
        description,
    })
}

fn text_field(line: &str) -> Result<Field> {
    let mut cols = line.split(':');
    let id = cols.next().unwrap_or_default();
    ensure!(
        id.split('.').all(|v| v.parse::<u64>().is_ok()),
        "invalid record id"
    );
    let offset = cols.next().context("missing offset")?.parse()?;
    let date = cols.next().context("missing date")?;
    ensure!(
        date.starts_with("d=") || date.starts_with("D="),
        "missing reference date"
    );
    let variable = cols
        .next()
        .filter(|v| !v.is_empty())
        .context("missing variable")?
        .to_owned();
    // The original wgrib inventory puts GRIB1 PDS keys before the level.
    let level = cols
        .find(|s| {
            !["kpds5=", "kpds6=", "kpds7=", "TR=", "P1=", "P2=", "TimeU="]
                .iter()
                .any(|prefix| s.starts_with(prefix))
        })
        .context("missing level")?
        .to_owned();
    Ok(Field {
        offset,
        length: None,
        variable,
        level,
        description: line.to_owned(),
    })
}

// Certain AIFS statistics files concatenate three independently indexed
// GRIB streams. The caller must validate each boundary against the object.
pub(crate) struct Segments {
    pub inventory: Inventory,
    pub headers: Vec<(u64, u64)>,
    pub bytes: u64,
}

pub(crate) fn aifs_segments(input: &str) -> Result<Segments> {
    let mut fields = Vec::new();
    let mut headers = Vec::new();
    let mut base = 0;
    let mut bytes = 0u64;
    let mut run = None;
    for line in input.lines().filter(|line| !line.trim().is_empty()) {
        let mut v: serde_json::Value = serde_json::from_str(line)?;
        let stamp = (value(&v, "date"), value(&v, "time"));
        ensure!(
            v["model"] == "aifs-ens"
                && v["stream"] == "enfo"
                && !stamp.0.is_empty()
                && !stamp.1.is_empty()
                && *run.get_or_insert_with(|| stamp.clone()) == stamp,
            "mixed AIFS index"
        );
        let offset: u64 = value(&v, "_offset").parse()?;
        if offset == 0 {
            base = bytes;
            headers.push((base, value(&v, "_length").parse()?));
        }
        ensure!(
            offset == bytes - base
                && (1..=3).contains(&headers.len())
                && v["type"] == ["em", "ep", "es"][headers.len() - 1],
            "invalid AIFS segment"
        );
        v["_offset"] = bytes.into();
        let field = json_record(&v, &v.to_string())?;
        let length = field.length.context("missing AIFS message length")?;
        ensure!(length >= 20, "short AIFS message");
        bytes = bytes.checked_add(length).context("AIFS index overflow")?;
        fields.push(field);
    }
    ensure!(headers.len() == 3, "incomplete AIFS segments");
    Ok(Segments {
        inventory: Inventory { fields },
        headers,
        bytes,
    })
}

impl Inventory {
    /// Accept wgrib2 text and ECMWF newline-delimited JSON. A broken row invalidates
    /// the inventory because it could otherwise extend the preceding field.
    pub fn parse(input: &str) -> Result<Self> {
        let mut fields = Vec::new();
        let json = input.trim_start().starts_with('{');
        for (i, line) in input.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let item = if json {
                json_field(line)
            } else {
                text_field(line)
            };
            fields.push(item.with_context(|| format!("invalid inventory row {}", i + 1))?);
        }
        ensure!(!fields.is_empty(), "empty inventory");
        // Some JSON indexes are ordered by parameter rather than byte offset.
        if json {
            fields.sort_by_key(|f| f.offset);
        }
        let mut next = None;
        for i in (0..fields.len() - 1).rev() {
            let (before, after) = fields.split_at_mut(i + 1);
            let field = &mut before[i];
            let other = &after[0];
            if field.offset > other.offset {
                bail!("decreasing offset at row {}", i + 2);
            }
            if field.offset < other.offset {
                next = Some(other.offset);
            } else if json {
                ensure!(field.length == other.length, "conflicting record lengths");
            }
            if let Some(bound) = next {
                let gap = bound - field.offset;
                if let Some(length) = field.length {
                    ensure!(length <= gap, "overlapping inventory records");
                } else {
                    field.length = Some(gap);
                }
            }
        }
        Ok(Self { fields })
    }

    pub fn select<'a>(&'a self, pattern: &str) -> Result<Vec<&'a Field>> {
        let re = Regex::new(pattern).context("invalid field regex")?;
        Ok(self
            .fields
            .iter()
            .filter(|f| re.is_match(&f.description))
            .collect())
    }

    /// Select against the complete inventory before coalescing adjacent messages.
    pub fn plan(&self, pattern: &str) -> Result<Plan> {
        ensure!(
            !pattern.trim().is_empty(),
            "empty match pattern, omit it to download the whole file"
        );
        let fields = self.select(pattern)?;
        ensure!(
            !fields.is_empty(),
            "no fields matched {pattern:?} in {} records",
            self.fields.len()
        );
        let mut ranges: Vec<ByteRange> = Vec::new();
        for f in &fields {
            let end = match f.length {
                Some(n) => Some(
                    n.checked_sub(1)
                        .and_then(|d| f.offset.checked_add(d))
                        .context("invalid range")?,
                ),
                None => None,
            };
            if let Some(prev) = ranges.last_mut() {
                if prev.end.is_none_or(|v| f.offset <= v) {
                    continue;
                }
                if prev.end.and_then(|v| v.checked_add(1)) == Some(f.offset) {
                    prev.end = end;
                    continue;
                }
            }
            ranges.push(ByteRange {
                start: f.offset,
                end,
            });
        }
        let bytes = ranges
            .iter()
            .try_fold(0u64, |n, r| n.checked_add(r.size()?));
        Ok(Plan {
            matches: fields.len(),
            ranges,
            bytes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SAMPLE: &str = "1:0:d=2025010100:TMP:surface:\r\n2.1:20:d=2025010100:UGRD:500 mb:\n2.2:20:d=2025010100:VGRD:500 mb:\n3:50:d=2025010100:TCDC:cloud:\n4:70:d=2025010100:TMP:2 m:";
    #[test]
    fn resolve_last_range_without_fetching_it() {
        let plan = Inventory::parse(SAMPLE).unwrap().plan(":TMP:").unwrap();
        assert_eq!(plan.bytes, None);
        assert_eq!(plan.bytes_for_object(81).unwrap(), 31);
        assert!(plan.bytes_for_object(70).is_err());
        assert!(plan.bytes_for_object(19).is_err());
    }

    #[test]
    fn grib1_skips_pds_keys_and_preserves_raw_inventory() {
        let row =
            "1:0:d=26121800:topo:kpds5=132:kpds6=1:kpds7=0:TR=0:P1=0:P2=0:TimeU=11:sfc:anl:NAve=0";
        let inv = Inventory::parse(row).unwrap();
        assert_eq!(inv.fields[0].level, "sfc");
        assert_eq!(inv.fields[0].description, row);
    }

    #[test]
    fn groups_share_offsets_and_merge() {
        let inv = Inventory::parse(SAMPLE).unwrap();
        let p = inv.plan("surface|GRD").unwrap();
        assert_eq!((p.bytes, p.matches, p.ranges.len()), (Some(50), 3, 1));
        assert_eq!(inv.plan("UGRD").unwrap().ranges[0].header(), "bytes=20-49");
        let p = inv.plan("TMP").unwrap();
        assert_eq!(p.bytes, None);
        assert_eq!(p.ranges[1].header(), "bytes=70-");
        assert!(inv.plan("notthere").is_err());
        assert!(inv.plan("[").is_err());
        assert!(inv.plan("").is_err());
    }

    #[test]
    fn json_is_sorted_with_explicit_gaps() {
        let sample = r#"{"param":"2t","_offset":50,"_length":20}
{"param":"t","levelist":"500","levtype":"pl","_offset":"0","_length":"35"}"#;
        let inv = Inventory::parse(sample).unwrap();
        assert_eq!(inv.fields[0].level, "500 pl");
        let p = inv.plan(":t:|:2t:").unwrap();
        assert_eq!((p.ranges.len(), p.bytes), (2, Some(55)));
        assert_eq!(p.ranges[1].header(), "bytes=50-69");
    }

    #[test]
    fn only_known_contiguous_aifs_sections_can_be_rebased() {
        let row = |t: &str, offset: u64| {
            serde_json::json!({"param":"2t","model":"aifs-ens","type":t,"date":"20261218","time":"0000","stream":"enfo","_offset":offset,"_length":32}).to_string()
        };
        let good = [row("em", 0), row("em", 32), row("ep", 0), row("es", 0)].join("\n");
        assert!(Inventory::parse(&good.replace(&row("ep", 0), &row("ep", 5))).is_err());
        let inv = aifs_segments(&good).unwrap();
        assert_eq!(inv.bytes, 128);
        assert_eq!(inv.inventory.fields[3].offset, 96);
        for bad in [
            good.replace(&row("em", 32), &row("em", 31)),
            good.replace(&row("ep", 0), &row("em", 0)),
            good.replacen("20261218", "20261219", 1),
            good.replace(&row("es", 0), ""),
        ] {
            assert!(aifs_segments(&bad).is_err());
        }
    }

    #[test]
    fn rejects_malformed_and_out_of_order() {
        for s in [
            "",
            "html",
            "1:2:d=x:T:x\n2:1:d=x:T:y",
            r#"{"param":"x","_length":1,"_offset":18446744073709551615}"#,
        ] {
            assert!(Inventory::parse(s).is_err());
        }
    }
}
