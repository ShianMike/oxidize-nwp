//! Local and remote GRIB metadata, field statistics and nearest grid point extraction.
//! Parameter values and level values are kept in their source units.
use crate::geo::{nearest, wrap};
use crate::location::coordinates;
pub use crate::location::{Location, validate_locations};
use anyhow::{Context, Result, bail, ensure};
use grib_reader::{GribFile, GridDefinition, Message, ReferenceTime};
use serde::Serialize;
use std::path::Path;

mod arrays;
mod complex;
mod crop;
mod jpeg;
pub use crop::{Crop, CroppedField, crop};
mod local;
pub use arrays::{Dataset, Plane, arrays};
pub use local::{local_inventory, subset_local};
mod compressed;
mod diagnostics;
mod packed;
mod profile;
mod projected1;
pub use diagnostics::{BulkShear, Column, Diagnostics};
mod remote;
mod seasonal;
mod sparse;
pub use remote::{Remote, Selection, Transfer};
pub use sparse::{NdfdQuery, NdfdReport, SparseReport};
mod window;
pub use profile::{PressureLevel, Profile, profile, profile_pair};
pub use window::{Bounds, Cell, visit_cells};

#[derive(Debug, Serialize)]
pub struct Metadata {
    /// One-based field number, including GRIB submessages.
    pub field: usize,
    pub edition: u8,
    pub center: u16,
    pub discipline: Option<u8>,
    pub category: Option<u8>,
    pub parameter_number: u8,
    pub table_version: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub probability: Option<Probability>,
    pub variable: String,
    pub description: String,
    pub level_type: Option<u8>,
    pub level: Option<f64>,
    pub reference_time: String,
    pub valid_time: Option<String>,
    pub width: usize,
    pub height: usize,
    pub grid: String,
}

/// GRIB2 templates 4.5 and 4.9. Values are probabilities in percent,
/// and thresholds use the underlying parameter's units.
#[derive(Debug, Serialize)]
pub struct Probability {
    pub event_code: u8,
    pub lower: Option<f64>,
    pub upper: Option<f64>,
}
fn probability(product: &grib_reader::product::ProductDefinition) -> Option<Probability> {
    use grib_reader::product::ProductDefinitionTemplate as Template;
    let event = match &product.template {
        Template::ProbabilityForecast(t) => t.probability,
        Template::ProbabilityStatisticalProcess(t) => t.probability.probability,
        _ => return None,
    };
    Some(Probability {
        event_code: event.code(),
        lower: event.lower_limit().map(|x| x.value_f64()),
        upper: event.upper_limit().map(|x| x.value_f64()),
    })
}

fn timestamp(t: &ReferenceTime) -> String {
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        t.year, t.month, t.day, t.hour, t.minute, t.second
    )
}
fn grid_name(definition: &GridDefinition, grib1: bool) -> &'static str {
    match definition {
        GridDefinition::LatLon(_) => "lat_lon",
        GridDefinition::RegularGaussian(_) => "regular_gaussian",
        GridDefinition::LambertConformal(_) => "lambert_conformal",
        GridDefinition::Unsupported(1) if grib1 => "mercator",
        GridDefinition::Unsupported(3) if grib1 => "lambert_conformal",
        GridDefinition::RotatedLatLon(_) => "rotated_lat_lon",
        GridDefinition::PolarStereographic(_) => "polar_stereographic",
        GridDefinition::Mercator(_) => "mercator",
        GridDefinition::AlbersEqualArea(_) => "albers_equal_area",
        _ => "other",
    }
}

