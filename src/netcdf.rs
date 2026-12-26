//! Local and range-backed NetCDF metadata, CF-aware slices and grid sampling.
//!
//! Use [read] with a file path or [crate::Client::netcdf] with a remote source.
//! Dimension selections are zero-based, inclusive and named, so the caller does
//! not need to rearrange dimensions to match a particular model convention.
use crate::geo::{Lookup, wrap};
use crate::{Location, validate_locations};
use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Utc};
use netcdf_reader::{NcFile, NcOpenOptions, NcSliceInfo, NcSliceInfoElem, NcVariable, cf};
use serde::Serialize;
use std::{collections::BTreeMap, path::Path};

mod coordinates;
mod dap;
mod gzip;
mod indexed;
mod mapping;
mod reanalysis;
mod remote;
pub use reanalysis::{Observation, Reanalysis, Series};
pub use remote::Transfer;

const MAX_CELLS: u64 = 16_777_216;
const MAX_OUTPUT: u64 = 65_536;

fn open_options() -> NcOpenOptions {
    NcOpenOptions {
        max_read_bytes: 128 * 1024 * 1024,
        max_chunk_bytes: 128 * 1024 * 1024,
        ..Default::default()
    }
}

#[derive(Clone, Debug, Default)]
pub struct Selection {
    pub variable: String,
    /// Map dimension names to inclusive index pairs.
    pub indices: BTreeMap<String, (u64, u64)>,
    /// Exact numeric coordinate in the original axis units, e.g. p=850 hPa.
    pub coordinates: BTreeMap<String, f64>,
    /// Exact UTC time intervals, including both endpoints, keyed by CF dimension.
    pub timestamps: BTreeMap<String, (DateTime<Utc>, DateTime<Utc>)>,
    /// Nearest cell on geographic axes or a structured curvilinear grid.
    pub point: Option<(f64, f64)>,
    /// Return flattened numbers in source dimension order as well as statistics.
    pub values: bool,
}
impl Selection {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            variable: name.into(),
            ..Default::default()
        }
    }
    pub fn at(mut self, lat: f64, lon: f64) -> Self {
        self.point = Some((lat, lon));
        self
    }
    pub fn select(mut self, dimension: impl Into<String>, first: u64, last: u64) -> Result<Self> {
        let name = dimension.into();
        ensure!(
            !name.is_empty() && first <= last,
            "invalid dimension or reversed index interval"
        );
        ensure!(
            !self.coordinates.contains_key(&name)
                && !self.timestamps.contains_key(&name)
                && self.indices.insert(name.clone(), (first, last)).is_none(),
            "duplicate selection for {name}"
        );
        Ok(self)
    }

    /// Select a unique coordinate value. Indices may change between archive dates.
    pub fn coordinate(mut self, dimension: impl Into<String>, value: f64) -> Result<Self> {
        let name = dimension.into();
        ensure!(
            !name.is_empty() && value.is_finite(),
            "expected a named finite coordinate"
        );
        ensure!(
            !self.indices.contains_key(&name)
                && !self.timestamps.contains_key(&name)
                && self.coordinates.insert(name.clone(), value).is_none(),
            "duplicate selection for {name}"
        );
        Ok(self)
    }

    /// Select a closed interval by the actual times in a Gregorian CF axis.
    /// Pass the same timestamp twice for a single sample. Both must exist.
    pub fn utc_range(
        mut self,
        dimension: impl Into<String>,
        start: DateTime<Utc>,
        end: DateTime<Utc>,
    ) -> Result<Self> {
        let name = dimension.into();
        ensure!(!name.is_empty() && start <= end, "invalid UTC selection");
        ensure!(
            !self.indices.contains_key(&name)
                && !self.coordinates.contains_key(&name)
                && self.timestamps.insert(name.clone(), (start, end)).is_none(),
            "duplicate selection for {name}"
        );
        Ok(self)
    }

    fn resolve_axes<'a>(
        &'a self,
        nc: &NcFile,
        v: &NcVariable,
    ) -> Result<std::borrow::Cow<'a, Self>> {
        if self.coordinates.is_empty() && self.timestamps.is_empty() {
            return Ok(std::borrow::Cow::Borrowed(self));
        }
        let mut q = self.clone();
        let coordinates = std::mem::take(&mut q.coordinates);
        let timestamps = std::mem::take(&mut q.timestamps);
        for name in coordinates.keys().chain(timestamps.keys()) {
            ensure!(
                !q.indices.contains_key(name) && !name.is_empty(),
                "invalid or duplicate selection for {name}"
            );
            let d = v
                .dimensions
                .iter()
                .find(|d| d.name == *name)
                .with_context(|| format!("{} does not use dimension {name}", q.variable))?;
            ensure!(
                (1..=MAX_OUTPUT).contains(&d.size),
                "coordinate lookup outside 1..={MAX_OUTPUT} elements on {name}"
            );
            let coord = nc
                .coordinate_variable(name)
                .with_context(|| format!("missing numeric coordinate {name}"))?;
            ensure!(
                coord.dimensions.len() == 1
                    && coord.dimensions[0].name == *name
                    && coord.dimensions[0].size == d.size,
                "expected a matching 1D coordinate {name}"
            );
            let axis = nc.read_variable_slice_unpacked_masked(
                name,
                &NcSliceInfo {
                    selections: vec![span(0, d.size - 1)],
                },
            )?;
            if let Some(&(start, end)) = timestamps.get(name) {
                let range = utc_indices(coord, axis.iter().copied(), start, end)?;
                q.indices.insert(name.clone(), range);
                continue;
            }
            let value = coordinates[name];
            ensure!(value.is_finite(), "invalid coordinate for {name}");
            // A float32 axis stores decimal input rounded to its own precision.
            let native = matches!(coord.dtype, netcdf_reader::NcType::Float)
                && coord.attribute("scale_factor").is_none()
                && coord.attribute("add_offset").is_none();
            let expected = if native {
                f64::from(value as f32)
            } else {
                value
            };
            let mut matches = axis
                .iter()
                .enumerate()
                .filter(|(_, x)| x.is_finite() && **x == expected);
            let (index, _) = matches
                .next()
                .with_context(|| format!("no exact {name} coordinate {value}"))?;
            ensure!(
                matches.next().is_none(),
                "ambiguous {name} coordinate {value}"
            );
            q.indices.insert(name.clone(), (index as u64, index as u64));
        }
        Ok(std::borrow::Cow::Owned(q))
    }

    pub fn parse_range(self, text: &str) -> Result<Self> {
        let (name, range) = text
            .split_once('=')
            .context("expected DIM=INDEX, DIM=FIRST..LAST or DIM=@VALUE")?;
        if let Some(s) = range.strip_prefix('@') {
            if s.contains(':') {
                let (first, last) = s.split_once("..@").unwrap_or((s, s));
                let parse = |s: &str| {
                    DateTime::parse_from_rfc3339(s)
                        .map(|t| t.with_timezone(&Utc))
                        .context("expected an RFC 3339 timestamp with an offset or Z")
                };
                return self.utc_range(name, parse(first)?, parse(last)?);
            }
            return self.coordinate(name, s.parse()?);
        }
        let (a, b) = range.split_once("..").unwrap_or((range, range));
        self.select(name, a.parse()?, b.parse()?)
    }
}

