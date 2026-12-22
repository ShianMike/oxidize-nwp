use super::{Array, DateTime, Utc, read::Reader};
use crate::{Location, geo::Lookup};
use anyhow::{Context, Result, bail, ensure};
use chrono::{Duration, NaiveDate, NaiveDateTime};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Default)]
pub struct Selection {
    pub field: String,
    pub latitude: f64,
    pub longitude: f64,
    pub run: Option<DateTime<Utc>>,
    pub hour: Option<u32>,
    pub level: Option<f64>,
    pub member: Option<i32>,
    /// Named, inclusive index ranges. Defaults to index zero.
    pub indices: BTreeMap<String, (usize, usize)>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Point {
    pub indices: BTreeMap<String, usize>,
    pub coordinates: BTreeMap<String, f64>,
    pub time: Option<DateTime<Utc>>,
    /// Nominal initialization for a reforecast. The actual historical
    /// initialization is read from its auxiliary time coordinate.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub forecast_time: Option<DateTime<Utc>>,
    pub valid_time: Option<DateTime<Utc>>,
    pub value: Option<f64>,
}

fn seconds(unit: &str) -> Result<f64> {
    match unit {
        "days" | "day" => Ok(86400.),
        "hours" | "hour" => Ok(3600.),
        "minutes" | "minute" => Ok(60.),
        "seconds" | "second" => Ok(1.),
        "milliseconds" => Ok(0.001),
        "nanoseconds" => Ok(1e-9),
        _ => bail!("unsupported time unit {unit}"),
    }
}
pub(super) fn epoch(axis: &Array) -> Result<(DateTime<Utc>, f64)> {
    let (unit, origin) = axis
        .units
        .as_deref()
        .and_then(|v| v.split_once(" since "))
        .context("missing UTC time units")?;
    ensure!(
        matches!(
            axis.attributes["calendar"].as_str(),
            None | Some("gregorian" | "standard" | "proleptic_gregorian")
        ),
        "unsupported calendar"
    );
    let origin = origin.trim_end_matches('Z').replace('T', " ");
    let start = NaiveDateTime::parse_from_str(&origin, "%Y-%m-%d %H:%M:%S%.f").or_else(|_| {
        NaiveDate::parse_from_str(&origin, "%Y-%m-%d").map(|v| v.and_time(chrono::NaiveTime::MIN))
    })?;
    Ok((start.and_utc(), seconds(unit)?))
}
pub(super) fn advance(t: DateTime<Utc>, s: f64) -> Result<DateTime<Utc>> {
    ensure!(s.is_finite() && s.abs() < 1e13, "invalid time coordinate");
    t.checked_add_signed(Duration::milliseconds((s * 1000.).round() as i64))
        .context("time coordinate overflow")
}

// Keep non-spatial axes shared until every cell has been located.
pub(super) fn locate(
    cells: &mut [Point],
    sites: &[Location],
    name: &str,
    values: &[f64],
    circular: bool,
) -> Result<()> {
    let lookup = Lookup::new(values, circular);
    for (cell, site) in cells.iter_mut().zip(sites) {
        let x = if circular {
            site.longitude
        } else {
            site.latitude
        };
        let i = lookup
            .find(x)
            .with_context(|| format!("site {:?} on {name}", site.id))?;
        cell.indices.insert(name.into(), i);
        cell.coordinates.insert(name.into(), values[i]);
    }
    Ok(())
}

pub(super) fn combine(rows: Vec<Point>, cells: Vec<Point>) -> Result<Vec<Point>> {
    ensure!(
        cells.len() * rows.len() <= 1024,
        "over 1024 Zarr samples across sites"
    );
    let mut points = Vec::with_capacity(cells.len() * rows.len());
    for cell in cells {
        for row in &rows {
            let mut p = row.clone();
            p.indices.extend(cell.indices.clone());
            p.coordinates.extend(cell.coordinates.clone());
            points.push(p);
        }
    }
    Ok(points)
}

impl Selection {
    pub fn new(field: impl Into<String>, latitude: f64, longitude: f64) -> Self {
        Self {
            field: field.into(),
            latitude,
            longitude,
            ..Default::default()
        }
    }
    pub fn select(mut self, name: &str, first: usize, last: usize) -> Result<Self> {
        ensure!(
            first <= last && self.indices.insert(name.into(), (first, last)).is_none(),
            "invalid range or repeated axis {name}"
        );
        Ok(self)
    }

    pub(super) async fn points(
        &self,
        reader: &mut Reader<'_>,
        arrays: &BTreeMap<String, Array>,
        array: &Array,
        sites: &[Location],
    ) -> Result<Vec<Point>> {
        self.points_with_axes(reader, arrays, array, sites, None)
            .await
    }