fn parameter_labels(center: u16, p: &grib_reader::Parameter) -> (String, String) {
    let (name, description) = match (center, p.discipline, p.category, p.number) {
        // WMO GRIB2 table 4.2, discipline 10, category 0. In particular
        // number 5 is a height in metres and number 6 a period in seconds.
        (_, Some(10), Some(0), 5) => ("WVHGT", "Wind wave significant height (m)"),
        (_, Some(10), Some(0), 6) => ("WVPER", "Wind wave mean period (s)"),
        (_, Some(10), Some(0), 7) => ("SWDIR", "Swell direction (degrees true)"),
        (_, Some(10), Some(0), 8) => ("SWELL", "Swell significant height (m)"),
        (_, Some(10), Some(0), 9) => ("SWPER", "Swell mean period (s)"),
        (_, Some(10), Some(0), 10) => ("DIRPW", "Primary wave direction (degrees true)"),
        (_, Some(10), Some(0), 11) => ("PERPW", "Primary wave mean period (s)"),
        (_, Some(10), Some(0), 12) => ("DIRSW", "Secondary wave direction (degrees true)"),
        (_, Some(10), Some(0), 13) => ("PERSW", "Secondary wave mean period (s)"),
        (_, Some(10), Some(0), 14) => ("WWSDIR", "Combined wave direction (degrees true)"),
        (_, Some(10), Some(0), 15) => ("MWSPER", "Combined wave mean period (s)"),
        (_, Some(10), Some(0), 35) => ("PPERWW", "Wind wave peak period (s)"),
        (_, Some(10), Some(0), 36) => ("PPERTS", "Total swell peak period (s)"),
        (_, Some(0), Some(3), 4) => ("GP", "Geopotential (m²/s²)"),
        // The following local codes are specific to NCEP, centre 7.
        // https://www.nco.ncep.noaa.gov/pmb/docs/grib2/grib2_doc/grib2_table4-2-10-3.shtml
        (7, Some(10), Some(3), 193) => ("ETSRG", "Extratropical surge (m)"),
        (7, Some(10), Some(3), 194) => ("ELEV", "Ocean elevation above the geoid (m)"),
        (7, Some(10), Some(3), 250) => ("ETCWL", "Combined surge and tide (m)"),
        (7, Some(10), Some(3), 251) => ("TIDE", "Tide (m)"),
        _ => (&*p.short_name, &*p.description),
    };
    let variable = if name == "unknown" {
        match (p.discipline, p.category) {
            (Some(d), Some(c)) => format!("{d}.{c}.{}", p.number),
            _ => format!("GRIB1-{}", p.number),
        }
    } else {
        name.into()
    };
    (variable, description.into())
}

fn metadata(msg: &Message<'_>) -> Metadata {
    let surface = msg.product_definition().and_then(|p| p.first_surface());
    let (width, height) = projected1::shape(msg);
    let grid = grid_name(msg.grid_definition(), msg.edition() == 1);
    let p = msg.parameter();
    let (variable, description) = parameter_labels(msg.center_id(), p);
    Metadata {
        field: msg.index() + 1,
        edition: msg.edition(),
        center: msg.center_id(),
        discipline: p.discipline,
        category: p.category,
        parameter_number: p.number,
        table_version: p.table_version,
        probability: msg.product_definition().and_then(probability),
        variable,
        description,
        level_type: surface
            .map(|s| s.surface_type)
            .or_else(|| msg.grib1_product_definition().map(|p| p.level_type)),
        level: surface
            .and_then(|s| s.scaled_value_f64())
            .or_else(|| msg.grib1_product_definition().map(|p| p.level_value.into())),
        reference_time: timestamp(msg.reference_time()),
        valid_time: msg.valid_time().as_ref().map(timestamp),
        width,
        height,
        grid: grid.into(),
    }
}

fn open(path: &Path) -> Result<GribFile> {
    let file = match GribFile::open(path) {
        Ok(file) => file,
        Err(error) => {
            use std::io::Read;
            // A single Canadian probability message is small. Never reread a large archive.
            let f = std::fs::File::open(path)?;
            if f.metadata()?.len() > 1024 * 1024 {
                return Err(error.into());
            }
            let mut data = Vec::new();
            f.take(1024 * 1024 + 1).read_to_end(&mut data)?;
            if !seasonal::prepare(&mut data) {
                return Err(error.into());
            }
            GribFile::from_bytes(data)?
        }
    };
    ensure!(file.message_count() > 0, "no GRIB messages in file");
    Ok(file)
}
pub fn inspect(path: impl AsRef<Path>) -> Result<Vec<Metadata>> {
    Ok(open(path.as_ref())?
        .messages()
        .map(|msg| metadata(&msg))
        .collect())
}

#[derive(Debug, Serialize)]
pub struct Statistics {
    pub metadata: Metadata,
    pub missing: usize,
    pub min: Option<f32>,
    pub max: Option<f32>,
    pub mean: Option<f64>,
}

