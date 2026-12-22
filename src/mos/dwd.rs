//! Parse one XML token at a time. The hourly feed can expand to hundreds of
//! megabytes. Skip values for unrelated sites and bound the active placemark.
use super::{Column, Forecast, Series, Station, code, stations::km};
use anyhow::{Context, Result, bail, ensure};
use chrono::{DateTime, Utc};
use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    io::{BufReader, Read},
};

// Selected native units from DWD's weather/lib/MetElementDefinition.xml.
fn unit(k: &str) -> Option<&'static str> {
    Some(match k {
        "TTT" | "Td" | "TX" | "TN" | "T5cm" | "TG" | "TM" | "E_TTT" | "E_Td" => "K",
        "PPPP" | "QNH" | "E_PPP" => "Pa",
        "DD" | "E_DD" => "deg",
        "FF" | "FX1" | "FX3" | "FXh" | "E_FF" => "m/s",
        "RR1c" | "RR1" | "RR3c" | "RR3" | "RRS1c" | "RRS3c" | "RR6" | "RR6c" | "PEvap" | "RRh"
        | "RRhc" | "RRL1c" | "RRd" | "RRdc" => "kg/m2",
        "VV" | "H_BsC" | "Sa3" | "Sa6" | "Sah" | "Sad" | "SnCv" => "m",
        "RadS3" | "Rad1h" | "RadL3" => "kJ/m2",
        "SunD1" | "DRR1" | "SunD" | "SunD3" => "s",
        "ww" | "ww3" | "W1W2" | "WPc11" | "WPc31" | "WPc61" | "WPch1" | "WPcd1" => "code",
        "N" | "Neff" | "N05" | "Nl" | "Nm" | "Nh" | "Nlm" | "FXh25" | "FXh40" | "FXh55"
        | "FX625" | "FX640" | "FX655" | "VV10" | "RSunD" | "PSd00" | "PSd30" | "PSd60"
        | "RRad1" | "R600" | "R602" | "R610" | "R650" | "Rh00" | "Rh02" | "Rh10" | "Rh50"
        | "Rd00" | "Rd02" | "Rd10" | "Rd50" | "R101" | "R102" | "R103" | "R105" | "R107"
        | "R110" | "R120" | "R130" | "R150" | "RR1o1" | "RR1w1" | "RR1u1" | "Sa605" | "Sa610"
        | "Sa620" | "Sah05" | "Sah10" | "Sah30" | "Sad10" | "Sad30" | "Sad50" => "%",
        _ if k.starts_with("ww") && k.as_bytes().get(2).is_some_and(u8::is_ascii_alphabetic) => "%",
        _ => return None,
    })
}

fn attribute(e: &BytesStart<'_>, name: &str) -> Result<String> {
    let attr = e
        .try_get_attribute(name)?
        .with_context(|| format!("missing {name}"))?;
    let value = attr.value.as_ref();
    ensure!((1..=80).contains(&value.len()), "invalid {name}");
    Ok(value.to_owned())
}

#[derive(Default)]
struct Site {
    station: Station,
    raw: BTreeMap<String, Vec<u8>>,
    selected: bool,
}

impl Site {
    fn series(self, n: usize) -> Result<Series> {
        ensure!(
            !self.raw.is_empty(),
            "no MOSMIX fields for {}",
            self.station.id
        );
        let mut fields = BTreeMap::new();
        for (field, raw) in self.raw {
            let mut values = Vec::with_capacity(n);
            for token in std::str::from_utf8(&raw)?.split_ascii_whitespace() {
                if token == "-" {
                    values.push(Value::Null);
                } else {
                    let v = token
                        .parse::<f64>()
                        .with_context(|| format!("invalid value in {field}"))?;
                    ensure!(v.is_finite(), "nonfinite {field}");
                    values.push(Value::from(v));
                }
            }
            ensure!(values.len() == n, "wrong number of time steps in {field}");
            let col = Column {
                unit: unit(&field),
                present: 0,
                values,
            };
            fields.insert(field, col);
        }
        Ok(Series {
            station: self.station,
            fields,
        })
    }
}

