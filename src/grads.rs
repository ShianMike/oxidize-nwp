//! Point reads for the public CPTEC GrADS grids. Interpret only the binary
//! layouts used by these products. Descriptor contents never select a URL.
use crate::{
    Client, Format, Query,
    geo::{nearest, wrap},
};
use anyhow::{Context, Result, bail, ensure};
use chrono::{DateTime, NaiveDateTime, Utc};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Field {
    pub name: String,
    /// Zero denotes a single two-dimensional field.
    pub levels: usize,
    pub description: String,
}

#[derive(Debug, Serialize)]
pub struct Sample {
    pub field: String,
    pub latitude: f64,
    pub longitude: f64,
    pub level: Option<f64>,
    pub value: Option<f32>,
    pub byte_offset: u64,
    pub object_bytes: u64,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub descriptor: String,
    pub valid_time: DateTime<Utc>,
    pub width: usize,
    pub height: usize,
    pub levels: Vec<f64>,
    pub fields: Vec<Field>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sample: Option<Sample>,
}

#[derive(Default)]
struct Layout {
    x: Vec<f64>,
    y: Vec<f64>,
    z: Vec<f64>,
    steps: usize,
    step: usize,
    fields: Vec<Field>,
    sequential: bool,
    big_endian: bool,
    yrev: bool,
    undef: f32,
}

fn axis(args: &[&str], lines: &mut std::str::Lines<'_>) -> Result<Vec<f64>> {
    ensure!(args.len() >= 3, "invalid axis declaration");
    let n = args[1].parse::<usize>()?;
    ensure!((1..=65536).contains(&n), "unsupported axis size");
    let values: Vec<f64> = match args[2].to_ascii_lowercase().as_str() {
        "linear" => {
            ensure!(args.len() == 5, "invalid linear axis");
            let origin = args[3].parse::<f64>()?;
            let increment = args[4].parse::<f64>()?;
            (0..n).map(|i| origin + increment * i as f64).collect()
        }
        "levels" => {
            let mut v = args[3..]
                .iter()
                .map(|s| s.parse::<f64>())
                .collect::<Result<Vec<_>, _>>()?;
            while v.len() < n {
                for token in lines
                    .next()
                    .context("incomplete coordinate axis")?
                    .split_whitespace()
                {
                    v.push(token.parse()?);
                }
            }
            v
        }
        other => bail!("unsupported axis type {other}"),
    };
    ensure!(
        values.len() == n && values.iter().all(|x| x.is_finite()),
        "invalid coordinate axis"
    );
    Ok(values)
}

impl Layout {
    fn parse(text: &str, filename: &str, valid: DateTime<Utc>) -> Result<Self> {
        let mut grid = Self {
            undef: f32::NAN,
            ..Default::default()
        };
        let mut matched = false;
        let mut lines = text.lines();
        while let Some(line) = lines.next() {
            let args: Vec<_> = line.split_whitespace().collect();
            if args.is_empty() || args[0].starts_with('*') {
                continue;
            }
            let value = *args.get(1).context("missing GrADS directive value")?;
            match args[0].to_ascii_lowercase().as_str() {
                "dset" => matched = value.strip_prefix('^') == Some(filename),
                "title" => (),
                "undef" => grid.undef = value.parse()?,
                "options" => {
                    for opt in &args[1..] {
                        match opt.to_ascii_lowercase().as_str() {
                            "sequential" => grid.sequential = true,
                            "big_endian" => grid.big_endian = true,
                            "little_endian" => grid.big_endian = false,
                            "yrev" => grid.yrev = true,
                            _ => bail!("unsupported GrADS option {opt}"),
                        }
                    }
                }
                "xdef" => grid.x = axis(&args, &mut lines)?,
                "ydef" => grid.y = axis(&args, &mut lines)?,
                "zdef" => grid.z = axis(&args, &mut lines)?,
                "tdef" => {
                    ensure!(
                        args.len() == 5 && args[2].eq_ignore_ascii_case("linear"),
                        "invalid time axis"
                    );
                    grid.steps = value.parse()?;
                    let start = args[3].to_ascii_uppercase();
                    let start = if start.contains(':') {
                        start
                    } else {
                        start.replace('Z', ":00Z")
                    };
                    let start = NaiveDateTime::parse_from_str(&start, "%H:%MZ%d%b%Y")?.and_utc();
                    let delta = valid - start;
                    if grid.steps == 1 {
                        ensure!(delta.is_zero(), "wrong time for GrADS file");
                    } else {
                        let hours = args[4]
                            .to_ascii_lowercase()
                            .strip_suffix("hr")
                            .context("expected hourly time spacing")?
                            .parse::<i64>()?;
                        ensure!(
                            hours > 0
                                && delta.num_hours() >= 0
                                && delta.num_hours() % hours == 0
                                && delta.num_seconds() % 3600 == 0,
                            "time not on forecast axis"
                        );
                        grid.step = (delta.num_hours() / hours).try_into()?;
                    }
                }
                "vars" => {
                    let n = value.parse::<usize>()?;
                    ensure!((1..=4096).contains(&n), "unsupported field count");
                    for _ in 0..n {
                        let mut row = lines
                            .next()
                            .context("missing field row")?
                            .split_whitespace();
                        let name = row.next().context("missing field name")?.to_owned();
                        let levels = row.next().context("missing level count")?.parse()?;
                        ensure!(
                            levels <= grid.z.len() && row.next() == Some("99"),
                            "unsupported encoding for {name}"
                        );
                        grid.fields.push(Field {
                            name,
                            levels,
                            description: row.collect::<Vec<_>>().join(" "),
                        });
                    }
                    ensure!(
                        lines
                            .next()
                            .is_some_and(|s| s.trim().eq_ignore_ascii_case("endvars")),
                        "incomplete field table"
                    );
                    break;
                }
                key => bail!("unsupported GrADS directive {key}"),
            }
        }
        ensure!(
            matched
                && grid.undef.is_finite()
                && !grid.x.is_empty()
                && !grid.y.is_empty()
                && !grid.z.is_empty()
                && grid.step < grid.steps
                && !grid.fields.is_empty(),
            "incomplete or mismatched GrADS descriptor"
        );
        Ok(grid)
    }

