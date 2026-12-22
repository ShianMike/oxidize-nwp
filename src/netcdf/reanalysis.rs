//! Time-based NOAA PSL grid-as-point queries via the NetCDF Subset Service.
//! Responses contain a CF station time series or a time series of profiles.
use super::{MAX_OUTPUT, NcFile, attr, cf, open_options, wrap};
use crate::{Client, Query, catalog::psl::THREDDS, model};
use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Datelike, Months, SecondsFormat, Timelike, Utc};
use serde::Serialize;
use std::collections::HashSet;

const ENDPOINT: &str = "https://psl.noaa.gov/thredds/ncss/grid/Datasets/";
const MAX_FILES: usize = 32;

/// A station or profile request. The UTC endpoints select the relevant files.
#[derive(Debug, Clone)]
pub struct Reanalysis {
    pub model: String,
    pub product: String,
    pub variable: String,
    pub level: String,
    pub field: String,
    /// Coordinate in source units. None requests all available levels.
    pub vertical: Option<f64>,
    pub latitude: f64,
    pub longitude: f64,
    pub start: DateTime<Utc>,
    pub end: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct Series {
    pub field: String,
    pub units: Option<String>,
    pub latitude: f64,
    pub longitude: f64,
    pub vertical_units: Option<String>,
    pub observations: Vec<Observation>,
    pub bytes: usize,
    pub files: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Observation {
    pub time: DateTime<Utc>,
    pub vertical: Option<f64>,
    pub value: Option<f64>,
}

struct Window {
    path: String,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
}

impl Reanalysis {
    fn windows(&self) -> Result<Vec<Window>> {
        ensure!(
            model(&self.model)?.provider == "NOAA PSL",
            "reanalysis requires a NOAA PSL archive"
        );
        ensure!(
            (-90.0..=90.).contains(&self.latitude)
                && (-180.0..=360.).contains(&self.longitude)
                && self.vertical.is_none_or(f64::is_finite),
            "invalid coordinates"
        );
        ensure!(
            !self.field.is_empty()
                && self.field.len() <= 100
                && self
                    .field
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c)),
            "invalid NetCDF field"
        );
        ensure!(
            self.start <= self.end && self.start.nanosecond() == 0 && self.end.nanosecond() == 0,
            "use ordered whole-second timestamps"
        );
        ensure!(
            self.end.year() - self.start.year() <= 32,
            "select up to 32 years"
        );
        let mut windows: Vec<Window> = Vec::new();
        let mut start = self.start;
        while start <= self.end {
            let day = start.date_naive().and_hms_opt(0, 0, 0).unwrap().and_utc();
            let next = day
                .with_day(1)
                .and_then(|d| d.checked_add_months(Months::new(1)))
                .context("invalid calendar month")?;
            let end = self.end.min(next - chrono::Duration::seconds(1));
            let sources = Query::new(&self.model, day, 0)
                .product(&self.product)
                .variable(&self.variable)
                .level(&self.level)
                .resolve()?;
            let path = sources
                .iter()
                .find_map(|s| s.url.strip_prefix(THREDDS))
                .context("missing THREDDS file")?;
            if let Some(last) = windows.last_mut()
                && last.path == path
            {
                last.end = end;
            } else {
                ensure!(
                    windows.len() < MAX_FILES,
                    "select up to {MAX_FILES} archive files"
                );
                windows.push(Window {
                    path: path.into(),
                    start,
                    end,
                });
            }
            start = next;
        }
        Ok(windows)
    }

    fn url(&self, w: &Window) -> Result<reqwest::Url> {
        let mut url = reqwest::Url::parse(ENDPOINT)?.join(&w.path)?;
        let stamp = |t: DateTime<Utc>| t.to_rfc3339_opts(SecondsFormat::Secs, true);
        url.query_pairs_mut()
            .append_pair("var", &self.field)
            .append_pair("latitude", &self.latitude.to_string())
            .append_pair("longitude", &wrap(self.longitude).to_string())
            .append_pair("accept", "netcdf")
            .append_pair("time_start", &stamp(w.start))
            .append_pair("time_end", &stamp(w.end));
        if let Some(z) = self.vertical {
            url.query_pairs_mut()
                .append_pair("vertCoord", &z.to_string());
        }
        Ok(url)
    }

