//! Station guidance from Iowa State MOS, DWD MOSMIX and direct ICON output.
//!
//! Use explicit station IDs for a single network request. For MOSMIX-L a
//! coordinate or airport code can also be resolved via the DWD catalog.
//! Values stay in provider units. Every column aligns with the UTC time axis.
use crate::{Client, location::coordinates};
use anyhow::{Context, Result, bail, ensure};
use chrono::{DateTime, Timelike, Utc};
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
mod dwd;
mod iem;
mod road;
mod stations;
pub use stations::{Station, Stations};

pub const MODELS: &[&str] = &[
    "avn",
    "eta",
    "gfs",
    "lav",
    "mex",
    "nam",
    "nbe",
    "nbs",
    "swsmos",
    "mosmix-l",
    "mosmix-s",
    "mosmix-snow",
    "dmo-icon",
    "dmo-icon-3h",
    "dmo-icon-eu",
];
const MAX_BYTES: usize = 64 * 1024 * 1024;

/// A site ID or a comma-separated set for the two hourly all-station feeds.
/// Use exactly one of station, icao or near. An omitted issue selects the
/// latest published run of an active model.
#[derive(Debug, Default, Clone, Copy)]
pub struct Request<'a> {
    pub station: &'a str,
    pub icao: Option<&'a str>,
    pub near: Option<(f64, f64)>,
    pub max_distance_km: Option<f64>,
    pub run: Option<DateTime<Utc>>,
    pub hour: Option<u16>,
    pub valid: Option<DateTime<Utc>>,
    pub fields: &'a [String],
    pub inventory: bool,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub model: String,
    pub url: String,
    /// Total successful payload bytes, including uncached station lookups.
    pub bytes: usize,
    pub catalog_bytes: usize,
    pub run: DateTime<Utc>,
    pub inputs: BTreeMap<String, DateTime<Utc>>,
    pub hours: Vec<u16>,
    pub valid: Vec<DateTime<Utc>>,
    pub series: Vec<Series>,
}

#[derive(Debug, Serialize)]
pub struct Series {
    pub station: Station,
    pub fields: BTreeMap<String, Column>,
}

#[derive(Debug, Serialize)]
pub struct Column {
    /// None means the provider's native coding has no unit mapping here.
    pub unit: Option<&'static str>,
    pub present: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<Value>,
}

struct Forecast {
    run: DateTime<Utc>,
    inputs: BTreeMap<String, DateTime<Utc>>,
    valid: Vec<DateTime<Utc>>,
    series: Vec<Series>,
}

fn code(s: &str, min: usize) -> bool {
    (min..=5).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn whole(t: DateTime<Utc>) -> bool {
    t.minute() == 0 && t.second() == 0 && t.nanosecond() == 0
}

impl Request<'_> {
    fn validate(&self, model: &str) -> Result<Vec<String>> {
        ensure!(
            MODELS.contains(&model),
            "unknown station guidance model, choose {}",
            MODELS.join(", ")
        );
        let dwd = model == "swsmos" || model.starts_with("mosmix-") || model.starts_with("dmo-");
        let multi = matches!(model, "mosmix-s" | "mosmix-snow" | "swsmos");
        ensure!(
            usize::from(!self.station.is_empty())
                + usize::from(self.icao.is_some())
                + usize::from(self.near.is_some())
                == 1,
            "specify one station, ICAO code or coordinate pair"
        );
        if let Some(c) = self.icao {
            ensure!(
                dwd && model != "swsmos" && c.len() == 4 && code(c, 4),
                "ICAO lookup requires a four-character code and MOSMIX or ICON guidance"
            );
        }
        if let Some((y, x)) = self.near {
            ensure!(dwd, "provide the Iowa State station ID directly");
            coordinates(y, x)?;
        }
        if let Some(km) = self.max_distance_km {
            ensure!(
                self.near.is_some() && km.is_finite() && km >= 0.,
                "a distance limit requires coordinates and nonnegative km"
            );
        }
        ensure!(
            self.run.is_some() || !matches!(model, "nam" | "avn" | "eta"),
            "{model} guidance is archived, specify a UTC run"
        );
        if let Some(run) = self.run {
            ensure!(
                whole(run)
                    && (model != "mosmix-l" || run.hour() % 6 == 3)
                    && (!model.starts_with("dmo-") || run.hour().is_multiple_of(12)),
                "invalid issue hour for {model}"
            );
        }
        ensure!(
            self.valid.is_none_or(whole) && (self.valid.is_none() || self.hour.is_none()),
            "select one UTC valid hour or lead"
        );
        ensure!(
            !self.inventory
                || (self.hour.is_none() && self.valid.is_none() && self.fields.is_empty()),
            "inventory cannot select fields or times"
        );
        let mut fields = HashSet::new();
        for f in self.fields {
            ensure!(
                !f.is_empty() && f.len() <= 64 && fields.insert(f.to_ascii_lowercase()),
                "empty, long or duplicate field {f}"
            );
        }
        if self.station.is_empty() {
            return Ok(vec![]);
        }
        let ids: Vec<_> = self
            .station
            .split(',')
            .map(|s| s.trim().to_ascii_uppercase())
            .collect();
        ensure!(
            ids.len() <= if multi { 16 } else { 1 },
            "expected one station or up to 16 for hourly MOSMIX and SWSMOS feeds"
        );
        let mut seen = HashSet::new();
        for id in &ids {
            ensure!(
                code(id, 4) && (dwd || id.len() == 4) && seen.insert(id),
                "invalid or duplicate station ID {id}"
            );
        }
        Ok(ids)
    }
}