#[derive(Debug, Serialize)]
pub struct Variable {
    pub name: String,
    pub dimensions: Vec<String>,
    pub shape: Vec<u64>,
    pub data_type: String,
    pub units: Option<String>,
    pub description: Option<String>,
    pub scale_factor: Option<f64>,
    pub add_offset: Option<f64>,
}
#[derive(Debug, Serialize)]
pub struct Report {
    pub format: String,
    pub variables: Vec<Variable>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selection: Option<Subset>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transfer: Option<Transfer>,
}

/// One shared transfer and a result per requested site in input order.
#[derive(Debug, Serialize)]
pub struct PointReport {
    pub format: String,
    pub variable: Variable,
    pub points: Vec<SiteSubset>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transfer: Option<Transfer>,
}

#[derive(Debug, Serialize)]
pub struct SiteSubset {
    pub site: Location,
    pub selection: Subset,
}

#[derive(Debug, Serialize)]
pub struct Subset {
    pub dimensions: Vec<Axis>,
    /// The selected cell centre in degrees. Projected axes retain native units.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub point: Option<GridPoint>,
    pub count: usize,
    pub missing: usize,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub mean: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub values: Option<Vec<Option<f64>>>,
}

#[derive(Debug, Serialize, Copy, Clone, PartialEq)]
pub struct GridPoint {
    pub latitude: f64,
    pub longitude: f64,
}