    fn parse(&self, w: &Window, body: &[u8]) -> Result<Series> {
        ensure!(
            body.starts_with(b"CDF"),
            "expected a classic NetCDF station response"
        );
        let nc = NcFile::from_bytes_with_options(body, open_options())?;
        let field = nc.variable(&self.field)?;
        let n = field.shape();
        ensure!(
            n.len() == 1 && (1..=MAX_OUTPUT).contains(&n[0]) && field.dimensions[0].name == "obs",
            "expected a single field with 1 to {MAX_OUTPUT} observations"
        );
        let station = |key: &str| -> Result<f64> {
            ensure!(nc.variable(key)?.shape() == [1], "expected one {key}");
            let value = nc.read_variable_unpacked_masked(key)?[0];
            ensure!(value.is_finite(), "missing {key}");
            Ok(value)
        };
        let lat = station("latitude")?;
        let lon = station("longitude")?;
        ensure!(
            (-90.0..=90.).contains(&lat) && (-180.0..=360.).contains(&lon),
            "invalid station coordinates"
        );
        let time = nc.variable("time")?;
        ensure!(
            time.shape() == n && time.dimensions[0].name == "obs",
            "invalid station time dimension"
        );
        let reference = super::time_reference(time)?.context("missing CF time reference")?;
        let times = nc.read_variable_unpacked_masked("time")?;
        let values = nc.read_variable_unpacked_masked(&self.field)?;
        let mut vertical_units = None;
        let mut fixed = None;
        let mut levels = None;
        if let Ok(z) = nc.variable("altitude") {
            ensure!(
                z.shape() == n && z.dimensions[0].name == "obs",
                "invalid vertical dimension"
            );
            vertical_units = attr(z, "units");
            levels = Some(nc.read_variable_unpacked_masked("altitude")?);
        } else if let Ok(z) = nc.variable("stationAltitude")
            && let Some(unit) = attr(z, "units")
        {
            vertical_units = Some(unit);
            fixed = Some(station("stationAltitude")?);
        }
        let mut observations = Vec::new();
        let mut seen = HashSet::new();
        for (i, (&raw, &value)) in times.iter().zip(values.iter()).enumerate() {
            ensure!(raw.is_finite(), "invalid observation time");
            let time = cf::decode_time(raw, &reference)?.with_timezone(&Utc);
            // The service can round an interval endpoint to a nearby sample.
            if time < w.start || time > w.end {
                continue;
            }
            let vertical = levels.as_ref().map(|data| data[i]).or(fixed);
            ensure!(
                vertical.is_none_or(f64::is_finite),
                "invalid observation level"
            );
            if let Some(expected) = self.vertical {
                ensure!(
                    vertical.is_some_and(|z| (z - expected).abs() <= 1e-6 * expected.abs().max(1.)),
                    "server returned a different vertical coordinate than {expected}"
                );
            }
            ensure!(
                seen.insert((time, vertical.map(f64::to_bits))),
                "duplicate observation time and level"
            );
            observations.push(Observation {
                time,
                vertical,
                value: value.is_finite().then_some(value),
            });
        }
        observations.sort_by_key(|r| r.time);
        Ok(Series {
            field: self.field.clone(),
            units: attr(field, "units"),
            latitude: lat,
            longitude: wrap(lon),
            vertical_units,
            observations,
            bytes: body.len(),
            files: vec![w.path.clone()],
        })
    }
}

impl Series {
    fn append(&mut self, mut other: Self) -> Result<()> {
        ensure!(
            self.field == other.field
                && self.units == other.units
                && self.vertical_units == other.vertical_units
                && (self.latitude - other.latitude).abs() < 1e-5
                && wrap(self.longitude - other.longitude).abs() < 1e-5,
            "archive grid or units changed between files"
        );
        ensure!(
            self.observations.len() + other.observations.len() <= MAX_OUTPUT as usize,
            "too many observations, narrow the time window"
        );
        self.bytes += other.bytes;
        self.files.append(&mut other.files);
        self.observations.append(&mut other.observations);
        Ok(())
    }
}