fn url(model: &str, run: Option<DateTime<Utc>>, ids: &[String]) -> String {
    let date = run
        .map(|t| t.format("%Y%m%d%H").to_string())
        .unwrap_or_else(|| "LATEST".to_string());
    let base = "https://opendata.dwd.de/weather/local_forecasts/mos";
    match model {
        "swsmos" => {
            let stamp = run
                .map(|t| t.format("%Y%m%d%H%M%S").to_string())
                .unwrap_or(date);
            format!(
                "https://opendata.dwd.de/weather/local_forecasts/swsmos/swsmos_{stamp}_opendata.csv.bz2"
            )
        }
        "mosmix-l" => format!(
            "{base}/MOSMIX_L/single_stations/{0}/kml/MOSMIX_L_{date}_{0}.kmz",
            ids[0]
        ),
        "mosmix-s" => format!("{base}/MOSMIX_S/all_stations/kml/MOSMIX_S_{date}_240.kmz"),
        "mosmix-snow" => format!(
            "{base}/MOSMIX-SNOW_S/all_stations/kml/MOSMIX-SNOW_S_{}_48.kmz",
            if run.is_some() { &date } else { "aktuell" }
        ),
        _ => {
            let date = run
                .map(|t| t.format("&runtime=%Y-%m-%dT%H:00Z").to_string())
                .unwrap_or_default();
            format!(
                "https://mesonet.agron.iastate.edu/api/1/mos.json?station={}&model={}{date}",
                ids[0],
                model.to_ascii_uppercase()
            )
        }
    }
}

impl Forecast {
    fn select(
        mut self,
        q: &Request<'_>,
        model: &str,
        url: String,
        bytes: usize,
        catalog_bytes: usize,
    ) -> Result<Report> {
        ensure!(
            whole(self.run) && q.run.is_none_or(|t| t == self.run),
            "unexpected station forecast issue time {}",
            self.run
        );
        ensure!(
            !self.valid.is_empty() && self.valid.windows(2).all(|v| v[0] < v[1]),
            "missing or unordered valid times"
        );
        let mut hours = Vec::new();
        let mut valid = Vec::new();
        let mut indices = Vec::new();
        for (i, &t) in self.valid.iter().enumerate() {
            ensure!(whole(t), "non-hourly valid time {t}");
            let h = u16::try_from((t - self.run).num_hours()).context("invalid forecast lead")?;
            if q.valid.is_none_or(|v| t == v) && q.hour.is_none_or(|hour| hour == h) {
                hours.push(h);
                valid.push(t);
                indices.push(i);
            }
        }
        ensure!(
            !indices.is_empty(),
            "no such forecast time, inspect the inventory for available hours"
        );
        ensure!(!self.series.is_empty(), "no matching stations in {model}");
        for series in &mut self.series {
            let s = &mut series.station;
            if let Some(p) = q.near {
                let distance = stations::km(
                    p,
                    s.latitude.context("missing forecast latitude")?,
                    s.longitude.context("missing forecast longitude")?,
                );
                ensure!(
                    q.max_distance_km.is_none_or(|max| distance <= max),
                    "nearest station {} is {distance:.2} km away, outside distance limit",
                    s.id
                );
                s.distance_km = Some(distance);
            }
            if let Some(icao) = q.icao {
                s.icao = Some(icao.to_ascii_uppercase());
            }
            for field in q.fields {
                ensure!(
                    series.fields.keys().any(|k| field.eq_ignore_ascii_case(k)),
                    "unknown field {field} at {}, inspect the inventory",
                    s.id
                );
            }
            series.fields.retain(|k, _| {
                q.fields.is_empty() || q.fields.iter().any(|f| f.eq_ignore_ascii_case(k))
            });
            ensure!(
                !series.fields.is_empty(),
                "empty station forecast at {}",
                s.id
            );
            for (k, c) in &mut series.fields {
                ensure!(
                    c.values.len() == self.valid.len(),
                    "wrong value count for {k}"
                );
                if indices.len() != c.values.len() {
                    c.values = indices.iter().map(|&i| c.values[i].take()).collect();
                }
                c.present = c.values.iter().filter(|v| !v.is_null()).count();
                if q.inventory {
                    c.values = Vec::new();
                }
            }
        }
        Ok(Report {
            model: model.into(),
            url,
            bytes,
            catalog_bytes,
            run: self.run,
            inputs: self.inputs,
            hours,
            valid,
            series: self.series,
        })
    }
}