#[derive(Default)]
struct Locations {
    axes: BTreeMap<String, (u64, Option<f64>)>,
    point: Option<GridPoint>,
}

#[derive(Debug, Serialize)]
pub struct Axis {
    pub name: String,
    pub first: u64,
    pub last: u64,
    pub units: Option<String>,
    /// Coordinate values for short axes when present.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub coordinates: Option<Vec<Option<f64>>>,
    /// UTC timestamps if this axis uses convertible CF time units.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timestamps: Option<Vec<String>>,
}

fn attr(v: &NcVariable, name: &str) -> Option<String> {
    v.attribute(name)?
        .value
        .as_string()
        .map(|s| s.trim_matches(['\0', ' ']).to_string())
}

// Some CF writers include a UTC suffix that the time parser does not
// recognise. Keep nonzero offsets and the declared calendar intact.
fn time_reference(v: &NcVariable) -> Result<Option<cf::CfTimeRef>> {
    if let Some(units) = attr(v, "units")
        && let Some(stamp) = units
            .trim()
            .strip_suffix('Z')
            .or_else(|| units.trim().strip_suffix(" UTC"))
            .or_else(|| units.trim().strip_suffix(" GMT"))
            .or_else(|| units.trim().strip_suffix("+00:00").map(str::trim_end))
        && let Some((unit, epoch)) = stamp.split_once(" since ")
    {
        let mut epoch = epoch.replace('T', " ");
        if epoch.len() == 13 && epoch.as_bytes().get(10) == Some(&b' ') {
            epoch.push_str(":00:00");
        }
        if chrono::NaiveDateTime::parse_from_str(&epoch, "%Y-%m-%d %H:%M:%S%.f").is_err() {
            return Ok(cf::time_ref_from_variable(v)?);
        }
        let calendar = attr(v, "calendar")
            .as_deref()
            .map(cf::CfCalendar::parse)
            .unwrap_or(cf::CfCalendar::Standard);
        let normalized = format!("{unit} since {epoch}");
        return Ok(Some(cf::parse_time_units(&normalized, calendar)?));
    }
    Ok(cf::time_ref_from_variable(v)?)
}
// Some fractional days round a few nanoseconds away from a whole UTC
// second. Snap only when that second re-encodes to the identical f64.
fn axis_time(value: f64, reference: &cf::CfTimeRef) -> Result<DateTime<Utc>> {
    let t = cf::decode_time(value, reference)?;
    let scale = match reference.unit {
        cf::CfTimeUnit::Days => 86400.,
        cf::CfTimeUnit::Hours => 3600.,
        cf::CfTimeUnit::Minutes => 60.,
        _ => return Ok(t),
    };
    let seconds = (value * scale).round();
    if seconds / scale == value
        && t.timestamp_subsec_nanos() != 0
        && matches!(
            reference.calendar,
            cf::CfCalendar::Standard | cf::CfCalendar::ProlepticGregorian
        )
    {
        // The epoch can itself contain a fractional second.
        let base = cf::decode_time(0., reference)?;
        if let Some(exact) =
            chrono::Duration::try_seconds(seconds as i64).and_then(|d| base.checked_add_signed(d))
            && (exact - t)
                .num_nanoseconds()
                .is_some_and(|n| n.unsigned_abs() < 1_000_000)
        {
            return Ok(exact);
        }
    }
    Ok(t)
}