pub(super) fn decode(
    raw: &[u8],
    ids: &[String],
    near: Option<(f64, f64)>,
    multi: bool,
) -> Result<Forecast> {
    crate::single_zip::decode(
        raw,
        b".kml",
        if multi {
            1024 * 1024 * 1024
        } else {
            2 * 1024 * 1024
        },
        |input| parse(input, ids, near, multi),
    )
}

fn parse(
    input: &mut dyn Read,
    ids: &[String],
    near: Option<(f64, f64)>,
    multi: bool,
) -> Result<Forecast> {
    let decoder = quick_xml::encoding::DecodingReader::new(BufReader::with_capacity(65536, input));
    let mut reader = Reader::from_reader(decoder.take(0));
    reader.config_mut().trim_text(true);
    let mut buf = Vec::new();
    let mut run = None;
    let mut inputs = BTreeMap::new();
    let mut valid = Vec::new();
    let mut series = BTreeMap::new();
    let mut nearest = None;
    let mut distance = f64::INFINITY;
    let mut site = None;
    let mut count = 0;
    let mut name = String::new();
    let mut stack: Vec<String> = Vec::new();
    let mut complete = false;

    loop {
        buf.clear();
        reader.get_mut().set_limit(65536);
        match reader.read_event_into(&mut buf)? {
            Event::Decl(d) => {
                if let Some(enc) = d.encoding() {
                    let enc = enc?;
                    let latin1 = enc.eq_ignore_ascii_case("ISO-8859-1");
                    ensure!(
                        latin1 || enc.eq_ignore_ascii_case("UTF-8"),
                        "unknown KML encoding"
                    );
                    reader
                        .get_mut()
                        .get_mut()
                        .set_encoding(d.encoder().context("unsupported KML character set")?);
                }
            }
            Event::Start(e) => {
                ensure!(!complete && stack.len() < 32, "invalid KML document");
                let tag = e.local_name();
                ensure!(!stack.is_empty() || tag.as_ref() == "kml", "expected KML");
                match tag.as_ref() {
                    "Placemark" => {
                        ensure!(
                            site.is_none() && !valid.is_empty() && run.is_some(),
                            "unexpected MOSMIX placemark"
                        );
                        site = Some(Site::default());
                        count += 1;
                    }
                    "Forecast" if site.as_ref().is_some_and(|s: &Site| s.selected) => {
                        ensure!(name.is_empty(), "nested forecast");
                        name = attribute(&e, "dwd:elementName")?;
                    }
                    _ => {}
                }
                stack.push(tag.as_ref().to_owned());
            }
            Event::Empty(e) if e.local_name().as_ref() == "Model" => {
                let k = attribute(&e, "dwd:name")?;
                let t = attribute(&e, "dwd:referenceTime")?.parse::<DateTime<Utc>>()?;
                ensure!(
                    inputs.len() < 32 && inputs.insert(k, t).is_none(),
                    "duplicate or excess input model"
                );
            }
            Event::Text(e) => {
                let raw = e.as_ref();

                let tag = stack.last().context("text outside KML")?.as_str();
                if let Some(s) = site.as_mut() {
                    match tag {
                        "name" => {
                            let id = raw.trim();
                            ensure!(
                                s.station.id.is_empty() && code(id, 4),
                                "invalid station code in KML"
                            );
                            s.selected = near.is_some() || ids.iter().any(|k| k == id);
                            s.station.id = id.into();
                        }
                        "description" if s.selected => {
                            let dst = s.station.name.get_or_insert_with(String::new);
                            ensure!(dst.len() + raw.len() <= 1024, "station name too long");
                            dst.push_str(raw);
                        }
                        "coordinates" if s.selected => {
                            let mut xyz = raw.split(',');
                            let mut number = || {
                                xyz.next()
                                    .context("missing coordinate")?
                                    .parse::<f64>()
                                    .context("invalid coordinate")
                            };
                            let (x, y, z) = (number()?, number()?, number()?);
                            crate::location::coordinates(y, x)?;
                            ensure!(
                                z.is_finite()
                                    && xyz.next().is_none()
                                    && s.station.latitude.is_none(),
                                "invalid station location"
                            );
                            s.station.longitude = Some(x);
                            s.station.latitude = Some(y);
                            s.station.elevation_m = Some(z);
                        }
                        "value" if s.selected => {
                            ensure!(
                                !name.is_empty()
                                    && s.raw.len() < 256
                                    && raw.len() <= 16384
                                    && s.raw
                                        .insert(std::mem::take(&mut name), raw.as_bytes().to_vec())
                                        .is_none(),
                                "duplicate, oversized or unnamed forecast"
                            );
                        }
                        _ => {}
                    }
                } else {
                    match tag {
                        "IssueTime" => {
                            ensure!(run.replace(raw.parse()?).is_none(), "multiple issue times")
                        }
                        "TimeStep" => {
                            ensure!(count == 0 && valid.len() < 512, "invalid MOSMIX time axis");
                            valid.push(raw.parse()?);
                        }
                        "DefaultUndefSign" => ensure!(raw == "-", "unknown missing value code"),
                        _ => {}
                    }
                }
            }
            Event::GeneralRef(e) => {
                ensure!(
                    stack.last().is_some_and(|s| s == "description"),
                    "unexpected XML reference"
                );
                if let Some(s) = site.as_mut().filter(|s| s.selected) {
                    let dst = s.station.name.get_or_insert_with(String::new);
                    ensure!(dst.len() < 1024, "station name too long");
                    let entity = format!("&{};", e.as_ref());
                    dst.push_str(&quick_xml::escape::unescape(&entity)?);
                }
            }
            Event::End(e) => {
                stack.pop().context("unexpected end tag")?;
                match e.local_name().as_ref() {
                    "kml" => complete = true,
                    "Forecast" => ensure!(name.is_empty(), "missing MOSMIX values"),
                    "Placemark" => {
                        let s = site.take().context("missing station")?;
                        ensure!(!s.station.id.is_empty(), "missing station code");
                        if s.selected {
                            let y = s.station.latitude.context("missing station coordinates")?;
                            let x = s.station.longitude.context("missing station coordinates")?;
                            if let Some(p) = near {
                                let d = km(p, y, x);
                                if d < distance {
                                    distance = d;
                                    nearest = Some(s);
                                }
                            } else {
                                let id = s.station.id.clone();
                                ensure!(
                                    series.insert(id, s.series(valid.len())?).is_none(),
                                    "duplicate station forecast"
                                );
                            }
                        }
                    }
                    _ => {}
                }
            }
            Event::DocType(_) | Event::CData(_) => bail!("unexpected KML content"),
            Event::Eof => break,
            _ => {}
        }
        ensure!(reader.get_ref().limit() > 0, "oversized KML token");
    }
    ensure!(
        complete && stack.is_empty() && (multi || count == 1),
        "incomplete or unexpected station file"
    );
    let series = if let Some(s) = nearest {
        vec![s.series(valid.len())?]
    } else {
        ids.iter()
            .map(|id| {
                series
                    .remove(id)
                    .with_context(|| format!("no MOSMIX forecast for station {id}"))
            })
            .collect::<Result<_>>()?
    };
    Ok(Forecast {
        run: run.context("missing MOSMIX issue")?,
        inputs,
        valid,
        series,
    })
}

