//! Utah HRRR stores split consolidated metadata by level and variable.
//! Native axes are metres from the Lambert origin in grid/projparams.json.
use super::{
    Array, Point, Selection,
    read::Reader,
    safe,
    select::{advance, combine, epoch},
};
use crate::{Location, geo::Lookup, lambert::Lambert};
use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Timelike, Utc};
use std::collections::BTreeMap;

pub(super) struct Store {
    pub url: String,
    run: DateTime<Utc>,
    forecast: bool,
}
const X: &str = "projection_x_coordinate";
const Y: &str = "projection_y_coordinate";

impl Store {
    pub fn resolve(store: &str, q: Option<&Selection>) -> Result<Option<Self>> {
        let (prefix, kind) = match store {
            "hrrr" => ("sfc", "fcst"),
            "hrrr-anl" => ("sfc", "anl"),
            "hrrr-prs" => ("prs", "anl"),
            _ => return Ok(None),
        };
        let q = q.context("use --field LEVEL/VARIABLE with --run and a site")?;
        let run = q
            .run
            .context("an explicit UTC run is required for HRRR Zarr")?;
        ensure!(
            run.minute() == 0 && run.second() == 0 && run.nanosecond() == 0,
            "use a whole UTC hour"
        );
        let (level, var) = q
            .field
            .split_once('/')
            .context("use LEVEL/VARIABLE, e.g. 2m_above_ground/TMP")?;
        ensure!(
            safe(level) && safe(var) && q.member.is_none() && q.level.is_none(),
            "select one HRRR level and variable in --field"
        );
        let forecast = kind == "fcst";
        ensure!(
            q.indices.keys().all(|key| forecast && key == "time")
                && (q.indices.is_empty() || q.hour.is_none()),
            "select a forecast hour or an inclusive time index range"
        );
        ensure!(
            if forecast {
                q.hour != Some(0)
            } else {
                q.hour.unwrap_or_default() == 0
            },
            "use hrrr-anl or hrrr-prs for analysis and hrrr for positive leads"
        );
        let day = run.format("%Y%m%d");
        let h = run.format("%H");
        let url = format!(
            "https://hrrrzarr.s3.amazonaws.com/{prefix}/{day}/{day}_{h}z_{kind}.zarr/{}",
            q.field
        );
        Ok(Some(Self { url, run, forecast }))
    }

    pub async fn points(
        &self,
        q: &Selection,
        reader: &mut Reader<'_>,
        arrays: &BTreeMap<String, Array>,
        a: &Array,
        sites: &[Location],
    ) -> Result<Vec<Point>> {
        ensure!(
            if self.forecast {
                a.dimensions == ["time", Y, X]
            } else {
                a.dimensions == [Y, X]
            },
            "unexpected HRRR axes"
        );
        let origin = arrays
            .get("forecast_reference_time")
            .context("missing initialization coordinate")?;
        ensure!(
            origin.shape.is_empty() && origin.compressor.is_null() && origin.dtype == "<f8",
            "unexpected initialization encoding"
        );
        let raw = reader.whole("forecast_reference_time/0", 8).await?;
        let (epoch_time, scale) = epoch(origin)?;
        let run = advance(
            epoch_time,
            origin.value(&raw)?.context("missing initialization time")? * scale,
        )?;
        ensure!(run == self.run, "initialization differs from requested run");
        let axes = reader.axes(a, arrays).await?;
        let xs = axes.get(X).context("missing projected x axis")?;
        let ys = axes.get(Y).context("missing projected y axis")?;
        let phi = 38.5_f64.to_radians();
        let proj = Lambert::spherical(6_371_229., phi, phi, -97.5)?;
        let (_, y0) = proj.xy(38.5, -97.5);
        let ix = Lookup::new(xs, false);
        let iy = Lookup::new(ys, false);
        let mut cells = Vec::with_capacity(sites.len());
        for site in sites {
            let (px, py) = proj.xy(site.latitude, site.longitude);
            let i = ix
                .find(px)
                .with_context(|| format!("site {:?} outside HRRR x axis", site.id))?;
            let j = iy
                .find(py - y0)
                .with_context(|| format!("site {:?} outside HRRR y axis", site.id))?;
            let (lat, lon) = proj.ll(xs[i], ys[j] + y0);
            cells.push(Point {
                indices: BTreeMap::from([(X.into(), i), (Y.into(), j)]),
                coordinates: BTreeMap::from([
                    ("latitude".into(), lat),
                    ("longitude".into(), lon),
                    (X.into(), xs[i]),
                    (Y.into(), ys[j]),
                ]),
                ..Default::default()
            });
        }
        let base = Point {
            time: Some(run),
            valid_time: Some(run),
            ..Default::default()
        };
        if !self.forecast {
            return combine(vec![base], cells);
        }
        let time = axes.get("time").context("missing HRRR valid times")?;
        let (t0, scale) = epoch(&arrays["time"])?;
        let (first, last) = q
            .indices
            .get("time")
            .copied()
            .unwrap_or((0, if q.hour.is_some() { time.len() - 1 } else { 0 }));
        ensure!(
            first <= last && last < time.len() && last - first < 1024,
            "time range outside HRRR forecast"
        );
        let mut out = vec![];
        for (idx, &value) in time.iter().enumerate().take(last + 1).skip(first) {
            let valid = advance(t0, value * scale)?;
            let lead = valid - run;
            ensure!(
                lead.num_hours() > 0 && lead == chrono::Duration::hours(lead.num_hours()),
                "invalid HRRR forecast time"
            );
            if q.hour.is_some_and(|h| i64::from(h) != lead.num_hours()) {
                continue;
            }
            let mut p = base.clone();
            p.valid_time = Some(valid);
            p.indices.insert("time".into(), idx);
            p.coordinates
                .insert("forecast_period".into(), lead.num_hours() as f64);
            out.push(p);
        }
        ensure!(
            !out.is_empty(),
            "forecast lead is absent from this HRRR cycle"
        );
        combine(out, cells)
    }
}

#[test]
fn named_stores_require_matching_cycle_and_product() {
    let mut q = Selection::new("850mb/TMP", 35., -97.);
    assert!(Store::resolve("hrrr", Some(&q)).is_err());
    q.run = Some("2025-01-01T00:00:00Z".parse().unwrap());
    q.hour = Some(2);
    assert!(
        Store::resolve("hrrr", Some(&q))
            .unwrap()
            .unwrap()
            .url
            .ends_with("sfc/20250101/20250101_00z_fcst.zarr/850mb/TMP")
    );
    assert!(Store::resolve("hrrr-prs", Some(&q)).is_err());
    q.hour = Some(0);
    assert!(
        Store::resolve("hrrr-prs", Some(&q))
            .unwrap()
            .unwrap()
            .url
            .ends_with("prs/20250101/20250101_00z_anl.zarr/850mb/TMP")
    );
    assert!(Store::resolve("hrrr", Some(&q)).is_err());
    q.field = "../TMP".into();
    assert!(Store::resolve("hrrr-anl", Some(&q)).is_err());
}
