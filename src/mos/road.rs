//! Stream the all-station forecast, retaining only requested stations.
use super::*;
use bzip2::read::MultiBzDecoder;
use std::io::{BufRead, BufReader, Read};

pub(super) const DIRECTORY: &str =
    "https://opendata.dwd.de/weather/local_forecasts/swsmos/swsKatalog.csv.bz2";
const HEADER: &str =
    "ID;Lat;Lon;YYYYMMDDHHmm;TL;TLSTA;RRL1c;RRS1c;RR6;WWL6;WWS3;RRS3c;R650;RC;TS;TD";

pub(super) fn directory(raw: &[u8]) -> Result<Vec<Station>> {
    let mut b = vec![];
    MultiBzDecoder::new(raw).take(1048577).read_to_end(&mut b)?;
    ensure!(
        b.len() <= 1048576 && b.starts_with(b"Kennung;Name;"),
        "unexpected road station catalog"
    );
    let text: String = b.into_iter().map(char::from).collect();
    let mut records = vec![];
    for line in text.lines().skip(1).filter(|l| !l.is_empty()) {
        let c: Vec<_> = line.split(';').collect();
        ensure!(c.len() == 9 && code(c[0], 4), "invalid road station record");
        let number = |s: &str| s.trim().replace(',', ".").parse::<f64>();
        let (y, x) = (number(c[4])?, number(c[5])?);
        coordinates(y, x)?;
        records.push(Station {
            id: c[0].into(),
            name: Some(c[1].trim().into()),
            latitude: Some(y),
            longitude: Some(x),
            elevation_m: if c[6].trim().is_empty() {
                None
            } else {
                Some(number(c[6])?)
            },
            ..Default::default()
        });
    }
    ensure!(!records.is_empty(), "empty road station directory");
    Ok(records)
}

fn stamp(s: &str) -> Result<DateTime<Utc>> {
    Ok(chrono::NaiveDateTime::parse_from_str(s, "%Y%m%d%H%M")?.and_utc())
}
fn line(input: &mut impl BufRead, buf: &mut String) -> Result<bool> {
    buf.clear();
    let n = input.take(1025).read_line(buf)?;
    ensure!(n <= 1024, "oversized SWSMOS line");
    Ok(n != 0)
}

pub(super) fn decode(raw: &[u8], ids: &[String], near: Option<(f64, f64)>) -> Result<Forecast> {
    let mut input = BufReader::new(MultiBzDecoder::new(raw)).take((MAX_BYTES + 1) as u64);
    let mut buf = String::new();
    ensure!(
        line(&mut input, &mut buf)? && buf.trim_end() == HEADER,
        "unexpected SWSMOS columns"
    );
    line(&mut input, &mut buf)?;
    let run = stamp(buf.trim_end())?;
    let mut records = BTreeMap::<String, (Series, Vec<DateTime<Utc>>)>::new();
    let mut closest = f64::INFINITY;
    let mut last = String::new();
    let mut keep = false;
    let mut seen = HashSet::new();
    while line(&mut input, &mut buf)? {
        let mut c = buf.trim_end().split(';');
        let id = c.next().context("missing station")?;
        if last != id {
            ensure!(
                code(id, 4) && seen.len() < 20000 && seen.insert(id.to_owned()),
                "invalid or repeated SWSMOS block"
            );
            last.clear();
            last.push_str(id);
            let y = c.next().context("missing latitude")?.parse::<f64>()?;
            let x = c.next().context("missing longitude")?.parse::<f64>()?;
            coordinates(y, x)?;
            keep = if let Some(p) = near {
                let d = stations::km(p, y, x);
                if d < closest {
                    closest = d;
                    records.clear();
                    true
                } else {
                    false
                }
            } else {
                ids.iter().any(|s| s == id)
            };
            if keep {
                let station = Station {
                    id: id.into(),
                    latitude: Some(y),
                    longitude: Some(x),
                    ..Default::default()
                };
                records.insert(
                    id.into(),
                    (
                        Series {
                            station,
                            fields: BTreeMap::new(),
                        },
                        vec![],
                    ),
                );
            }
        } else if keep {
            let s = &records[id].0.station;
            ensure!(
                c.next().and_then(|v| v.parse().ok()) == s.latitude
                    && c.next().and_then(|v| v.parse().ok()) == s.longitude,
                "inconsistent SWSMOS position"
            );
        }
        if !keep {
            continue;
        }
        let (series, times) = records.get_mut(id).context("missing SWSMOS station")?;
        ensure!(times.len() < 512, "too many SWSMOS steps");
        times.push(stamp(c.next().context("missing forecast time")?)?);
        for key in HEADER.split(';').skip(4) {
            let unit = match key {
                "TL" | "TLSTA" | "TS" | "TD" => "degC",
                "WWL6" | "WWS3" | "R650" => "%",
                "RC" => "code",
                _ => "mm",
            };
            let column = series.fields.entry(key.into()).or_insert_with(|| Column {
                unit: Some(unit),
                present: 0,
                values: vec![],
            });
            let s = c.next().context("short SWSMOS record")?;
            column.values.push(if s == "---" {
                Value::Null
            } else {
                let v = s.parse::<f64>()?;
                ensure!(v.is_finite(), "non-finite SWSMOS value");
                Value::from(v)
            });
        }
        ensure!(c.next().is_none(), "unexpected SWSMOS field");
    }
    ensure!(input.limit() > 0, "SWSMOS expansion exceeds 64 MiB");
    let mut valid = vec![];
    let mut series = vec![];
    let order = if near.is_some() {
        records.keys().cloned().collect()
    } else {
        ids.to_vec()
    };
    for id in order {
        let (s, t) = records
            .remove(&id)
            .with_context(|| format!("no SWSMOS forecast for {id}"))?;
        if valid.is_empty() {
            valid = t
        } else {
            ensure!(valid == t, "unaligned SWSMOS time axes");
        }
        series.push(s);
    }
    Ok(Forecast {
        run,
        valid,
        series,
        inputs: BTreeMap::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn archive(text: &str) -> Vec<u8> {
        let mut data = vec![];
        bzip2::read::BzEncoder::new(text.as_bytes(), bzip2::Compression::fast())
            .read_to_end(&mut data)
            .unwrap();
        data
    }
    #[test]
    fn road_sites_missing_data_and_time_alignment() {
        let text = format!(
            "{HEADER}\n202612210200\nA006;54;8;202612210300;4;---;0;0;0;0;0;0;0;1;3;2\nV689;49;11;202612210300;2;0;0;0;0;0;0;0;0;1;1;0\n"
        );
        let ids = ["V689".into(), "A006".into()];
        let f = decode(&archive(&text), &ids, None).unwrap();
        assert_eq!(f.series[0].station.id, "V689");
        assert_eq!(f.series[1].fields["TLSTA"].values, [Value::Null]);
        assert_eq!(
            decode(&archive(&text), &[], Some((54., 8.)))
                .unwrap()
                .series[0]
                .station
                .id,
            "A006"
        );
        assert!(
            decode(
                &archive(&text.replace("11;2026122103", "11;2026122104")),
                &ids,
                None
            )
            .is_err()
        );
        assert!(decode(&archive(&text), &["BAD1".into()], None).is_err());
        assert_eq!(
            directory(&archive(
                "Kennung;Name;\nA006;Boeglum;1;1;54,889156;8,908735;2;;\n"
            ))
            .unwrap()[0]
                .longitude,
            Some(8.908735)
        );
    }
}
