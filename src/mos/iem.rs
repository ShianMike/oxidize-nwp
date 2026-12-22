use super::{Column, Forecast, Series, Station};
use anyhow::{Context, Result, ensure};
use chrono::{DateTime, NaiveDateTime, Utc};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

fn unit(k: &str) -> Option<&'static str> {
    Some(match k {
        "tmp" | "dpt" | "n_x" => "degF",
        "wsp" | "gst" => "kt",
        "wdr" => "deg",
        "p06" | "p12" | "p24" | "sky" => "%",
        _ => return None,
    })
}

fn time(r: &Map<String, Value>, field: &str) -> Result<DateTime<Utc>> {
    let s = r
        .get(field)
        .and_then(Value::as_str)
        .with_context(|| format!("missing {field}"))?;
    let t = NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M")?;
    if let Some(stamp) = r.get(&format!("{field}_utc")) {
        let utc = stamp.as_str().context("invalid UTC timestamp")?;
        ensure!(
            t == NaiveDateTime::parse_from_str(utc.trim_end_matches('Z'), "%Y-%m-%dT%H:%M:%S%.f")?,
            "inconsistent {field} timestamps"
        );
    }
    Ok(t.and_utc())
}

pub(super) fn decode(raw: &[u8], model: &str, id: &str) -> Result<Forecast> {
    #[derive(serde::Deserialize)]
    struct Response {
        data: Vec<Map<String, Value>>,
    }
    let Response { data } = serde_json::from_slice(raw).context("invalid IEM guidance")?;
    let run = time(
        data.first()
            .context("no archived guidance for this station and issue")?,
        "runtime",
    )?;
    let mut valid = Vec::with_capacity(data.len());
    let mut fields = BTreeMap::new();
    let expected = model.to_ascii_uppercase();
    for (i, record) in data.into_iter().enumerate() {
        ensure!(
            record.get("model").and_then(Value::as_str) == Some(expected.as_str())
                && record.get("station").and_then(Value::as_str) == Some(id)
                && time(&record, "runtime")? == run,
            "wrong model, station or issue in IEM guidance"
        );
        valid.push(time(&record, "ftime")?);
        for (key, value) in record {
            if matches!(
                key.as_str(),
                "index" | "model" | "station" | "runtime" | "runtime_utc" | "ftime" | "ftime_utc"
            ) {
                continue;
            }
            ensure!(
                matches!(value, Value::Null | Value::Number(_) | Value::String(_)),
                "invalid IEM value for {key}"
            );
            let col = fields.entry(key.clone()).or_insert_with(|| Column {
                unit: unit(&key),
                present: 0,
                values: vec![],
            });
            ensure!(col.values.len() == i, "inconsistent IEM columns");
            col.values.push(value);
        }
    }
    ensure!(
        fields.values().all(|c| c.values.len() == valid.len()),
        "incomplete IEM columns"
    );
    // The API returns a shared schema with unpopulated columns from other products.
    fields.retain(|_, col| col.values.iter().any(|v| !v.is_null()));
    let station = Station {
        id: id.to_owned(),
        ..Default::default()
    };
    Ok(Forecast {
        run,
        inputs: BTreeMap::new(),
        valid,
        series: vec![Series { station, fields }],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mos::Request;
    #[test]
    fn preserves_codes_nulls_and_zero() {
        let raw=br#"{"data":[
            {"model":"GFS","station":"KDSM","runtime":"2025-01-01 00:00","runtime_utc":"2025-01-01T00:00:00.000","ftime":"2025-01-01 06:00","cld":"OV","tmp":0,"foo":null},
            {"model":"GFS","station":"KDSM","runtime":"2025-01-01 00:00","ftime":"2025-01-01 09:00","cld":"CL","tmp":null,"foo":null}
        ]}"#;
        assert!(decode(raw, "gfs", "KSEA").is_err());
        assert!(decode(raw, "eta", "KDSM").is_err());
        let read = |q: &Request<'_>| {
            decode(raw, "gfs", "KDSM")
                .unwrap()
                .select(q, "gfs", String::new(), 0, 0)
        };
        let r = read(&Request::default()).unwrap();
        let cols = &r.series[0].fields;
        assert_eq!(cols.len(), 2);
        assert_eq!(cols["tmp"].values, [Value::from(0), Value::Null]);
        assert_eq!(cols["tmp"].present, 1);
        assert_eq!(cols["cld"].values[0], "OV");
        let q = Request {
            valid: Some(r.valid[1]),
            fields: &["TMP".into()],
            ..Default::default()
        };
        let r = read(&q).unwrap();
        assert_eq!(r.hours, [9]);
        assert_eq!(r.series[0].fields["tmp"].values, [Value::Null]);
        assert!(
            read(&Request {
                run: Some(r.valid[0]),
                ..Default::default()
            })
            .is_err()
        );
        assert!(
            read(&Request {
                hour: Some(7),
                ..Default::default()
            })
            .is_err()
        );
    }
}