    fn locate(&self, name: &str, level: usize, lat: f64, lon: f64) -> Result<Sample> {
        ensure!(
            (-90.0..=90.0).contains(&lat) && (-180.0..=360.0).contains(&lon),
            "invalid coordinates"
        );
        let x = nearest(&self.x, lon, true)?;
        let y = nearest(&self.y, lat, false)?;
        let row = if self.yrev { self.y.len() - 1 - y } else { y };
        let i = self
            .fields
            .iter()
            .position(|v| v.name.eq_ignore_ascii_case(name))
            .with_context(|| format!("unknown field {name}, omit --field to list variables"))?;
        let field = &self.fields[i];
        ensure!(
            level < field.levels.max(1),
            "level index outside selected field"
        );
        let planes = |fields: &[Field]| fields.iter().map(|f| f.levels.max(1) as u64).sum::<u64>();
        let stride =
            self.x.len() as u64 * self.y.len() as u64 * 4 + if self.sequential { 8 } else { 0 };
        let step_bytes = stride
            .checked_mul(planes(&self.fields))
            .context("GrADS record size overflow")?;
        let object_bytes = step_bytes
            .checked_mul(self.steps as u64)
            .context("GrADS file size overflow")?;
        let byte_offset = self.step as u64 * step_bytes
            + (planes(&self.fields[..i]) + level as u64) * stride
            + if self.sequential { 4 } else { 0 }
            + (row as u64 * self.x.len() as u64 + x as u64) * 4;
        Ok(Sample {
            field: field.name.clone(),
            latitude: self.y[y],
            longitude: wrap(self.x[x]),
            level: (field.levels > 0).then(|| self.z[level]),
            value: None,
            byte_offset,
            object_bytes,
        })
    }
}

impl Client {
    /// List a CPTEC grid's fields or read one float using a four-byte range.
    /// The selection tuple is (field name, zero-based vertical index, latitude, longitude).
    pub async fn grads(
        &self,
        q: &Query,
        selection: Option<(&str, usize, f64, f64)>,
    ) -> Result<Report> {
        let q = q.normalized()?;
        let src = q.resolve()?.into_iter().next().context("missing source")?;
        ensure!(
            src.name == "cptec" && src.format == Format::Grads,
            "expected a CPTEC GrADS grid"
        );
        let filename = src.url.rsplit('/').next().context("missing filename")?;
        let stem = src
            .url
            .strip_suffix(".dat")
            .or_else(|| src.url.strip_suffix(".gra"))
            .unwrap_or(&src.url);
        let descriptor = format!("{stem}.ctl");
        let valid_time = q.valid_time()?;
        let layout = Layout::parse(&self.text(&descriptor).await?, filename, valid_time)?;
        let sample = if let Some((name, level, lat, lon)) = selection {
            let mut s = layout.locate(name, level, lat, lon)?;
            let (data, size, _) = self
                .read_window(&src.url, s.byte_offset, s.byte_offset + 3, false)
                .await?;
            ensure!(
                size == s.object_bytes,
                "data file length disagrees with GrADS descriptor"
            );
            let raw: [u8; 4] = data
                .try_into()
                .map_err(|_| anyhow::anyhow!("expected a four-byte float"))?;
            let value = if layout.big_endian {
                f32::from_be_bytes(raw)
            } else {
                f32::from_le_bytes(raw)
            };
            if value.is_finite() && value != layout.undef {
                s.value = Some(value);
            }
            Some(s)
        } else {
            None
        };
        Ok(Report {
            descriptor,
            valid_time,
            width: layout.x.len(),
            height: layout.y.len(),
            levels: layout.z,
            fields: layout.fields,
            sample,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const CONTROL: &str = "dset ^a.dat\noptions sequential big_endian yrev\nundef -999\nxdef 3 linear 0 1\nydef 2 levels\n10 20\nzdef 2 levels 1000 500\ntdef 2 linear 00:00Z31Dec2025 6hr\nvars 2\ns 0 99 surface\nt 2 99 temperature\nendvars";
    #[test]
    fn record_markers_reversed_rows_and_levels() {
        let time = "2025-12-31T06:00:00Z".parse().unwrap();
        let grid = Layout::parse(CONTROL, "a.dat", time).unwrap();
        let sample = grid.locate("T", 1, 10., 2.).unwrap();
        assert_eq!(sample.object_bytes, 6 * 32);
        assert_eq!(sample.byte_offset, 5 * 32 + 4 + 5 * 4);
        assert_eq!(sample.level, Some(500.));
        assert!(grid.locate("s", 1, 10., 2.).is_err());
        assert!(grid.locate("s", 0, -30., 2.).is_err());
        assert!(Layout::parse(CONTROL, "b.dat", time).is_err());
        assert!(Layout::parse(&CONTROL.replace("yrev", "template"), "a.dat", time).is_err());
        assert!(Layout::parse(CONTROL, "a.dat", time + chrono::Duration::hours(6)).is_err());
    }
}
