pub use super::storage::Transfer;
use super::{
    storage::Object,
    variable::{Array, Variable},
};
use crate::{Client, Format, Source, geo::wrap};
use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Utc};
use serde::Serialize;
use std::{ops::RangeInclusive, path::Path};

#[derive(Debug, Clone, Copy)]
pub enum Cell {
    Point { lat: f64, lon: f64 },
    Index { row: usize, column: usize },
}

#[derive(Debug, Clone)]
pub struct Read {
    pub cell: Cell,
    /// Field name for a spatial file with multiple variables.
    pub variable: Option<String>,
    /// Zero-based member index for ensemble arrays.
    pub member: Option<usize>,
    /// Inclusive range of zero-based time indices.
    pub steps: Option<(usize, usize)>,
}

impl Read {
    pub fn new(cell: Cell) -> Self {
        Self {
            cell,
            variable: None,
            member: None,
            steps: None,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Series {
    pub variable: Option<String>,
    pub units: Option<String>,
    pub reference_time: DateTime<Utc>,
    pub row: usize,
    pub column: usize,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub member: Option<usize>,
    pub shape: Vec<usize>,
    pub times: Vec<DateTime<Utc>>,
    pub values: Vec<Option<f32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transfer: Option<Transfer>,
}

impl Client {
    /// Resolve a published variable file, including a new collection discovered
    /// at runtime, and verify the embedded run timestamp against the manifest.
    pub async fn om_series(
        &self,
        collection: &str,
        run: Option<DateTime<Utc>>,
        query: &Read,
        max_bytes: u64,
    ) -> Result<Series> {
        self.om_forecasts(collection, run, query, None, max_bytes)
            .await?
            .pop()
            .context("missing OM series")
    }

    /// Read an inclusive range of up to 64 ensemble members from one run.
    /// Leave `query.member` unset. The transfer reported on the first series
    /// covers the entire group. All members share a byte limit and validator.
    pub async fn om_members(
        &self,
        collection: &str,
        run: Option<DateTime<Utc>>,
        query: &Read,
        members: RangeInclusive<usize>,
        max_bytes: u64,
    ) -> Result<Vec<Series>> {
        ensure!(
            query.member.is_none(),
            "choose a single member or a member range"
        );
        ensure!(
            !members.is_empty() && members.end() - members.start() < 64,
            "select 1..64 consecutive members"
        );
        self.om_forecasts(collection, run, query, Some(members), max_bytes)
            .await
    }

    async fn om_forecasts(
        &self,
        collection: &str,
        run: Option<DateTime<Utc>>,
        query: &Read,
        members: Option<RangeInclusive<usize>>,
        max_bytes: u64,
    ) -> Result<Vec<Series>> {
        let variable = query
            .variable
            .as_deref()
            .context("provide a variable name")?;
        let model = self
            .om_run(collection, super::Layout::Variable, run)
            .await?;
        let source = model.variable(variable)?;
        let file = Object::remote(self, &source.url, max_bytes).await?;
        let mut series = extract(file, query, members).await?;
        ensure!(
            series
                .iter()
                .all(|s| s.reference_time == model.metadata.reference_time),
            "wrong forecast cycle"
        );
        for s in &mut series {
            s.variable = Some(variable.to_owned());
        }
        Ok(series)
    }

    /// Read a single cell of an OM v3 data_run or data_spatial file. Never
    /// writes a file and never falls back to a whole-object transfer.
    pub async fn om_read(&self, source: &Source, query: &Read, max_bytes: u64) -> Result<Series> {
        ensure!(
            source.format == Format::Om && source.stac.is_none(),
            "expected a direct OM source"
        );
        let file = Object::remote(self, &source.url, max_bytes).await?;
        let mut data = extract(file, query, None)
            .await?
            .pop()
            .context("missing OM series")?;
        if data.variable.is_none()
            && let Some(path) = source.url.strip_prefix(super::ROOT)
            && path.starts_with("/data_run/")
            && let Some(name) = path.rsplit('/').next().and_then(|s| s.strip_suffix(".om"))
        {
            super::validate_id(name)?;
            ensure!(
                query.variable.as_deref().is_none_or(|v| v == name),
                "wrong OM variable file"
            );
            data.variable = Some(name.to_owned());
        }
        Ok(data)
    }
}

/// Read a local OM v3 forecast using the file's embedded coordinate metadata.
pub async fn read(path: impl AsRef<Path>, query: &Read) -> Result<Series> {
    extract(Object::local(path.as_ref())?, query, None)
        .await?
        .pop()
        .context("missing OM series")
}

fn attr<'a>(attrs: &'a [Variable], name: &str) -> Option<&'a Variable> {
    attrs.iter().find(|v| v.name == name)
}
fn timestamp(seconds: i64) -> Result<DateTime<Utc>> {
    DateTime::from_timestamp(seconds, 0).context("invalid OM timestamp")
}
async fn extract(
    mut file: Object<'_>,
    query: &Read,
    members: Option<RangeInclusive<usize>>,
) -> Result<Vec<Series>> {
    let root = Variable::root(&mut file).await?;
    let attrs = root.children(&mut file).await?;
    let spatial = root.array.is_none();
    let field = if spatial {
        let name = query
            .variable
            .as_deref()
            .context("provide the variable to read from the spatial OM file")?;
        attr(&attrs, name)
            .with_context(|| format!("field {name} unavailable in spatial OM file"))?
    } else {
        if let Some(name) = query.variable.as_deref() {
            ensure!(
                root.name.is_empty() || root.name == name,
                "single-variable file has a different field"
            );
        }
        &root
    };
    let details = if spatial {
        field.children(&mut file).await?
    } else {
        vec![]
    };
    let units = attr(if spatial { &details } else { &attrs }, "unit").and_then(|v| v.text.clone());
    let reference_time = timestamp(
        attr(&attrs, "forecast_reference_time")
            .and_then(|a| a.integer)
            .context("missing forecast reference time")?,
    )?;
    let array = field
        .array
        .as_ref()
        .context("expected an OM weather array")?;
    let names = attr(&attrs, "coordinates")
        .and_then(|c| c.text.as_deref())
        .context("missing OM coordinate names")?;
    let names: Vec<_> = names.split_whitespace().collect();
    ensure!(
        matches!(
            names.as_slice(),
            ["lat", "lon"]
                | ["lat", "lon", "time"]
                | ["lat", "lon", "member"]
                | ["lat", "lon", "member", "time"]
        ) && names.len() == array.shape.len()
            && (names.last() == Some(&"time")) != spatial,
        "unsupported OM coordinates {names:?} for shape {:?}",
        array.shape
    );
    let grid = attr(&attrs, "crs_wkt")
        .and_then(|s| s.text.as_deref())
        .unwrap_or_default();
    let (row, column, latitude, longitude) = match query.cell {
        Cell::Index { row, column } => (row, column, None, None),
        Cell::Point { lat, lon } => {
            let (r, c, y, x) = file
                .locate(grid, array.shape[0], array.shape[1], lat, lon)
                .await?;
            (r, c, Some(y), Some(x))
        }
    };
    let selected = if names.contains(&"member") {
        let range = members
            .or_else(|| query.member.map(|m| m..=m))
            .context("provide a zero-based member index")?;
        ensure!(
            *range.end() < array.shape[2],
            "member outside 0..{}",
            array.shape[2] - 1
        );
        range.map(Some).collect::<Vec<_>>()
    } else {
        ensure!(
            query.member.is_none() && members.is_none(),
            "field has no ensemble dimension"
        );
        vec![None]
    };
    let times = if spatial {
        vec![timestamp(
            attr(&attrs, "valid_time")
                .and_then(|a| a.integer)
                .context("missing OM valid time")?,
        )?]
    } else {
        let t = attr(&attrs, "time")
            .and_then(|a| a.array.as_ref())
            .context("missing OM time array")?;
        ensure!(
            t.shape.last() == array.shape.last(),
            "OM time dimension mismatch"
        );
        t.time(&mut file)
            .await?
            .into_iter()
            .map(timestamp)
            .collect::<Result<Vec<_>>>()?
    };
    ensure!(
        times.windows(2).all(|t| t[0] < t[1]),
        "unordered OM forecast times"
    );
    let (first, last) = query.steps.unwrap_or((0, times.len() - 1));
    ensure!(
        first <= last && last < times.len(),
        "OM step must be in 0..{}",
        times.len() - 1
    );
    ensure!(
        (last - first + 1) * selected.len() <= 2_000_000,
        "too many member time steps"
    );
    if let [Some(a), .., Some(b)] = selected.as_slice() {
        ensure!(!spatial, "member ranges require a variable file");
        array
            .prefetch_members(
                &mut file,
                &[row, column, *a, first],
                &[row, column, *b, first],
            )
            .await?;
    }
    let mut result = Vec::with_capacity(selected.len());
    for member in selected {
        let mut idx = vec![row, column];
        idx.extend(member);
        let values = read_values(&mut file, array, idx, first, last, spatial).await?;
        result.push(Series {
            variable: (!field.name.is_empty()).then(|| field.name.clone()),
            units: units.clone(),
            reference_time,
            row,
            column,
            latitude,
            longitude,
            member,
            shape: array.shape.clone(),
            times: times[first..=last].to_vec(),
            values,
            transfer: None,
        });
    }
    result.first_mut().context("empty member range")?.transfer = file.usage;
    Ok(result)
}

pub(super) async fn read_values(
    file: &mut Object<'_>,
    array: &Array,
    mut idx: Vec<usize>,
    first: usize,
    last: usize,
    spatial: bool,
) -> Result<Vec<Option<f32>>> {
    let mut values = Vec::with_capacity(last - first + 1);
    let mut i = first;
    while i <= last {
        if !spatial {
            idx.push(i);
        }
        let tile = array.locate(&idx)?;
        let data = array.values(file, &tile).await?;
        let count = if spatial {
            1
        } else {
            (last + 1 - i).min(tile.width - i % array.last_chunk())
        };
        values.extend_from_slice(&data[tile.index..tile.index + count]);
        i += count;
        if !spatial {
            idx.pop();
        }
    }
    Ok(values)
}

// The regular geographic CRS describes the centres of the corner cells.
pub(super) fn geographic(
    wkt: &str,
    rows: usize,
    cols: usize,
    lat: f64,
    lon: f64,
) -> Result<(usize, usize, f64, f64)> {
    ensure!(
        (-90.0..=90.).contains(&lat) && (-180.0..=360.).contains(&lon),
        "invalid coordinates"
    );
    if rows == 1 && wkt.starts_with("GEOGCRS[\"Reduced Gaussian Grid\"") {
        if wkt.contains(" Area (ECMWF)") {
            return super::projection::europe(wkt, cols, lat, lon);
        }
        return super::projection::octahedral(cols, lat, lon);
    }
    ensure!(rows > 1 && cols > 1, "use --row and --column for this grid");
    let bbox = wkt
        .split_once("BBOX[")
        .and_then(|(_, s)| s.split_once(']'))
        .context("missing geographic bounds")?
        .0;
    let b = bbox
        .split(',')
        .map(|s| s.trim().parse::<f64>())
        .collect::<Result<Vec<_>, _>>()?;
    let [south, west, north, east] = b[..] else {
        anyhow::bail!("invalid OM geographic bounds")
    };
    // The 1/12-degree marine grids have half-cell origins and one extra
    // row beyond the pole. Use the exact spacing and exclude that row.
    if (rows, cols) == (2041, 4320)
        && wkt.starts_with("GEOGCRS[\"WGS 84\"")
        && [
            (south, -80.),
            (west, -180.),
            (north, 90.),
            (east, 180. - 1. / 12.),
        ]
        .iter()
        .all(|&(a, b)| (a - (b + 1. / 24.)).abs() < 0.00005)
    {
        ensure!(lat >= -80., "point outside OM grid");
        let row = (((lat + 80.) * 12.).floor() as usize).min(2039);
        let column = (((lon + 180.).rem_euclid(360.) * 12.).floor() as usize) % cols;
        return Ok((
            row,
            column,
            (row as f64 + 0.5) / 12. - 80.,
            (column as f64 + 0.5) / 12. - 180.,
        ));
    }
    ensure!(
        south >= -90.
            && north <= 90.
            && north > south
            && west.is_finite()
            && east > west
            && east - west <= 360.,
        "invalid OM geographic bounds"
    );
    if !wkt.starts_with("GEOGCRS[\"WGS 84\"") {
        return super::projection::projected(wkt, [south, west, north, east], rows, cols, lat, lon);
    }
    let dx = (east - west) / (cols - 1) as f64;
    let dy = (north - south) / (rows - 1) as f64;
    let x = (lon - west + dx * 0.5).rem_euclid(360.) - dx * 0.5;
    let col = (x / dx).round().clamp(0., (cols - 1) as f64) as usize;
    let row = ((lat - south) / dy).round().clamp(0., (rows - 1) as f64) as usize;
    let cy = south + row as f64 * dy;
    let cx = wrap(west + col as f64 * dx);
    ensure!(
        (cy - lat).abs() <= 0.5 * dy + 1e-6 && wrap(cx - lon).abs() <= 0.5 * dx + 1e-6,
        "point outside OM grid"
    );
    Ok((row, col, cy, cx))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn location_wraps_longitude_and_rejects_unsupported_axes() {
        let world = "GEOGCRS[\"WGS 84\",BBOX[-90,-180,90,179.75]]";
        assert_eq!(
            geographic(world, 721, 1440, 14.6, 120.98).unwrap(),
            (418, 1204, 14.5, 121.)
        );
        assert_eq!(geographic(world, 721, 1440, 0., 179.99).unwrap().1, 0);
        assert!(geographic(world, 1, 1440, 0., 0.).is_err());
        assert!(geographic("PROJCRS[]", 500, 300, 0., 0.).is_err());
        assert!(geographic("GEOGCRS[\"WGS 84\",BBOX[48,12,51,19]]", 100, 100, 1., 0.).is_err());
    }
    #[test]
    fn marine_grid_skips_the_padding_row_above_the_pole() {
        let wkt = "GEOGCRS[\"WGS 84\",BBOX[-79.958336,-179.95833,90.041664,179.95836]]";
        let (r, c, y, x) = geographic(wkt, 2041, 4320, 21.54, 122.54).unwrap();
        assert_eq!((r, c), (1218, 3630));
        assert!((y - 21.5416667).abs() < 1e-6 && (x - 122.5416667).abs() < 1e-6);
        assert_eq!(geographic(wkt, 2041, 4320, 90., 180.).unwrap().0, 2039);
        assert!(geographic(wkt, 2041, 4320, -82., 0.).is_err());
        assert!(geographic(wkt, 2040, 4320, 10., 0.).is_err());
    }
}