impl Client {
    /// Read a point from NOAA PSL using timestamp selection on the server.
    /// All responses share one byte budget and are decoded in memory.
    pub async fn reanalysis(&self, request: &Reanalysis, max_bytes: usize) -> Result<Series> {
        ensure!(
            (1..=16 * 1024 * 1024).contains(&max_bytes),
            "use a response budget between one byte and 16 MiB"
        );
        let mut series: Option<Series> = None;
        let mut left = max_bytes;
        for w in request.windows()? {
            let url = request.url(&w)?;
            let data = self
                .bounded_body(url.as_str(), None, left, "reanalysis")
                .await
                .with_context(|| format!("could not read {} from {}", request.field, w.path))?;
            left -= data.len();
            let part = request
                .parse(&w, &data)
                .with_context(|| format!("invalid response for {}", w.path))?;
            if let Some(current) = &mut series {
                current.append(part)?;
            } else {
                series = Some(part);
            }
        }
        let result = series.context("no archive files")?;
        ensure!(
            !result.observations.is_empty(),
            "no observations in requested interval"
        );
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Build a tiny classic file with the CF station/profile layout. Numeric
    // vectors are contiguous here, the live service also uses record variables.
    fn fixture(levels: [f32; 3]) -> Vec<u8> {
        fn word(b: &mut Vec<u8>, n: u32) {
            b.extend(n.to_be_bytes());
        }
        fn string(b: &mut Vec<u8>, v: &str) {
            word(b, v.len() as u32);
            b.extend(v.as_bytes());
            b.resize(b.len().next_multiple_of(4), 0);
        }
        let mut b = b"CDF\x01".to_vec();
        for n in [0, 10, 2] {
            word(&mut b, n);
        }
        string(&mut b, "station");
        word(&mut b, 1);
        string(&mut b, "obs");
        word(&mut b, 3);
        for n in [0, 0, 11, 5] {
            word(&mut b, n);
        }
        let mut starts = Vec::new();
        for (name, unit, dim) in [
            ("latitude", "degrees_north", 0),
            ("longitude", "degrees_east", 0),
            ("time", "Hour since 1980-12-31T00:00:00Z", 1),
            ("air", "K", 1),
            ("altitude", "millibar", 1),
        ] {
            string(&mut b, name);
            for n in [1, dim, 12, 1] {
                word(&mut b, n);
            }
            string(&mut b, "units");
            word(&mut b, 2);
            string(&mut b, unit);
            word(&mut b, 5);
            word(&mut b, if dim == 0 { 4 } else { 12 });
            starts.push(b.len());
            word(&mut b, 0);
        }
        let header = b.len() as u32;
        for (idx, off) in starts.into_iter().zip([0, 4, 8, 20, 32]) {
            b[idx..idx + 4].copy_from_slice(&(header + off).to_be_bytes());
        }
        for v in [15_f32, 240., 18., 18., 24., 290., f32::NAN, 293.]
            .into_iter()
            .chain(levels)
        {
            word(&mut b, v.to_bits());
        }
        b
    }
    fn selection() -> Reanalysis {
        Reanalysis {
            model: "20cr".into(),
            product: String::new(),
            variable: String::new(),
            level: String::new(),
            field: "air".into(),
            vertical: None,
            latitude: 14.6,
            longitude: 240.,
            start: "1980-11-30T18:00:00Z".parse().unwrap(),
            end: "1981-01-02T00:00:00Z".parse().unwrap(),
        }
    }
    #[test]
    fn reads_profile_and_filters_rounded_endpoints_before_joining() {
        let r = selection();
        let windows = r.windows().unwrap();
        let body = fixture([850., 500., 850.]);
        let mut first = r.parse(&windows[0], &body).unwrap();
        let second = r.parse(&windows[1], &body).unwrap();
        assert_eq!(first.observations.len(), 2);
        assert_eq!(first.observations[0].vertical, Some(850.));
        assert_eq!(first.observations[1].value, None);
        assert_eq!(first.longitude, -120.);
        assert_eq!(first.vertical_units.as_deref(), Some("millibar"));
        assert_eq!(second.observations.len(), 1);
        first.append(second).unwrap();
        assert_eq!(first.observations[2].time, windows[1].start);
        assert_eq!(first.bytes, body.len() * 2);
        assert_eq!(first.files.len(), 2);
    }

    #[test]
    fn rejects_repeated_observations_mixed_grids_and_wrong_vertical() {
        let mut r = selection();
        let w = r.windows().unwrap();
        assert!(r.parse(&w[0], &fixture([850.; 3])).is_err());
        let body = fixture([850., 500., 850.]);
        let mut first = r.parse(&w[0], &body).unwrap();
        let mut second = r.parse(&w[1], &body).unwrap();
        second.latitude += 1.;
        assert!(first.append(second).is_err());
        let mut second = r.parse(&w[1], &body).unwrap();
        second.units = Some("F".into());
        assert!(first.append(second).is_err());
        r.vertical = Some(500.);
        assert!(r.parse(&w[1], &body).is_err());
    }
    #[test]
    fn coalesces_months_and_splits_archive_files() {
        let mut r = selection();
        let w = r.windows().unwrap();
        assert_eq!(w.len(), 2);
        assert_eq!(w[0].path, "20thC_ReanV3/2mSI/air.2m.1980.nc");
        assert_eq!(w[1].path, "20thC_ReanV3/2mMO/air.2m.1981.nc");
        assert_eq!(w[0].end + chrono::Duration::seconds(1), w[1].start);
        assert!(r.url(&w[0]).unwrap().as_str().contains("longitude=-120&"));
        r.model = "narr".into();
        r.product = "pressure".into();
        r.vertical = Some(850.);
        let w = r.windows().unwrap();
        assert_eq!(w.len(), 3);
        assert!(r.url(&w[0]).unwrap().as_str().ends_with("vertCoord=850"));
        assert!(r.parse(&w[0], b"<html>").is_err());
    }
    #[test]
    fn refuses_invalid_or_excessive_station_queries() {
        let mut r = selection();
        r.model = "gfs".into();
        assert!(r.windows().is_err());
        r.model = "narr".into();
        r.product = "pressure".into();
        r.end = "1985-01-01T00:00:00Z".parse().unwrap();
        assert!(r.windows().is_err());
        r.product = "monolevel".into();
        r.field = "air&x".into();
        assert!(r.windows().is_err());
        r.field = "air".into();
        r.latitude = 91.;
        assert!(r.windows().is_err());
        r.latitude = 14.6;
        r.end = r.start - chrono::Duration::seconds(1);
        assert!(r.windows().is_err());
    }
}