impl Client {
    /// Fetch a station forecast. The byte ceiling applies to all payloads combined.
    /// Hourly DWD products can serve up to 16 stations from one compressed file.
    pub async fn mos(&self, model: &str, q: &Request<'_>, max_bytes: usize) -> Result<Report> {
        ensure!(
            (1..=MAX_BYTES).contains(&max_bytes),
            "MOS byte budget must be 1..{MAX_BYTES}"
        );
        let mut ids = q.validate(model)?;
        let mut catalog_bytes = 0;
        if let Some(c) = q.icao {
            let (records, bytes) = self.station_directory(max_bytes).await?;
            catalog_bytes = bytes;
            ids = records
                .iter()
                .filter(|s| {
                    s.icao
                        .as_ref()
                        .is_some_and(|code| code.eq_ignore_ascii_case(c))
                })
                .map(|s| s.id.clone())
                .collect();
            ensure!(
                !ids.is_empty(),
                "ICAO {c} missing from the DWD directory, try a station ID"
            );
            ensure!(
                ids.len() == 1,
                "ambiguous ICAO {c}, select a station ID from {}",
                ids.join(", ")
            );
        } else if (model == "mosmix-l" || model.starts_with("dmo-"))
            && let Some(p) = q.near
        {
            let mut result = self.stations("", Some(p), 1, max_bytes).await?;
            catalog_bytes = result.bytes;
            ids.push(result.stations.pop().context("empty station directory")?.id);
        }
        let direct = model.starts_with("dmo-");
        let mut selection = *q;
        let url = if direct {
            let (path, run, size) = self
                .icon_station_url(model, &ids[0], q.run, max_bytes - catalog_bytes)
                .await?;
            selection.run = Some(run);
            catalog_bytes += size;
            path
        } else {
            url(model, q.run, &ids)
        };
        let cap = if model == "swsmos" {
            8 * 1024 * 1024
        } else if model == "mosmix-s" {
            MAX_BYTES
        } else {
            1024 * 1024
        };
        let raw = self
            .bounded_body(
                &url,
                None,
                cap.min(max_bytes - catalog_bytes),
                "station forecast",
            )
            .await
            .with_context(|| format!("reading {model} from {url}"))?;
        let bytes = raw.len() + catalog_bytes;
        let forecast = if model == "swsmos" {
            let near = q.near;
            tokio::task::spawn_blocking(move || road::decode(&raw, &ids, near)).await??
        } else if model.starts_with("mosmix-") || direct {
            let multi = matches!(model, "mosmix-s" | "mosmix-snow");
            let near = q.near.filter(|_| multi);
            tokio::task::spawn_blocking(move || dwd::decode(&raw, &ids, near, multi)).await??
        } else {
            iem::decode(&raw, model, &ids[0])?
        };
        if model == "mosmix-snow"
            && !forecast
                .series
                .iter()
                .all(|s| s.fields.keys().any(|k| k.starts_with("Sa")))
        {
            bail!("expected a MOSMIX snow product");
        }
        if direct {
            let expected = if model == "dmo-icon-eu" {
                "ICON-Nest"
            } else {
                "ICON"
            };
            ensure!(
                forecast.inputs.get(expected) == Some(&forecast.run),
                "unexpected ICON station model or initialization"
            );
        }
        forecast.select(&selection, model, url, bytes, catalog_bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn request_validation_and_filenames() {
        let run = Some("2025-05-02T03:00:00Z".parse().unwrap());
        let q = Request {
            run,
            station: "z901,Z905",
            ..Default::default()
        };
        let ids = q.validate("mosmix-snow").unwrap();
        assert_eq!(ids, ["Z901", "Z905"]);
        assert!(q.validate("mosmix-l").is_err());
        assert!(url("mosmix-snow", run, &ids).ends_with("MOSMIX-SNOW_S_2025050203_48.kmz"));
        assert!(url("mosmix-s", None, &ids).ends_with("MOSMIX_S_LATEST_240.kmz"));
        assert!(url("mosmix-l", run, &ids[..1]).ends_with("Z901/kml/MOSMIX_L_2025050203_Z901.kmz"));
        assert!(
            url("gfs", run, &["KDSM".into()])
                .ends_with("station=KDSM&model=GFS&runtime=2025-05-02T03:00Z")
        );
        for station in ["", "../A", "A.B1", "KDSM&", "KDSM,KDSM"] {
            assert!(
                Request {
                    station,
                    ..Default::default()
                }
                .validate("gfs")
                .is_err()
            );
        }
        assert!(
            Request {
                station: "KDSM",
                fields: &["tmp".into(), "TMP".into()],
                ..Default::default()
            }
            .validate("gfs")
            .is_err()
        );
    }
}