pub fn stats(path: impl AsRef<Path>) -> Result<Vec<Statistics>> {
    open(path.as_ref())?
        .messages()
        .map(|msg| {
            let data = projected1::values(&msg)?;
            let mut min = f32::INFINITY;
            let mut max = f32::NEG_INFINITY;
            let mut sum = 0.;
            let mut count = 0usize;
            for &v in &data {
                if v.is_finite() {
                    min = min.min(v);
                    max = max.max(v);
                    sum += f64::from(v);
                    count += 1;
                }
            }
            Ok(Statistics {
                metadata: metadata(&msg),
                missing: data.len() - count,
                min: (count > 0).then_some(min),
                max: (count > 0).then_some(max),
                mean: if count == 0 {
                    None
                } else {
                    Some(sum / count as f64)
                },
            })
        })
        .collect()
}

#[derive(Debug, Serialize)]
pub struct Sample {
    pub metadata: Metadata,
    pub latitude: f64,
    pub longitude: f64,
    pub row: usize,
    pub column: usize,
    pub value: Option<f32>,
}

pub(crate) use crate::lambert::Lambert;
fn radians(micro: i32) -> f64 {
    (micro as f64 * 1e-6).to_radians()
}
impl Lambert {
    fn radius(core: &grib_reader::ProjectedGridCore) -> Result<f64> {
        Ok(match core.shape_of_earth {
            0 => 6_367_470.,
            1 => {
                (core.scaled_value_radius as f64)
                    * 10_f64.powi(-i32::from(core.scale_factor_radius))
            }
            6 => 6_371_229.,
            8 => 6_371_200.,
            _ => bail!("only spherical projected grids are supported"),
        })
    }
    fn from_grid(grid: &GridDefinition, core: &grib_reader::ProjectedGridCore) -> Result<Self> {
        let radius = Self::radius(core)?;
        match grid {
            GridDefinition::LambertConformal(g) => Self::spherical(
                radius,
                radians(g.latin1),
                radians(g.latin2),
                radians(g.lon_v).to_degrees(),
            ),
            GridDefinition::PolarStereographic(g) => Self::polar(
                radius,
                radians(g.lat_d).to_degrees(),
                radians(g.lon_v).to_degrees(),
                g.projection_center_flag,
            ),
            _ => bail!("unsupported projected grid"),
        }
    }
}

struct Axes {
    xs: Vec<f64>,
    ys: Vec<f64>,
    projection: Option<(Lambert, f64, f64)>,
}
impl Axes {
    fn new(msg: &Message<'_>) -> Result<Self> {
        if projected1::matches(msg) {
            return projected1::axes(msg);
        }
        Self::from_grid(msg.grid_definition())
    }
    fn from_grid(grid: &GridDefinition) -> Result<Self> {
        let limit = Some(2_000_000);
        // Global Gaussian grids can encode Di only to whole microdegrees.
        // For 3072 columns, accumulating a 0.5 microdegree rounding error
        // shifts the final longitude by more than the endpoint tolerance.
        // Infer 360/Ni only when both the stored step and endpoint agree.
        let corrected;
        let grid = if let GridDefinition::RegularGaussian(g) = grid
            && g.ni > 1
            && g.di != u32::MAX
            && (f64::from(g.di) - 360_000_000. / f64::from(g.ni)).abs() <= 0.500_001
        {
            let sign = if g.scanning_mode & 0x80 == 0 {
                1.0
            } else {
                -1.0
            };
            let expected = f64::from(g.lon_first) - sign * 360_000_000. / f64::from(g.ni);
            let delta = (f64::from(g.lon_last) - expected + 180_000_000.).rem_euclid(360_000_000.)
                - 180_000_000.;
            if delta.abs() <= 1.000_001 {
                let mut global = g.clone();
                global.di = u32::MAX;
                corrected = GridDefinition::RegularGaussian(global);
                &corrected
            } else {
                grid
            }
        } else {
            grid
        };
        match grid {
            GridDefinition::LatLon(_) | GridDefinition::RegularGaussian(_) => Ok(Self {
                ys: grid
                    .latitudes_with_limit(limit)?
                    .context("missing latitude axis")?,
                xs: grid
                    .longitudes_with_limit(limit)?
                    .context("missing longitude axis")?,
                projection: None,
            }),
            GridDefinition::Mercator(g) => {
                // GRIB2 template 3.10 stores distances at LaD. Use the encoded
                // increments rather than accumulating error from rounded corners.
                let core = &g.core;
                ensure!(
                    g.orientation_of_grid == 0 && core.scanning_mode & 0x2f == 0,
                    "unsupported Mercator orientation or scan order"
                );
                ensure!(
                    g.lat_d.unsigned_abs() < 90_000_000
                        && core.lat_first.unsigned_abs() < 90_000_000
                        && core.lon_first.unsigned_abs() <= 360_000_000,
                    "invalid Mercator first point or standard parallel"
                );
                let scale = Lambert::radius(core)? * radians(g.lat_d).cos();
                ensure!(scale.is_finite() && scale > 0., "invalid Mercator radius");
                let lon = core.lon_first as f64 * 1e-6;
                let y0 = radians(core.lat_first).tan().asinh();
                let mut xs = core.x_coordinates_with_limit(limit)?;
                let mut ys = core.y_coordinates_with_limit(limit)?;
                for x in &mut xs {
                    *x = lon + (*x / scale).to_degrees();
                }
                for y in &mut ys {
                    *y = (y0 + *y / scale).sinh().atan().to_degrees();
                }
                Ok(Self {
                    xs,
                    ys,
                    projection: None,
                })
            }
            GridDefinition::LambertConformal(_) | GridDefinition::PolarStereographic(_) => {
                let core = grid.projected_core().context("missing grid geometry")?;
                let l = Lambert::from_grid(grid, core)?;
                let (x0, y0) = l.xy(core.lat_first as f64 * 1e-6, core.lon_first as f64 * 1e-6);
                Ok(Self {
                    xs: grid
                        .projected_x_coordinates_with_limit(limit)?
                        .context("missing x axis")?,
                    ys: grid
                        .projected_y_coordinates_with_limit(limit)?
                        .context("missing y axis")?,
                    projection: Some((l, x0, y0)),
                })
            }
            _ => bail!("unsupported sampling grid {}", grid_name(grid, false)),
        }
    }