fn utc_indices(
    coord: &NcVariable,
    axis: impl Iterator<Item = f64>,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Result<(u64, u64)> {
    let name = &coord.name;
    ensure!(start <= end, "reversed UTC range on {name}");
    let calendar = attr(coord, "calendar")
        .unwrap_or_default()
        .to_ascii_lowercase();
    ensure!(
        matches!(
            calendar.as_str(),
            "" | "standard" | "gregorian" | "proleptic_gregorian"
        ),
        "UTC selection requires a Gregorian calendar on {name}"
    );
    let reference =
        time_reference(coord)?.with_context(|| format!("missing CF time units on {name}"))?;
    let (mut first, mut last, mut prev, mut ascending) = (None, None, None, None);
    for (i, x) in axis.enumerate() {
        ensure!(x.is_finite(), "missing time on {name}");
        let t = axis_time(x, &reference)?;
        if let Some(prior) = prev {
            ensure!(
                prior != t && *ascending.get_or_insert(prior < t) == (prior < t),
                "UTC selection requires a strictly monotonic {name} axis"
            );
        }
        if t == start {
            first = Some(i as u64)
        }
        if t == end {
            last = Some(i as u64)
        }
        prev = Some(t);
    }
    let a = first.with_context(|| format!("no exact time {start} on {name}"))?;
    let b = last.with_context(|| format!("no exact time {end} on {name}"))?;
    Ok((a.min(b), a.max(b)))
}

fn describe(v: &NcVariable) -> Variable {
    Variable {
        name: v.name.clone(),
        dimensions: v.dimensions.iter().map(|d| d.name.clone()).collect(),
        shape: v.shape(),
        data_type: format!("{:?}", v.dtype),
        units: attr(v, "units"),
        description: attr(v, "long_name").or_else(|| attr(v, "standard_name")),
        scale_factor: v.attribute("scale_factor").and_then(|a| a.value.as_f64()),
        add_offset: v.attribute("add_offset").and_then(|a| a.value.as_f64()),
    }
}

/// Identify the standard HDF5 or classic NetCDF file prefix.
pub fn is_netcdf(path: impl AsRef<Path>) -> Result<bool> {
    use std::io::Read;
    let mut head = [0; 8];
    std::fs::File::open(path)?.read_exact(&mut head)?;
    Ok(crate::artifact::matches_format(
        &head,
        crate::Format::Netcdf,
    ))
}

/// Read an object already on disk. Without a selection, return root variable
/// metadata only. Numeric selections mask missing values before unpacking.
pub fn read(path: impl AsRef<Path>, selection: Option<&Selection>) -> Result<Report> {
    inspect(
        &NcFile::open_with_options(path, open_options())?,
        selection,
        None,
    )
}

/// Read one field at multiple locations. Specify non-spatial dimensions on
/// the selection. Up to 65,536 output cells across all sites are supported.
pub fn read_points(
    path: impl AsRef<Path>,
    q: &Selection,
    sites: &[Location],
) -> Result<PointReport> {
    validate_sites(q, sites)?;
    inspect_points(
        &NcFile::open_with_options(path, open_options())?,
        q,
        sites,
        None,
    )
}

fn validate_sites(q: &Selection, sites: &[Location]) -> Result<()> {
    ensure!(
        q.point.is_none(),
        "supply a single point or a list of sites"
    );
    ensure!(sites.len() <= 4096, "at most 4096 sites per NetCDF query");
    validate_locations(sites)
}

fn inspect_points(
    nc: &NcFile,
    q: &Selection,
    sites: &[Location],
    storage: Option<&remote::Access<'_>>,
) -> Result<PointReport> {
    let v = nc
        .variable(&q.variable)
        .with_context(|| format!("unknown variable {:?}", q.variable))?;
    let q = &*q.resolve_axes(nc, v)?;
    let coords: Vec<_> = sites.iter().map(|s| (s.latitude, s.longitude)).collect();
    let positions = locations(nc, v, q, &coords)?;
    let mut points = Vec::with_capacity(sites.len());
    for (site, position) in sites.iter().zip(positions) {
        let selection = extract_at(nc, v, q, position, storage)
            .with_context(|| format!("location {:?}", site.id))?;
        if points.is_empty() {
            let n = selection.count + selection.missing;
            ensure!(
                n.saturating_mul(sites.len()) <= MAX_OUTPUT as usize,
                "over {MAX_OUTPUT} total values, select fewer indices or sites"
            );
        }
        points.push(SiteSubset {
            site: site.clone(),
            selection,
        });
    }
    Ok(PointReport {
        format: format!("{:?}", nc.format()),
        variable: describe(v),
        points,
        transfer: None,
    })
}

fn inspect(
    nc: &NcFile,
    selection: Option<&Selection>,
    storage: Option<&remote::Access<'_>>,
) -> Result<Report> {
    let (variables, subset) = if let Some(query) = selection {
        let v = nc.variable(&query.variable).with_context(|| {
            format!(
                "unknown variable {:?}, inspect the file to list fields",
                query.variable
            )
        })?;
        let resolved = query.resolve_axes(nc, v)?;
        (vec![describe(v)], Some(extract(nc, v, &resolved, storage)?))
    } else {
        (nc.variables()?.iter().map(describe).collect(), None)
    };
    Ok(Report {
        format: format!("{:?}", nc.format()),
        variables,
        selection: subset,
        transfer: None,
    })
}

// Only recognise geographic coordinates. Treating a projected or rotated X/Y
// axis as degrees would silently select a cell in the wrong place.
fn geographic_role(v: &NcVariable) -> Option<bool> {
    let name = v.name.to_ascii_lowercase();
    let standard = attr(v, "standard_name")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let units = attr(v, "units").unwrap_or_default().to_ascii_lowercase();
    match units.as_str() {
        "degrees_east" | "degree_east" | "degrees_e" | "degree_e" | "degreese" | "degreee" => {
            Some(true)
        }
        "degrees_north" | "degree_north" | "degrees_n" | "degree_n" | "degreesn" | "degreen" => {
            Some(false)
        }
        "" | "degree" | "degrees" => match standard.as_str() {
            "latitude" => Some(false),
            "longitude" => Some(true),
            "" if matches!(name.as_str(), "latitude" | "lat") => Some(false),
            "" if matches!(name.as_str(), "longitude" | "lon") => Some(true),
            _ => None,
        },
        _ => None,
    }
}

fn span(first: u64, last: u64) -> NcSliceInfoElem {
    NcSliceInfoElem::Slice {
        start: first,
        end: last + 1,
        step: 1,
    }
}

fn locations(
    nc: &NcFile,
    v: &NcVariable,
    q: &Selection,
    sites: &[(f64, f64)],
) -> Result<Vec<Locations>> {
    let mut found = [false, false];
    let mut positions: Vec<_> = sites.iter().map(|_| Locations::default()).collect();
    for dim in &v.dimensions {
        let Ok(coord) = nc.coordinate_variable(&dim.name) else {
            continue;
        };
        let Some(circular) = geographic_role(coord) else {
            continue;
        };
        ensure!(!found[circular as usize], "ambiguous geographic axes");
        ensure!(dim.size <= MAX_CELLS, "coordinate axis too large");
        let axis = nc.read_variable_unpacked_masked(&dim.name)?;
        let values = axis.as_slice().context("non-contiguous coordinate axis")?;
        let lookup = Lookup::new(values, circular);
        for (pos, &(lat, lon)) in positions.iter_mut().zip(sites) {
            let idx = lookup
                .find(if circular { lon } else { lat })
                .with_context(|| format!("location {lat}, {lon}"))?;
            let value = if circular {
                wrap(values[idx])
            } else {
                values[idx]
            };
            pos.axes.insert(dim.name.clone(), (idx as u64, Some(value)));
            let point = pos.point.get_or_insert(GridPoint {
                latitude: 0.,
                longitude: 0.,
            });
            if circular {
                point.longitude = value
            } else {
                point.latitude = value
            }
        }
        found[circular as usize] = true;
    }
    if found != [true, true] {
        if !found[0]
            && !found[1]
            && let Some(points) = mapping::locate(nc, v, sites)?
        {
            return Ok(points);
        }
        return coordinates::locate(nc, v, q, sites);
    }
    Ok(positions)
}

fn extract(
    nc: &NcFile,
    v: &NcVariable,
    q: &Selection,
    storage: Option<&remote::Access<'_>>,
) -> Result<Subset> {
    let points = match q.point {
        Some((lat, lon)) => {
            crate::location::coordinates(lat, lon)?;
            locations(nc, v, q, &[(lat, lon)])?
                .pop()
                .context("missing grid cell")?
        }
        None => Locations::default(),
    };
    extract_at(nc, v, q, points, storage)
}

fn extract_at(
    nc: &NcFile,
    v: &NcVariable,
    q: &Selection,
    points: Locations,
    storage: Option<&remote::Access<'_>>,
) -> Result<Subset> {
    for name in q.indices.keys() {
        ensure!(
            v.dimensions.iter().any(|d| &d.name == name),
            "{} does not use dimension {name}",
            q.variable
        );
    }
    let mut dimensions = vec![];
    let mut selections = Vec::new();
    let mut size = 1u64;
    for d in &v.dimensions {
        ensure!(d.size > 0, "empty dimension {}", d.name);
        let location = points.axes.get(&d.name);
        let (first, last) = if let Some(&(i, _)) = location {
            ensure!(
                !q.indices.contains_key(&d.name),
                "{} is already selected by latitude/longitude",
                d.name
            );
            (i, i)
        } else {
            q.indices.get(&d.name).copied().unwrap_or((0, d.size - 1))
        };
        ensure!(
            first <= last && last < d.size,
            "{} indices must be in 0..{}",
            d.name,
            d.size - 1
        );
        size = size
            .checked_mul(last - first + 1)
            .context("selection too large")?;
        ensure!(
            size <= MAX_CELLS,
            "selection exceeds {MAX_CELLS} cells, select fewer indices"
        );
        selections.push(span(first, last));
        dimensions.push(Axis {
            name: d.name.clone(),
            first,
            last,
            units: None,
            coordinates: location.and_then(|&(_, x)| x).map(|x| vec![Some(x)]),
            timestamps: None,
        });
    }
    let emit = q.values || points.point.is_some();
    ensure!(
        !emit || size <= MAX_OUTPUT,
        "over {MAX_OUTPUT} output values, select fewer indices"
    );
    for axis in &mut dimensions {
        let Ok(coord) = nc.coordinate_variable(&axis.name) else {
            continue;
        };
        axis.units = attr(coord, "units");
        if axis.coordinates.is_some()
            || axis.last - axis.first >= 512
            || matches!(
                coord.dtype,
                netcdf_reader::NcType::Char | netcdf_reader::NcType::String
            )
        {
            continue;
        }
        let raw = nc.read_variable_slice_unpacked_masked(
            &axis.name,
            &NcSliceInfo {
                selections: vec![span(axis.first, axis.last)],
            },
        )?;
        if let Ok(Some(reference)) = time_reference(coord) {
            axis.timestamps = raw
                .iter()
                .map(|&t| {
                    axis_time(t, &reference)
                        .ok()
                        .map(|dt| dt.to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true))
                })
                .collect();
        }
        axis.coordinates = Some(raw.iter().map(|&x| x.is_finite().then_some(x)).collect());
    }
    let direct = match storage.filter(|_| size <= MAX_OUTPUT) {
        Some(remote::Access::Hdf(_, Some(project)))
            if dimensions.len() >= 3 && matches!(v.dtype, netcdf_reader::NcType::Float) =>
        {
            Some(project(v, &dimensions)?)
        }
        Some(remote::Access::Hdf(source, _)) => {
            indexed::read(source, v, &dimensions, size as usize)?
        }
        Some(remote::Access::Classic(warm)) => {
            warm(nc, v, &dimensions)?;
            None
        }
        None => None,
    };
    let data = match direct {
        Some(values) => values,
        None => nc.read_variable_slice_unpacked_masked(&q.variable, &NcSliceInfo { selections })?,
    };
    ensure!(
        data.len() as u64 == size,
        "decoder returned wrong number of cells"
    );
    let mut sum = 0.;
    let mut count = 0;
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    let mut values = emit.then(|| Vec::with_capacity(data.len()));
    for &x in &data {
        if x.is_finite() {
            sum += x;
            count += 1;
            min = min.min(x);
            max = max.max(x);
        }
        if let Some(list) = &mut values {
            list.push(x.is_finite().then_some(x));
        }
    }
    Ok(Subset {
        dimensions,
        point: points.point,
        count,
        missing: data.len() - count,
        min: (count > 0).then_some(min),
        max: (count > 0).then_some(max),
        mean: if count == 0 {
            None
        } else {
            Some(sum / count as f64)
        },
        values,
    })
}
