//! GeoSphere Austria grid time series. All dataset IDs, parameters and
//! available reference times come from the public Data Hub catalog.
use crate::{Client, Location, validate_locations};
use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Timelike, Utc};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

const ROOT: &str = "https://dataset.api.hub.geosphere.at/v1";
const MAX_BYTES: usize = 4 * 1024 * 1024;
type Time = DateTime<Utc>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Forecast,
    Historical,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Self::Forecast => "forecast",
            Self::Historical => "historical",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Dataset {
    pub id: String,
    pub mode: Mode,
}

impl Dataset {
    fn url(&self) -> Result<String> {
        ensure!(
            !self.id.is_empty()
                && self.id.len() <= 128
                && !self.id.starts_with('.')
                && self
                    .id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)),
            "invalid GeoSphere dataset ID"
        );
        Ok(format!(
            "{ROOT}/timeseries/{}/{}",
            self.mode.name(),
            self.id
        ))
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Parameter {
    pub name: String,
    pub long_name: String,
    pub unit: Option<String>,
    pub desc: Option<String>,
}

fn parse_time(value: &str) -> Result<Time> {
    Ok(DateTime::parse_from_str(value, "%Y-%m-%dT%H:%M%:z")
        .or_else(|_| DateTime::parse_from_rfc3339(value))?
        .to_utc())
}

fn optional_time<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Time>, D::Error> {
    Option::<String>::deserialize(d)?
        .map(|s| parse_time(&s))
        .transpose()
        .map_err(serde::de::Error::custom)
}

