//! Google Cloud ARCO-ERA5 Zarr v2 stores. Dataset suffixes are revisions.
//! The provisioned time axis extends far beyond the published weather.
use super::{
    Array, Point, Selection,
    read::Reader,
    select::{advance, combine, epoch, locate},
};
use crate::{
    Location,
    geo::{gaussian_latitude, wrap},
};
use anyhow::{Context, Result, ensure};
use chrono::{Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

type Arrays = BTreeMap<String, Array>;
const ROOT: &str = "https://storage.googleapis.com/gcp-public-data-arco-era5/";
const STORES: &[(&str, &str)] = &[
    ("arco-era5", "ar/full_37-1h-0p25deg-chunk-1.zarr-v3"),
    ("arco-era5-ml", "ar/model-level-1h-0p25deg.zarr-v1"),
    ("arco-era5-sfc", "co/single-level-reanalysis.zarr-v2"),
    ("arco-era5-fc", "co/single-level-forecast.zarr-v2"),
    ("arco-era5-moisture", "co/model-level-moisture.zarr-v2"),
];

/// Public hourly stores with geographic point access.
pub fn arco_stores() -> impl ExactSizeIterator<Item = &'static str> {
    STORES.iter().map(|&(name, _)| name)
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Coverage {
    pub valid_time_start: NaiveDate,
    pub valid_time_stop: NaiveDate,
    pub valid_time_stop_era5t: Option<NaiveDate>,
}
impl Coverage {
    fn check(&self, date: NaiveDate) -> Result<()> {
        let end = self
            .valid_time_stop
            .max(self.valid_time_stop_era5t.unwrap_or(self.valid_time_stop));
        ensure!(
            (self.valid_time_start..=end).contains(&date),
            "outside published ARCO dates {} through {end}",
            self.valid_time_start
        );
        Ok(())
    }
}

pub(super) fn url(store: &str) -> Option<String> {
    let store = store.trim_end_matches('/');
    STORES
        .iter()
        .find(|&&(name, path)| store == name || store.strip_prefix(ROOT) == Some(path))
        .map(|(_, path)| format!("{ROOT}{path}"))
}

// Each Gaussian latitude has a different number of points. Compare the nearest
// longitude on every row by great-circle distance. The provider's GRIB_pl gives
// the row lengths in scan order. Check the result against both stored axes.
fn reduced(a: &Array, lat: f64, lon: f64) -> Result<(usize, f64, f64)> {
    let attrs = &a.attributes;
    let pl = attrs["GRIB_pl"]
        .as_array()
        .context("missing Gaussian row counts")?;
    ensure!(
        attrs["GRIB_gridType"] == "reduced_gg" && attrs["GRIB_N"] == 320 && pl.len() == 640,
        "expected an N320 grid"
    );
    static ROWS: std::sync::LazyLock<Vec<f64>> =
        std::sync::LazyLock::new(|| (0..640).map(|row| gaussian_latitude(320, row)).collect());
    let mut best = (0, 0., 0.);
    let mut min = f64::INFINITY;
    let mut start = 0;
    for (j, n) in pl.iter().enumerate() {
        let n = n
            .as_u64()
            .filter(|n| (1..=1280).contains(n))
            .context("invalid N320 grid row")? as usize;
        let i = ((lon.rem_euclid(360.) * n as f64 / 360.).round() as usize) % n;
        let x = i as f64 * 360. / n as f64;
        let y = ROWS[j];
        let distance = ((lat - y).to_radians() * 0.5).sin().powi(2)
            + lat.to_radians().cos()
                * y.to_radians().cos()
                * ((lon - x).to_radians() * 0.5).sin().powi(2);
        if distance < min {
            best = (start + i, y, x);
            min = distance;
        }
        start += n;
    }
    ensure!(
        start == 542080 && a.shape.last() == Some(&start),
        "N320 row counts disagree with field"
    );
    Ok(best)
}

fn coordinate<'a>(arrays: &'a Arrays, name: &str, axis: &str, len: usize) -> Result<&'a Array> {
    let a = arrays
        .get(name)
        .with_context(|| format!("missing {name} axis"))?;
    ensure!(
        a.dimensions == [axis] && a.shape == [len],
        "wrong {name} axis"
    );
    Ok(a)
}