    pub(super) async fn points_with_axes(
        &self,
        reader: &mut Reader<'_>,
        arrays: &BTreeMap<String, Array>,
        array: &Array,
        sites: &[Location],
        axes: Option<BTreeMap<String, Vec<f64>>>,
    ) -> Result<Vec<Point>> {
        let has = |names: &[&str]| array.dimensions.iter().any(|d| names.contains(&d.as_str()));
        ensure!(
            has(&["lat", "latitude"]) && has(&["lon", "longitude"]),
            "expected 1D latitude and longitude coordinates"
        );
        ensure!(
            self.indices.keys().all(|d| array.dimensions.contains(d)),
            "selection contains an unknown dimension"
        );
        ensure!(
            self.level.is_none() || has(&["level", "pressure_level"]),
            "field has no level axis"
        );
        ensure!(
            self.run.is_none() || has(&["time", "forecast_time", "init_time"]),
            "field has no time axis"
        );
        ensure!(
            self.hour.is_none() || has(&["prediction_timedelta", "lead_time", "lead"]),
            "field has no forecast lead axis"
        );
        ensure!(
            self.member.is_none() || has(&["sample", "number", "realization", "member"]),
            "field has no member axis"
        );
        let mut points = vec![Point::default()];
        let mut cells = vec![Point::default(); sites.len()];
        let mut lead = None;
        let mut axes = match axes {
            Some(a) => a,
            None => reader.axes(array, arrays).await?,
        };
        for (d, &n) in array.dimensions.iter().zip(&array.shape) {
            let name = d.as_str();
            let axis = arrays.get(name);
            if matches!(name, "lat" | "latitude" | "lon" | "longitude") {
                ensure!(
                    !self.indices.contains_key(d),
                    "conflicting selection for {d}"
                );
                let coord = axes
                    .get(name)
                    .with_context(|| format!("missing coordinate {d}"))?;
                locate(
                    &mut cells,
                    sites,
                    name,
                    coord,
                    matches!(name, "lon" | "longitude"),
                )?;
                continue;
            }
            let base = if matches!(name, "time" | "forecast_time" | "init_time")
                && axis.is_some_and(|a| a.units.is_some())
            {
                Some(epoch(axis.unwrap())?)
            } else {
                None
            };
            let goal = match name {
                "level" | "pressure_level" => self.level,
                "sample" | "number" | "realization" | "member" => self.member.map(f64::from),
                "time" | "forecast_time" | "init_time" if self.run.is_some() => {
                    let (t, s) = base.context("unknown initialization time units")?;
                    Some((self.run.unwrap() - t).num_milliseconds() as f64 / (s * 1000.))
                }
                "prediction_timedelta" | "lead_time" | "lead"
                    if name != "lead"
                        || axis.is_some_and(|a| a.units.is_some())
                        || self.hour.is_some() =>
                {
                    let scale = seconds(
                        axis.and_then(|a| a.units.as_deref())
                            .context("missing lead units")?,
                    )?;
                    lead = Some((d, scale));
                    self.hour.map(|h| h as f64 * 3600. / scale)
                }
                _ => None,
            };
            ensure!(
                goal.is_none() || !self.indices.contains_key(d),
                "conflicting selection for {d}"
            );
            let values = axes.remove(name);
            let (first, last) = if let Some(x) = goal {
                let coords = values
                    .as_ref()
                    .with_context(|| format!("missing coordinate {d}"))?;
                let index = coords
                    .iter()
                    .position(|v| (v - x).abs() < 1e-7)
                    .with_context(|| format!("no exact coordinate for {d}"))?;
                (index, index)
            } else {
                self.indices.get(d).copied().unwrap_or((0, 0))
            };
            ensure!(
                first <= last
                    && last < n
                    && last - first < 1024
                    && points.len() * (last - first + 1) <= 1024,
                "range outside {d} or over 1024 samples"
            );
            let mut next = Vec::new();
            for point in points {
                for index in first..=last {
                    let mut p = point.clone();
                    p.indices.insert(d.clone(), index);
                    if let Some(v) = &values {
                        p.coordinates.insert(d.clone(), v[index]);
                        if let Some((t, scale)) = base {
                            p.time = Some(advance(t, v[index] * scale)?);
                        }
                    }
                    next.push(p);
                }
            }
            points = next;
        }
        points = combine(points, cells)?;
        if has(&["hindcast_year"]) {
            let time = arrays
                .get("time")
                .context("reforecast needs an auxiliary time coordinate")?;
            for p in &mut points {
                p.forecast_time = p.time.take();
            }
            auxiliary_time(reader, "time", time, &mut points).await?;
        }
        for point in &mut points {
            point.valid_time = match (point.time, lead) {
                (Some(t), Some((d, scale))) => Some(advance(
                    t,
                    point
                        .coordinates
                        .get(d)
                        .context("missing forecast lead coordinate")?
                        * scale,
                )?),
                (t, None) => t,
                _ => None,
            };
        }
        if let Some(valid) = arrays.get("valid_time")
            && valid
                .dimensions
                .iter()
                .all(|d| array.dimensions.contains(d))
        {
            auxiliary_time(reader, "valid_time", valid, &mut points).await?;
        }
        Ok(points)
    }
}

async fn auxiliary_time(
    reader: &mut Reader<'_>,
    key: &str,
    axis: &Array,
    points: &mut [Point],
) -> Result<()> {
    let (width, size) = axis.layout()?;
    let (base, scale) = epoch(axis)?;
    for p in points.iter() {
        ensure!(
            axis.dimensions
                .iter()
                .zip(&axis.shape)
                .all(|(d, n)| p.indices.get(d).is_some_and(|i| i < n)),
            "mismatched {key} dimensions"
        );
    }
    reader
        .sample(axis, key, points, width, size)
        .await
        .with_context(|| format!("reading {key}"))?;
    for p in points {
        let x = p.value.take().with_context(|| format!("missing {key}"))?;
        let t = advance(base, x * scale)?;
        p.coordinates.insert(key.into(), x);
        if key == "time" {
            p.time = Some(t);
        } else {
            p.valid_time = Some(t);
        }
    }
    Ok(())
}