    fn points(&self, locations: &[Location]) -> Result<Vec<PointValue>> {
        locations
            .iter()
            .map(|loc| {
                let (column, row, latitude, longitude) =
                    self.locate(loc.latitude, loc.longitude)
                        .with_context(|| format!("location {:?}", loc.id))?;
                Ok(PointValue {
                    id: loc.id.clone(),
                    latitude,
                    longitude,
                    row,
                    column,
                    value: None,
                })
            })
            .collect()
    }
    fn locate(&self, lat: f64, lon: f64) -> Result<(usize, usize, f64, f64)> {
        if let Some((l, x0, y0)) = &self.projection {
            let (x, y) = l.xy(lat, lon);
            let (i, j) = (
                nearest(&self.xs, x - x0, false)?,
                nearest(&self.ys, y - y0, false)?,
            );
            let (lat, lon) = l.ll(x0 + self.xs[i], y0 + self.ys[j]);
            Ok((i, j, lat, lon))
        } else {
            let (i, j) = (
                nearest(&self.xs, lon, true)?,
                nearest(&self.ys, lat, false)?,
            );
            Ok((i, j, self.ys[j], wrap(self.xs[i])))
        }
    }
}

fn locate(msg: &Message<'_>, lat: f64, lon: f64) -> Result<(usize, usize, f64, f64)> {
    Axes::new(msg)?.locate(lat, lon)
}

fn read_value(msg: &Message<'_>, column: usize, row: usize) -> Result<Option<f32>> {
    let mut value = None;
    if jpeg::local(msg, [(column, row)], |_, v| value = v)?
        || complex::local(msg, [(column, row)], |_, v| value = v)?
    {
        return Ok(value);
    }
    let (nx, _) = projected1::shape(msg);
    packed::Values::new(msg)?.cell(nx, column, row)
}

fn cell_value(data: &[f32], nx: usize, column: usize, row: usize) -> Result<Option<f32>> {
    let offset = row
        .checked_mul(nx)
        .and_then(|v| v.checked_add(column))
        .context("grid offset overflow")?;
    let value = *data.get(offset).context("grid shape mismatch")?;
    Ok(value.is_finite().then_some(value))
}

#[derive(Debug, Clone, Serialize)]
pub struct PointValue {
    pub id: String,
    pub latitude: f64,
    pub longitude: f64,
    pub row: usize,
    pub column: usize,
    pub value: Option<f32>,
}