// A few axes have 1.3 million entries or one object per level. Read the
// computed positions, then require the actual stored coordinate to match.
async fn confirm(reader: &mut Reader<'_>, a: &Array, name: &str, pts: &mut [Point]) -> Result<()> {
    let (width, size) = a.layout()?;
    reader
        .sample(a, name, pts, width, size)
        .await
        .with_context(|| format!("reading {name}"))?;
    for p in pts {
        let value = p
            .value
            .take()
            .with_context(|| format!("missing {name} coordinate"))?;
        ensure!(
            (value - p.coordinates[name]).abs() < 1e-6,
            "stored {name} differs from expected ARCO coordinate"
        );
        p.coordinates.insert(name.into(), value);
    }
    Ok(())
}

fn expand(
    pts: Vec<Point>,
    dim: &str,
    range: (usize, usize),
    n: usize,
    value: impl Fn(usize) -> f64,
) -> Result<Vec<Point>> {
    let (start, end) = range;
    ensure!(
        start <= end && end < n && end - start < 128 && pts.len() * (end - start + 1) <= 128,
        "outside {dim} or over 128 ARCO points"
    );
    let mut out = Vec::with_capacity(pts.len() * (end - start + 1));
    for p in pts {
        for i in start..=end {
            let mut v = p.clone();
            v.indices.insert(dim.into(), i);
            v.coordinates.insert(dim.into(), value(i));
            out.push(v);
        }
    }
    Ok(out)
}