fn times<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Time>, D::Error> {
    Vec::<String>::deserialize(d)?
        .iter()
        .map(|s| parse_time(s).map_err(serde::de::Error::custom))
        .collect()
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Metadata {
    pub title: String,
    pub mode: Mode,
    pub parameters: Vec<Parameter>,
    pub frequency: String,
    /// South, west, north, east in degrees.
    pub bbox_outer: [f64; 4],
    pub crs: String,
    pub spatial_resolution: [f64; 2],
    pub spatial_resolution_unit: String,
    pub spatial_resolution_m: f64,
    #[serde(default, deserialize_with = "optional_time")]
    pub start_time: Option<Time>,
    #[serde(default, deserialize_with = "optional_time")]
    pub end_time: Option<Time>,
    #[serde(default, deserialize_with = "optional_time")]
    pub last_forecast_reftime: Option<Time>,
    #[serde(default, deserialize_with = "times")]
    pub available_forecast_reftimes: Vec<Time>,
    pub forecast_length: Option<usize>,
    pub max_forecast_offset: Option<usize>,
}

#[derive(Debug, Serialize)]
pub struct Product {
    pub id: String,
    #[serde(flatten)]
    pub metadata: Metadata,
}

#[derive(Debug, Default)]
pub struct Query {
    pub locations: Vec<Location>,
    pub variables: Vec<String>,
    pub run: Option<Time>,
    pub offset: Option<usize>,
    pub start: Option<Time>,
    pub end: Option<Time>,
    /// Data-response limit. Discovery and metadata have independent 4 MiB limits.
    pub max_bytes: Option<usize>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Series {
    pub name: String,
    pub unit: Option<String>,
    pub data: Vec<Option<f64>>,
}

#[derive(Debug, Serialize)]
pub struct Point {
    pub id: String,
    pub latitude: f64,
    pub longitude: f64,
    pub parameters: BTreeMap<String, Series>,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub dataset: String,
    pub mode: Mode,
    pub reference_time: Option<Time>,
    pub timestamps: Vec<Time>,
    pub points: Vec<Point>,
    pub bytes: usize,
}

#[derive(Deserialize)]
struct Response {
    #[serde(default, deserialize_with = "optional_time")]
    reference_time: Option<Time>,
    #[serde(deserialize_with = "times")]
    timestamps: Vec<Time>,
    features: Vec<Feature>,
}

#[derive(Deserialize)]
struct Feature {
    geometry: Geometry,
    properties: Properties,
}

#[derive(Deserialize)]
struct Geometry {
    coordinates: [f64; 2],
}

#[derive(Deserialize)]
struct Properties {
    parameters: BTreeMap<String, Series>,
}

fn catalog(data: &[u8]) -> Result<Vec<Dataset>> {
    let paths: BTreeMap<String, serde::de::IgnoredAny> = serde_json::from_slice(data)?;
    let mut datasets = vec![];
    for key in paths.keys() {
        let Some((mode, id)) = key
            .strip_prefix("/timeseries/")
            .and_then(|s| s.split_once('/'))
        else {
            continue;
        };
        let mode = match mode {
            "forecast" => Mode::Forecast,
            "historical" => Mode::Historical,
            _ => continue,
        };
        let dataset = Dataset {
            id: id.into(),
            mode,
        };
        dataset.url()?;
        datasets.push(dataset);
    }
    ensure!(!datasets.is_empty(), "no GeoSphere time series found");
    Ok(datasets)
}

impl Client {
    pub async fn geosphere_datasets(&self) -> Result<Vec<Dataset>> {
        catalog(
            &self
                .bounded_body(
                    &format!("{ROOT}/datasets"),
                    None,
                    MAX_BYTES,
                    "GeoSphere catalog",
                )
                .await?,
        )
    }

    /// Resolve the name through the live catalog. Keep the product for repeated reads.
    pub async fn geosphere_product(&self, id: &str) -> Result<Product> {
        let listings = self.geosphere_datasets().await?;
        let mut matches = listings.iter().filter(|d| d.id == id);
        let found = matches
            .next()
            .with_context(|| format!("unknown GeoSphere dataset {id:?}"))?;
        ensure!(matches.next().is_none(), "ambiguous dataset {id:?}");
        self.geosphere_metadata(found).await
    }

    pub async fn geosphere_metadata(&self, dataset: &Dataset) -> Result<Product> {
        let url = format!("{}/metadata", dataset.url()?);
        let data = self
            .bounded_body(&url, None, MAX_BYTES, "GeoSphere metadata")
            .await?;
        let metadata: Metadata = serde_json::from_slice(&data)?;
        ensure!(metadata.mode == dataset.mode, "GeoSphere mode changed");
        Ok(Product {
            id: dataset.id.clone(),
            metadata,
        })
    }

    /// Retrieve one cycle or historical interval for all requested points.
    pub async fn geosphere(&self, product: &Product, q: &Query) -> Result<Report> {
        let (url, run) = product.request(q)?;
        let limit = q.max_bytes.unwrap_or(MAX_BYTES);
        ensure!(
            (1..=MAX_BYTES).contains(&limit),
            "GeoSphere data limit must be 1 to {MAX_BYTES} bytes"
        );
        let data = self
            .bounded_body(url.as_str(), None, limit, "GeoSphere time series")
            .await?;
        product.read(q, run, &data)
    }
}

impl Product {
    fn request(&self, q: &Query) -> Result<(Url, Option<Time>)> {
        let m = &self.metadata;
        let mut url = Url::parse(
            &Dataset {
                id: self.id.clone(),
                mode: m.mode,
            }
            .url()?,
        )?;
        validate_locations(&q.locations)?;
        ensure!(
            q.locations.len() <= 100,
            "use at most 100 GeoSphere sites per request"
        );
        ensure!(
            !q.variables.is_empty(),
            "select at least one GeoSphere variable"
        );
        let mut names = HashSet::new();
        for v in &q.variables {
            ensure!(
                names.insert(v) && !v.contains(',') && m.parameters.iter().any(|p| p.name == *v),
                "unknown or repeated parameter {v:?}, list codes with 'oxinwp geosphere {}'",
                self.id
            );
        }
        let [s, w, n, e] = m.bbox_outer;
        for loc in &q.locations {
            ensure!(
                (s..=n).contains(&loc.latitude) && (w..=e).contains(&loc.longitude),
                "site {:?} outside {} bounds {:?}",
                loc.id,
                self.id,
                m.bbox_outer
            );
            url.query_pairs_mut()
                .append_pair("lat_lon", &format!("{},{}", loc.latitude, loc.longitude));
        }
        url.query_pairs_mut()
            .append_pair("parameters", &q.variables.join(","));
        let run = match m.mode {
            Mode::Historical => {
                ensure!(
                    q.offset.is_none() && q.run.is_none(),
                    "historical data has no forecast run"
                );
                ensure!(
                    q.start.is_some() && q.end.is_some(),
                    "supply both --start and --end for historical data"
                );
                ensure!(
                    q.start >= m.start_time && m.end_time.is_none_or(|end| q.end <= Some(end)),
                    "outside GeoSphere historical coverage, see 'oxinwp geosphere {}'",
                    self.id
                );
                None
            }
            Mode::Forecast => {
                ensure!(
                    q.run.is_none() || q.offset.is_none(),
                    "choose one of --run and --offset"
                );
                let runs = &m.available_forecast_reftimes;
                ensure!(
                    m.last_forecast_reftime.is_some()
                        && runs.first() == m.last_forecast_reftime.as_ref()
                        && runs.windows(2).all(|w| w[0] > w[1]),
                    "inconsistent forecast run list"
                );
                let offset = if let Some(exact) = q.run {
                    runs.iter().position(|&r| r == exact).with_context(|| {
                        format!(
                            "run {exact} unavailable, see 'oxinwp geosphere {}'",
                            self.id
                        )
                    })?
                } else {
                    q.offset.unwrap_or(0)
                };
                let run = *runs
                    .get(offset)
                    .context("unavailable GeoSphere forecast offset")?;
                ensure!(
                    q.start.is_none_or(|s| s >= run),
                    "requested start precedes forecast run {run}"
                );
                url.query_pairs_mut()
                    .append_pair("forecast_offset", &offset.to_string());
                Some(run)
            }
        };
        let start = q.start.or(run).context("missing start time")?;
        ensure!(q.end.is_none_or(|e| e >= start), "end precedes start");
        for (key, time) in [("start", Some(start)), ("end", q.end)] {
            if let Some(t) = time {
                ensure!(
                    t.second() == 0 && t.nanosecond() == 0,
                    "{key} must be a whole minute"
                );
                url.query_pairs_mut()
                    .append_pair(key, &t.format("%Y-%m-%dT%H:%MZ").to_string());
            }
        }
        Ok((url, run))
    }

    fn read(&self, q: &Query, run: Option<Time>, data: &[u8]) -> Result<Report> {
        let r: Response = serde_json::from_slice(data)?;
        ensure!(
            r.reference_time == run,
            "GeoSphere forecast cycle changed, refresh the run list"
        );
        ensure!(
            !r.timestamps.is_empty() && r.timestamps.windows(2).all(|w| w[0] < w[1]),
            "empty or unordered GeoSphere timeline"
        );
        ensure!(
            r.timestamps.first() >= q.start.or(run).as_ref()
                && q.end.is_none_or(|end| r.timestamps.last() <= Some(&end)),
            "GeoSphere returned times outside requested interval"
        );
        ensure!(
            r.features.len() == q.locations.len(),
            "GeoSphere returned a different number of sites"
        );
        let mut points = Vec::new();
        for (site, feature) in q.locations.iter().zip(r.features) {
            let [longitude, latitude] = feature.geometry.coordinates;
            ensure!(
                self.near(site, latitude, longitude),
                "unexpected grid point for site {:?}",
                site.id
            );
            let parameters = feature.properties.parameters;
            ensure!(
                parameters.len() == q.variables.len()
                    && q.variables.iter().all(|v| parameters
                        .get(v)
                        .is_some_and(|p| p.data.len() == r.timestamps.len())),
                "missing or misaligned GeoSphere series at {:?}",
                site.id
            );
            points.push(Point {
                id: site.id.clone(),
                latitude,
                longitude,
                parameters,
            });
        }
        Ok(Report {
            dataset: self.id.clone(),
            mode: self.metadata.mode,
            reference_time: run,
            timestamps: r.timestamps,
            points,
            bytes: data.len(),
        })
    }

    // Reject shuffled or unrelated coordinates before attaching a site ID.
    fn near(&self, site: &Location, lat: f64, lon: f64) -> bool {
        let [dx, dy] = self.metadata.spatial_resolution.map(f64::abs);
        let a = (site.latitude - lat).abs();
        let b = (site.longitude - lon).abs();
        match self.metadata.spatial_resolution_unit.as_str() {
            "deg" => a <= dy * 0.51 + 1e-5 && b <= dx * 0.51 + 1e-5,
            "m" => a.hypot(b * lat.to_radians().cos()) * 111_200. <= dx.hypot(dy) * 0.65 + 2.,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fixture() -> (Product, Query) {
        let metadata = serde_json::from_value(json!({
            "title":"test","mode":"forecast","frequency":"1H","crs":"EPSG:4326",
            "bbox_outer":[43.,5.,51.,22.],"spatial_resolution":[0.0135,0.009],
            "spatial_resolution_unit":"deg","spatial_resolution_m":1000,
            "parameters":[{"name":"2t","long_name":"2 m temperature","unit":"C"}],
            "last_forecast_reftime":"2026-12-19T12:00+00:00",
            "available_forecast_reftimes":["2026-12-19T12:00+00:00","2026-12-19T09:00+00:00"],
            "max_forecast_offset":1
        }))
        .unwrap();
        let q = Query {
            locations: vec![Location {
                id: "a".into(),
                latitude: 48.208,
                longitude: 16.374,
            }],
            variables: vec!["2t".into()],
            ..Default::default()
        };
        (
            Product {
                id: "nwp-v2-1h-1km".into(),
                metadata,
            },
            q,
        )
    }

    #[test]
    fn catalog_ignores_non_gridded_series_and_untrusted_urls() {
        let data=br#"{"/timeseries/forecast/a":{"url":"http://example.test"},"/station/historical/b":{},"/grid/historical/c":{}}"#;
        let list = catalog(data).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(
            list[0].url().unwrap(),
            format!("{ROOT}/timeseries/forecast/a")
        );
        assert!(catalog(br#"{"/timeseries/forecast/../b":{}}"#).is_err());
    }
    #[test]
    fn exact_run_maps_to_offset_and_site_pairs() {
        let (p, mut q) = fixture();
        q.run = Some("2026-12-19T09:00:00Z".parse().unwrap());
        q.locations.push(Location {
            id: "b".into(),
            latitude: 47.8,
            longitude: 13.04,
        });
        let (url, t) = p.request(&q).unwrap();
        assert_eq!(q.run, t);
        assert!(url.as_str().contains("forecast_offset=1"));
        assert_eq!(url.query_pairs().filter(|(k, _)| k == "lat_lon").count(), 2);
        q.offset = Some(1);
        assert!(p.request(&q).is_err());
        q.run = None;
        q.offset = Some(2);
        assert!(p.request(&q).is_err());
        q.offset = None;
        q.variables.push("2t".into());
        assert!(p.request(&q).is_err());
        q.variables.pop();
        q.locations[0].latitude = 14.6;
        assert!(p.request(&q).is_err());
    }
    #[test]
    fn response_checks_cycle_shape_and_site_and_keeps_nulls() {
        let (p, q) = fixture();
        let mut data = json!({"reference_time":"2026-12-19T12:00+00:00",
        "timestamps":["2026-12-19T12:00+00:00","2026-12-19T13:00+00:00"],
        "features":[{"geometry":{"coordinates":[16.3717,48.204]},"properties":{"parameters":{
            "2t":{"name":"temperature","unit":"C","data":[1.5,null]}
        }}}]});
        let read = |v: &serde_json::Value| {
            p.read(
                &q,
                p.metadata.last_forecast_reftime,
                &serde_json::to_vec(v).unwrap(),
            )
        };
        assert_eq!(
            read(&data).unwrap().points[0].parameters["2t"].data,
            [Some(1.5), None]
        );
        for (path, replacement) in [
            ("/reference_time", json!("2026-12-19T09:00+00:00")),
            ("/features/0/geometry/coordinates/0", json!(12.)),
            ("/features/0/properties/parameters/2t/data", json!([null])),
            ("/timestamps/1", json!("2026-12-19T12:00+00:00")),
        ] {
            let prev = data.pointer_mut(path).unwrap().take();
            *data.pointer_mut(path).unwrap() = replacement;
            assert!(read(&data).is_err());
            *data.pointer_mut(path).unwrap() = prev;
        }
    }
    #[test]
    fn archive_requires_bounded_dates_without_cycle() {
        let (mut p, mut q) = fixture();
        p.metadata.mode = Mode::Historical;
        p.metadata.start_time = Some("2011-03-15T00:00:00Z".parse().unwrap());
        assert!(p.request(&q).is_err());
        q.start = p.metadata.start_time;
        q.end = q.start;
        assert!(p.request(&q).unwrap().1.is_none());
        q.offset = Some(0);
        assert!(p.request(&q).is_err());
        q.offset = None;
        q.start = Some("2010-03-15T00:00:00Z".parse().unwrap());
        assert!(p.request(&q).is_err());
    }
}