#[derive(Debug, Serialize)]
pub struct FieldSamples {
    pub metadata: Metadata,
    pub points: Vec<PointValue>,
}

/// Read selected cells or the necessary prefix for supported packed grids.
/// Decode other fields once for all sites. Reuse the cell lookup across fields
/// on the same grid. An out-of-domain site is reported by ID.
pub fn sample_many(path: impl AsRef<Path>, locations: &[Location]) -> Result<Vec<FieldSamples>> {
    sample_fields(&open(path.as_ref())?, locations)
}
fn sample_fields(file: &GribFile, locations: &[Location]) -> Result<Vec<FieldSamples>> {
    validate_locations(locations)?;
    let mut results = Vec::new();
    let mut last_grid = None;
    let mut cells = Vec::with_capacity(locations.len());
    for msg in file.messages() {
        if projected1::matches(&msg) || last_grid.as_ref() != Some(msg.grid_definition()) {
            let axes = Axes::new(&msg)?;
            cells = axes.points(locations)?;
            last_grid = Some(msg.grid_definition().clone());
        }
        let mut points = cells.clone();
        let positions = cells.iter().map(|c| (c.column, c.row));
        if !jpeg::local(&msg, positions.clone(), |site, v| points[site].value = v)?
            && !complex::local(&msg, positions, |site, v| points[site].value = v)?
        {
            let data = packed::Values::new(&msg)?;
            let (nx, _) = projected1::shape(&msg);
            for cell in &mut points {
                cell.value = data.cell(nx, cell.column, cell.row)?;
            }
        }
        results.push(FieldSamples {
            metadata: metadata(&msg),
            points,
        });
    }
    Ok(results)
}