pub(super) async fn points(
    q: &Selection,
    reader: &mut Reader<'_>,
    arrays: &Arrays,
    a: &Array,
    coverage: &Coverage,
    sites: &[Location],
) -> Result<Vec<Point>> {
    let dim = |axis: &str| {
        a.dimensions
            .iter()
            .position(|d| d == axis)
            .map(|i| a.shape[i])
    };
    let reduced_grid = dim("values").is_some();
    let forecast = dim("step").is_some();
    let step = if forecast { 12 } else { 1 };
    let vertical = dim("level")
        .map(|n| ("level", n))
        .or_else(|| dim("hybrid").map(|n| ("hybrid", n)));
    let nt = dim("time").context("select a time-dependent weather field")?;
    ensure!(
        q.member.is_none()
            && (q.hour.is_none() || forecast)
            && (q.level.is_none() || vertical.is_some()),
        "field has no matching member, lead or vertical axis"
    );
    ensure!(
        a.dimensions.iter().all(|d| matches!(
            d.as_str(),
            "time" | "step" | "level" | "hybrid" | "latitude" | "longitude" | "values"
        )) && a.dimensions.len()
            == 1 + usize::from(forecast)
                + usize::from(vertical.is_some())
                + if reduced_grid { 1 } else { 2 }
            && q.indices
                .keys()
                .all(|d| dim(d).is_some()
                    && matches!(d.as_str(), "time" | "step" | "level" | "hybrid")),
        "unknown or conflicting ARCO dimension"
    );
    let selection = |d: &str, index: Option<usize>| -> Result<(usize, usize)> {
        let range = q.indices.get(d).copied();
        ensure!(
            index.is_none() || range.is_none(),
            "conflicting selection for {d}"
        );
        range
            .or_else(|| index.map(|i| (i, i)))
            .with_context(|| format!("select {d} with --run, --level or --select"))
    };
    let time = coordinate(arrays, "time", "time", nt)?;
    let (origin, scale) = epoch(time)?;
    ensure!(
        scale == 3600. && nt <= 2_000_000,
        "unexpected ARCO time axis"
    );
    let run = q
        .run
        .map(|t| {
            let span = t - origin;
            let i = span.num_hours();
            ensure!(
                i >= 0 && i % step == 0 && span == Duration::hours(i),
                "no matching initialization on this ARCO time axis"
            );
            Ok::<usize, anyhow::Error>((i / step).try_into()?)
        })
        .transpose()?;
    let mut pts = expand(
        vec![Point::default()],
        "time",
        selection("time", run)?,
        nt,
        |i| i as f64 * step as f64,
    )?;
    for p in &mut pts {
        let t = advance(origin, p.coordinates["time"] * scale)?;
        coverage.check(t.date_naive())?;
        p.time = Some(t);
        p.valid_time = Some(t);
    }
    confirm(reader, time, "time", &mut pts).await?;

    if let Some(n) = dim("step") {
        let axis = coordinate(arrays, "step", "step", n)?;
        ensure!(
            n == 19 && axis.units.as_deref() == Some("hours"),
            "invalid forecast steps"
        );
        let r = selection(
            "step",
            q.hour
                .map(|h| h as usize)
                .or_else(|| (!q.indices.contains_key("step")).then_some(0)),
        )?;
        pts = expand(pts, "step", r, n, |i| i as f64)?;
        confirm(reader, axis, "step", &mut pts).await?;
        for p in &mut pts {
            let valid = advance(p.time.unwrap(), p.coordinates["step"] * 3600.)?;
            coverage.check(valid.date_naive())?;
            p.valid_time = Some(valid);
        }
    }
    if let Some((name, n)) = vertical {
        let axis = coordinate(arrays, name, name, n)?;
        if name == "level" {
            ensure!(n == 37, "unexpected pressure level count");
            let levels = reader.axis(name, axis).await?;
            let index = q
                .level
                .map(|z| {
                    levels
                        .iter()
                        .position(|v| *v == z)
                        .context("unknown pressure level in hPa")
                })
                .transpose()?;
            pts = expand(pts, name, selection(name, index)?, n, |i| levels[i])?;
        } else {
            ensure!(n == 137, "unexpected model level count");
            let index = q
                .level
                .map(|z| {
                    ensure!(
                        z.fract() == 0. && (1.0..=137.).contains(&z),
                        "expected model level 1 through 137"
                    );
                    Ok::<usize, anyhow::Error>(z as usize - 1)
                })
                .transpose()?;
            pts = expand(pts, name, selection(name, index)?, n, |i| (i + 1) as f64)?;
            confirm(reader, axis, name, &mut pts).await?;
        }
    }
    ensure!(
        pts.len() * sites.len() <= 1024,
        "over 1024 Zarr samples across sites"
    );
    let mut cells = vec![Point::default(); sites.len()];
    if reduced_grid {
        for (cell, site) in cells.iter_mut().zip(sites) {
            let (index, lat, lon) = reduced(a, site.latitude, site.longitude)?;
            cell.indices.insert("values".into(), index);
            cell.coordinates.insert("latitude".into(), lat);
            cell.coordinates.insert("longitude".into(), lon);
        }
        for name in ["latitude", "longitude"] {
            confirm(
                reader,
                coordinate(arrays, name, "values", 542080)?,
                name,
                &mut cells,
            )
            .await?;
        }
    } else {
        for (name, circular) in [("latitude", false), ("longitude", true)] {
            let n = dim(name).context("missing spatial dimension")?;
            let vals = reader
                .axis(name, coordinate(arrays, name, name, n)?)
                .await?;
            locate(&mut cells, sites, name, &vals, circular)?;
        }
    }
    for cell in &mut cells {
        let lon = cell.coordinates["longitude"];
        cell.coordinates.insert("longitude".into(), wrap(lon));
    }
    if let Some(v) = arrays.get("valid_time") {
        ensure!(
            v.dimensions
                == if forecast {
                    vec!["time", "step"]
                } else {
                    vec!["time"]
                }
                && v.dimensions
                    .iter()
                    .zip(&v.shape)
                    .all(|(d, n)| dim(d) == Some(*n)),
            "invalid valid_time dimensions"
        );
        let (base, unit) = epoch(v)?;
        for p in &mut pts {
            let hours = (p.valid_time.unwrap() - base).num_seconds() as f64 / unit;
            p.coordinates.insert("valid_time".into(), hours);
        }
        confirm(reader, v, "valid_time", &mut pts).await?;
    }
    let pts = combine(pts, cells)?;
    ensure!(
        pts.iter()
            .all(|p| a.dimensions.iter().all(|d| p.indices.contains_key(d))),
        "unexpected ARCO axes"
    );
    Ok(pts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn exact_roots_dates_and_point_limits() {
        assert_eq!(arco_stores().count(), 5);
        for name in arco_stores() {
            let path = url(name).unwrap();
            assert_eq!(url(&format!("{path}/")).unwrap(), path);
            assert!(url(&format!("{path}.bak")).is_none());
        }
        let window:Coverage=serde_json::from_value(json!({
            "valid_time_start":"1940-01-01","valid_time_stop":"2025-01-31","valid_time_stop_era5t":"2025-02-08"
        })).unwrap();
        for (date, ok) in [
            ("1939-12-31", false),
            ("1940-01-01", true),
            ("2025-02-08", true),
            ("2025-02-09", false),
        ] {
            assert_eq!(window.check(date.parse().unwrap()).is_ok(), ok);
        }
        let time = expand(vec![Point::default()], "time", (1, 16), 17, |i| i as f64).unwrap();
        assert!(expand(time.clone(), "step", (0, 8), 19, |i| i as f64).is_err());
        let pts = expand(time, "step", (0, 7), 19, |i| i as f64).unwrap();
        assert_eq!(pts.len(), 128);
        assert_eq!(pts[127].indices["time"], 16);
        assert_eq!(pts[127].indices["step"], 7);
        assert!(expand(pts, "level", (37, 37), 37, |_| 0.).is_err());
    }

    #[test]
    fn gaussian_lookup_respects_scan_order_wrap_and_row_counts() {
        let mut rows = vec![847; 640];
        // Synthetic row lengths, keeping the N320 point count.
        rows[0] = 846;
        rows[639] = 848;
        let data = json!({"zarr_consolidated_format":1,"metadata":{
            "q/.zarray":{"zarr_format":2,"dtype":"<f4","chunks":[1,542080],"shape":[1,542080],"order":"C","fill_value":null,"compressor":null,"filters":null},
            "q/.zattrs":{"_ARRAY_DIMENSIONS":["time","values"],"GRIB_N":320,"GRIB_pl":rows,"GRIB_gridType":"reduced_gg"}
        }});
        let mut a = super::super::parse(&data).unwrap().remove("q").unwrap();
        let (i, y, x) = reduced(&a, 89.99, -0.001).unwrap();
        assert_eq!((i, x), (0, 0.));
        assert!((y - 89.78488).abs() < 1e-4);
        let south = reduced(&a, -89.99, 180.).unwrap();
        assert_eq!(south.0, 542080 - 424);
        assert!((south.1 + y).abs() < 1e-9);
        assert_eq!(
            reduced(&a, 14.6, -120.).unwrap(),
            reduced(&a, 14.6, 240.).unwrap()
        );
        a.attributes["GRIB_pl"][0] = json!(847);
        assert!(reduced(&a, 0., 0.).is_err());
    }

    #[tokio::test]
    async fn checks_the_actual_model_level_before_reading_the_field() {
        use tiny_http::{Header, Response, Server};
        let server = Server::http("127.0.0.1:0").unwrap();
        let base = format!("http://{}", server.server_addr());
        let handle = std::thread::spawn(move || {
            for (path, number) in [("/time/1095744", 1095744f32), ("/hybrid/136", 136.)] {
                let req = server
                    .recv_timeout(std::time::Duration::from_secs(3))
                    .unwrap()
                    .unwrap();
                assert_eq!(req.url(), path);
                req.respond(
                    Response::from_data(number.to_le_bytes().to_vec())
                        .with_status_code(206)
                        .with_header(Header::from_bytes("Content-Range", "bytes 0-3/4").unwrap()),
                )
                .unwrap();
            }
        });
        let mut data = json!({"zarr_consolidated_format":1,"metadata":{}});
        for (name, dims, shape) in [
            ("time", vec!["time"], vec![1_323_648]),
            ("hybrid", vec!["hybrid"], vec![137]),
            (
                "t",
                vec!["time", "hybrid", "latitude", "longitude"],
                vec![1_323_648, 137, 721, 1440],
            ),
        ] {
            data["metadata"][format!("{name}/.zarray")] = json!({"zarr_format":2,"dtype":"<f4","chunks":vec![1;dims.len()],"shape":shape,"order":"C","fill_value":null,"compressor":null,"filters":null});
            data["metadata"][format!("{name}/.zattrs")] = json!({"_ARRAY_DIMENSIONS":dims});
        }
        data["metadata"]["time/.zattrs"]["units"] = json!("hours since 1900-01-01");
        let arrays = super::super::parse(&data).unwrap();
        let client = crate::Client::new(1).unwrap();
        let mut reader = Reader::new(&client, base, 128);
        let window: Coverage = serde_json::from_value(
            json!({"valid_time_start":"1940-01-01","valid_time_stop":"2025-01-31"}),
        )
        .unwrap();
        let mut q = Selection {
            field: "t".into(),
            run: Some("2025-01-01T00:00:00Z".parse().unwrap()),
            level: Some(137.),
            ..Default::default()
        };
        q.indices.insert("time".into(), (0, 0));
        let err = points(&q, &mut reader, &arrays, &arrays["t"], &window, &[])
            .await
            .unwrap_err();
        assert!(err.to_string().contains("conflicting selection"));
        q.indices.clear();
        let err = points(&q, &mut reader, &arrays, &arrays["t"], &window, &[])
            .await
            .unwrap_err();
        assert!(err.to_string().contains("stored hybrid"), "{err:#}");
        handle.join().unwrap();
    }
}