// ICON point files encode only the day and hour. Reconstruct the freshest
// candidate across the month boundary, then check the complete issue in KML.
fn latest(listing: &str, prefix: &str, now: DateTime<Utc>) -> Result<DateTime<Utc>> {
    use chrono::{Duration, Timelike};
    let base = now
        .date_naive()
        .and_hms_opt(now.hour() / 12 * 12, 0, 0)
        .context("invalid current cycle")?
        .and_utc();
    for i in 0..8 {
        let issue = base - Duration::hours(i * 12);
        let link = format!("href=\"{prefix}{}.kmz\"", issue.format("%d%H%M"));
        if listing.contains(&link) {
            return Ok(issue);
        }
    }
    bail!("no recent direct ICON guidance for {prefix}")
}

impl crate::Client {
    pub(super) async fn icon_station_url(
        &self,
        model: &str,
        id: &str,
        run: Option<DateTime<Utc>>,
        budget: usize,
    ) -> Result<(String, DateTime<Utc>, usize)> {
        let (folder, tag, range) = match model {
            "dmo-icon" => ("icon", "gdmog", "078_1"),
            "dmo-icon-3h" => ("icon", "gdmog", "168_3"),
            "dmo-icon-eu" => ("icon-eu", "ldmog", "078_1"),
            _ => bail!("unknown ICON station product"),
        };
        let dir = format!(
            "https://opendata.dwd.de/weather/local_forecasts/dmo/{folder}/single_stations/{id}/kmz/"
        );
        let prefix = format!("ptp_{tag}_{id}_{range}_");
        let mut bytes = 0;
        let issue = if let Some(run) = run {
            run
        } else {
            let listing = self
                .bounded_body(&dir, None, budget.min(65536), "DWD station issues")
                .await?;
            bytes = listing.len();
            latest(std::str::from_utf8(&listing)?, &prefix, Utc::now())?
        };
        Ok((
            format!("{dir}{prefix}{}.kmz", issue.format("%d%H%M")),
            issue,
            bytes,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mos::Request;

    #[test]
    fn direct_latest_crosses_year_boundary() {
        let t = "2026-01-01T03:10:00Z".parse().unwrap();
        let listing = r#"<a href="ptp_311200.kmz">old</a><a href="ptp_310000.kmz">older</a><a href="ptp_011200.kmz">future</a>"#;
        assert_eq!(
            latest(listing, "ptp_", t).unwrap().to_rfc3339(),
            "2025-12-31T12:00:00+00:00"
        );
        assert!(latest(listing, "other_", t).is_err());
    }

    fn sample() -> Vec<u8> {
        let mut raw = br#"<?xml version="1.0" encoding="ISO-8859-1"?>
<kml:kml><dwd:IssueTime>2025-01-01T03:00:00Z</dwd:IssueTime>
<dwd:Model dwd:name="ICON" dwd:referenceTime="2025-01-01T00:00:00Z"/>
<dwd:TimeStep>2025-01-01T04:00:00Z</dwd:TimeStep>
<dwd:TimeStep>2025-01-01T05:00:00Z</dwd:TimeStep>
<kml:Placemark><kml:name>01001</kml:name><kml:coordinates>0,50,14</kml:coordinates>
<dwd:Forecast dwd:elementName="TTT"><dwd:value>272 273</dwd:value></dwd:Forecast></kml:Placemark>
<kml:Placemark><kml:name>Z901</kml:name><kml:description>ABC"#
            .to_vec();
        raw.push(0xe9);
        raw.extend_from_slice(
            br#"&amp;D</kml:description>
<dwd:Forecast dwd:elementName="TTT"><dwd:value>  0.0   - </dwd:value></dwd:Forecast>
<kml:coordinates>123,14,3</kml:coordinates>
</kml:Placemark></kml:kml>"#,
        );
        raw
    }

    #[test]
    fn hourly_selection_and_nearest() {
        let src = sample();
        let ids = ["Z901".into(), "01001".into()];
        let r = parse(&mut src.as_slice(), &ids, None, true).unwrap();
        assert!(r.inputs.contains_key("ICON"));
        assert_eq!(r.series[0].station.name.as_deref(), Some("ABC\u{e9}&D"));
        assert_eq!(r.series[1].fields["TTT"].values[1], 273.);
        let q = Request {
            near: Some((14., 123.)),
            max_distance_km: Some(0.1),
            inventory: true,
            ..Default::default()
        };
        let r = parse(&mut src.as_slice(), &[], q.near, true)
            .unwrap()
            .select(&q, "mosmix-s", String::new(), 0, 0)
            .unwrap();
        assert_eq!(r.series.len(), 1);
        assert_eq!(r.series[0].station.id, "Z901");
        assert_eq!(r.series[0].fields["TTT"].unit, Some("K"));
        assert_eq!(r.series[0].fields["TTT"].present, 1);
        assert!(r.series[0].fields["TTT"].values.is_empty());
        assert_eq!(r.hours, [1, 2]);
    }

    #[test]
    fn rejects_missing_site_or_incomplete_xml() {
        let mut src = sample();
        assert!(parse(&mut src.as_slice(), &["98429".into()], None, true).is_err());
        assert!(parse(&mut src.as_slice(), &["Z901".into()], None, false).is_err());
        assert!(parse(&mut &src[..src.len() - 9], &["Z901".into()], None, true).is_err());
        let i = src.windows(3).position(|v| v == b"0.0").unwrap();
        src[i..i + 3].fill(b' ');
        assert!(parse(&mut src.as_slice(), &["Z901".into()], None, true).is_err());
    }
}