/// Sample every field on the nearest grid cell. Missing data is returned as None.
pub fn sample(path: impl AsRef<Path>, lat: f64, lon: f64) -> Result<Vec<Sample>> {
    coordinates(lat, lon)?;
    open(path.as_ref())?
        .messages()
        .map(|msg| {
            let (column, row, latitude, longitude) = locate(&msg, lat, lon)?;
            Ok(Sample {
                metadata: metadata(&msg),
                latitude,
                longitude,
                row,
                column,
                value: read_value(&msg, column, row)?,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn global_gaussian_uses_the_encoded_endpoint_and_rounded_step() {
        let mut g = grib_reader::RegularGaussianGrid {
            ni: 3072,
            nj: 1536,
            lat_first: 89910324,
            lon_first: 0,
            lat_last: -89910324,
            lon_last: 359882813,
            di: 117188,
            number_of_parallels: 768,
            scanning_mode: 0,
        };
        let a = Axes::from_grid(&GridDefinition::RegularGaussian(g.clone())).unwrap();
        assert_eq!(a.xs.len(), 3072);
        assert_eq!(a.xs[3071], 359.8828125);
        assert_eq!(a.locate(0., -0.118).unwrap().0, 3071);
        g.lon_last = 359882700;
        assert!(Axes::from_grid(&GridDefinition::RegularGaussian(g.clone())).is_err());
        g.lon_last = 117187;
        g.scanning_mode = 128;
        let a = Axes::from_grid(&GridDefinition::RegularGaussian(g)).unwrap();
        assert_eq!(a.xs[3071], -359.8828125);
    }

    #[test]
    fn wraps_longitude_and_excludes_distant_points() {
        assert_eq!(nearest(&[0., 90., 180., 270.], -88., true).unwrap(), 3);
        assert_eq!(nearest(&[0., 90., 180., 270.], 350., true).unwrap(), 0);
        assert!(nearest(&[1., 2., 3.], 8., false).is_err());
    }
    #[test]
    fn mercator_uses_standard_parallel_and_grib2_scan_spacing() {
        let mut s = [0u8; 72];
        s[..5].copy_from_slice(&[0, 0, 0, 72, 3]);
        s[13] = 10;
        s[14] = 6;
        for (offset, v) in [
            (6, 321u32 * 225),
            (30, 321),
            (34, 225),
            (38, 18_072_699),
            (42, 198_474_999),
            (47, 20_000_000),
            (51, 23_087_799),
            (55, 206_130_990),
            (64, 2_500_000),
            (68, 2_500_000),
        ] {
            s[offset..offset + 4].copy_from_slice(&v.to_be_bytes());
        }
        s[59] = 64;
        let axes = Axes::from_grid(&GridDefinition::parse(&s).unwrap()).unwrap();
        // Independent ecCodes result on the archived Hawaii grid.
        let (i, j, lat, lon) = axes.locate(21.3099, -157.8581).unwrap();
        assert_eq!((i, j), (153, 144));
        assert!((lat - 21.315837854192576).abs() < 1e-9);
        assert!((lon + 157.86446198263815).abs() < 1e-9);
        assert!(axes.locate(18., -66.).is_err());
        s[63] = 1;
        assert!(Axes::from_grid(&GridDefinition::parse(&s).unwrap()).is_err());
    }

    #[test]
    fn polar_axes_match_proj_across_the_dateline_and_both_poles() {
        let mut section = [0u8; 65];
        section[..5].copy_from_slice(&[0, 0, 0, 65, 3]);
        section[13] = 20;
        section[14] = 6;
        for (i, value) in [
            (6, 1_193_781u32),
            (30, 1299),
            (34, 919),
            (38, 41_612_949),
            (42, 185_117_126),
            (47, 60_000_000),
            (51, 225_000_000),
            (55, 3_000_000),
            (59, 3_000_000),
        ] {
            section[i..i + 4].copy_from_slice(&value.to_be_bytes());
        }
        section[46] = 8;
        section[64] = 64;
        let axes = Axes::from_grid(&GridDefinition::parse(&section).unwrap()).unwrap();
        for (lat, lon, col, row, a, b) in [
            (61.2181, -149.9003, 880, 384, 61.226774591, -149.917558689),
            (52.8, 173., 91, 545, 52.802849011, 173.013000093),
            (64.838, 212.284, 947, 504, 64.851045955, -147.722964199),
        ] {
            let (i, j, y, x) = axes.locate(lat, lon).unwrap();
            assert_eq!((i, j), (col, row));
            assert!((a - y).abs() < 1e-8 && (b - x).abs() < 1e-8);
        }
        assert!(axes.locate(0., 0.).is_err());
        let p = Lambert::polar(6_371_229., -70., 15., 128).unwrap();
        let (x, y) = p.xy(-72., 25.);
        assert!((x - 339_890.38017832).abs() < 1e-5 && (y - 1_927_614.13376826).abs() < 1e-5);
        assert!(Lambert::polar(6_371_229., 70., 15., 64).is_err());
    }
    #[test]
    fn southern_lambert_matches_smn_corners_and_buenos_aires() {
        let p =
            Lambert::spherical(6_370_000., -35f64.to_radians(), -35f64.to_radians(), -65.).unwrap();
        let (_, y0) = p.xy(-34.99999, -65.);
        for (x, y, lat, lon) in [
            (-1_996_000., -2_496_000., -54.386831649, -94.330795807),
            (1_996_000., 2_496_000., -11.645949665, -47.968704883),
            (604_000., 24_000., -34.604444092, -58.394924800),
        ] {
            let (a, b) = p.ll(x, y + y0);
            assert!((a - lat).abs() < 1e-8 && (b - lon).abs() < 1e-8);
            let (u, v) = p.xy(lat, lon);
            assert!((x - u).abs() < 0.001 && (y + y0 - v).abs() < 0.001);
        }
    }
    #[test]
    fn projected_coordinates_round_trip() {
        let p = Lambert {
            n: 0.63,
            k: 12_000_000.,
            meridian: 262.5,
        };
        let (x, y) = p.xy(40.75, -111.85);
        let (lat, lon) = p.ll(x, y);
        assert!((lat - 40.75).abs() < 1e-8 && (lon + 111.85).abs() < 1e-8);
    }
}

#[test]
fn grib2_height_and_period_are_distinct_for_national_and_global_grids() {
    use grib_reader::parameter::lookup_parameter;
    for center in [7, 78, 98] {
        for (number, name) in [
            (5, "WVHGT"),
            (6, "WVPER"),
            (8, "SWELL"),
            (9, "SWPER"),
            (14, "WWSDIR"),
            (15, "MWSPER"),
            (35, "PPERWW"),
            (36, "PPERTS"),
        ] {
            let p = lookup_parameter(10, 0, number, center, 0, 0);
            assert_eq!(parameter_labels(center, &p).0, name);
        }
    }
}
