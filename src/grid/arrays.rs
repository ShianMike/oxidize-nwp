//! Bounded, homogeneous GRIB fields for native arrays and scientific bindings.
use super::{
    Axes, GribFile, GridDefinition, Lambert, Message, Metadata, Remote, metadata, open, projected1,
    radians, wrap,
};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use serde_json::{Value, json};
use std::{collections::BTreeSet, path::Path};

#[derive(Serialize)]
pub struct Plane {
    pub metadata: Metadata,
    pub units: Option<&'static str>,
    pub grid_relative: Option<bool>,
    /// Row-major data in the same order as the x and y axes.
    #[serde(skip)]
    pub values: Vec<f32>,
}

#[derive(Serialize)]
pub struct Dataset {
    /// Geographic axes in degrees, projected axes in metres.
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    /// CF grid mapping for projected coordinates.
    pub mapping: Option<Value>,
    pub fields: Vec<Plane>,
}

// A short positive list of common WMO parameters. Unknown codes stay unlabelled.
fn units(m: &Metadata) -> Option<&'static str> {
    if m.probability.is_some() {
        return Some("%");
    }
    if m.edition != 2 {
        return None;
    }
    Some(match (m.discipline?, m.category?, m.parameter_number) {
        (0, 0, 0..=7) | (10, 3, 0) => "K",
        (0, 1, 0) => "kg kg-1",
        (0, 1, 1) | (0, 6, 1..=5) => "%",
        (0, 1, 3 | 8 | 13) => "kg m-2",
        (0, 1, 7) => "kg m-2 s-1",
        (0, 2, 0) | (10, 0, 4 | 7 | 10 | 12 | 14) => "degree",
        (10, 0, 3 | 5 | 8) => "m",
        (10, 0, 6 | 9 | 11 | 13 | 15 | 35 | 36) => "s",
        (0, 2, 1..=3 | 9 | 22) => "m s-1",
        (0, 2, 8) => "Pa s-1",
        (0, 3, 0 | 1) => "Pa",
        (0, 3, 4) => "m2 s-2",
        (0, 3, 5) => "gpm",
        (0, 3, 6) | (0, 19, 0) => "m",
        _ => return None,
    })
}

fn mapping(msg: &Message<'_>, axes: &Axes) -> Result<Option<Value>> {
    let Some((l, x0, y0)) = &axes.projection else {
        return Ok(None);
    };
    let grid = msg.grid_definition();
    let lon = wrap(l.meridian);
    if let GridDefinition::PolarStereographic(p) = grid {
        let core = grid.projected_core().context("missing grid geometry")?;
        return Ok(Some(json!({"grid_mapping_name":"polar_stereographic",
            "earth_radius":Lambert::radius(core)?,"straight_vertical_longitude_from_pole":lon,
            "latitude_of_projection_origin":90.*l.n,"standard_parallel":p.lat_d as f64*1e-6,
            "false_easting":-x0,"false_northing":-y0})));
    }
    let (radius, a, b) = if let GridDefinition::LambertConformal(g) = grid {
        let core = grid.projected_core().context("missing grid geometry")?;
        (
            Lambert::radius(core)?,
            radians(g.latin1).to_degrees(),
            radians(g.latin2).to_degrees(),
        )
    } else {
        let g = projected1::grid(msg)?;
        let angle = |i: usize| {
            let v = u32::from_be_bytes([0, g[i], g[i + 1], g[i + 2]]);
            (v & 0x7fffff) as f64 * if v & 0x800000 == 0 { 0.001 } else { -0.001 }
        };
        (6_367_470., angle(28), angle(31))
    };
    let (_, origin) = l.xy(a, lon);
    Ok(Some(json!({"grid_mapping_name":"lambert_conformal_conic",
        "earth_radius":radius,"standard_parallel":[a,b],"longitude_of_central_meridian":lon,
        "latitude_of_projection_origin":a,"false_easting":-x0,"false_northing":origin-y0})))
}

fn decode(file: &GribFile, fields: &[usize], max_cells: usize) -> Result<Dataset> {
    let ids = fields.iter().copied().collect::<BTreeSet<_>>();
    ensure!(
        ids.len() == fields.len() && ids.iter().all(|&i| i > 0 && i <= file.message_count()),
        "expected unique one-based field numbers"
    );
    let first = file.message(ids.first().copied().unwrap_or(1) - 1)?;
    let (width, height) = projected1::shape(&first);
    let cells = width.checked_mul(height).context("invalid grid size")?;
    let count = if ids.is_empty() {
        file.message_count()
    } else {
        ids.len()
    };
    ensure!(
        cells > 0 && count <= max_cells / cells,
        "decoded fields exceed max_cells or have invalid dimensions"
    );
    let axes = Axes::new(&first)?;
    ensure!(
        axes.xs.len() == width && axes.ys.len() == height,
        "grid dimensions disagree"
    );
    let projection = mapping(&first, &axes)?;
    let mut planes = Vec::with_capacity(count);
    for msg in file.messages() {
        if !ids.is_empty() && !ids.contains(&(msg.index() + 1)) {
            continue;
        }
        ensure!(
            first.grid_definition() == msg.grid_definition()
                && (!projected1::matches(&first)
                    || projected1::grid(&first)? == projected1::grid(&msg)?),
            "selected fields use different grids, select compatible fields"
        );
        let m = metadata(&msg);
        let grid_relative = if axes.projection.is_none() {
            // Geographic and unrotated Mercator axes have no convergence.
            Some(false)
        } else if let Some(core) = msg.grid_definition().projected_core() {
            Some(core.resolution_and_component_flags & 8 != 0)
        } else if projected1::matches(&msg) {
            Some(projected1::grid(&msg)?[16] & 8 != 0)
        } else {
            None
        };
        let values = projected1::values(&msg)?;
        ensure!(values.len() == cells, "incorrect decoded grid length");
        planes.push(Plane {
            units: units(&m),
            metadata: m,
            values,
            grid_relative,
        });
    }
    Ok(Dataset {
        x: axes.xs,
        y: axes.ys,
        mapping: projection,
        fields: planes,
    })
}

/// Decode fields from a local GRIB file. Empty field numbers select all.
/// The limit counts values across fields, independently of compressed size.
pub fn arrays(path: impl AsRef<Path>, fields: &[usize], max_cells: usize) -> Result<Dataset> {
    decode(&open(path.as_ref())?, fields, max_cells)
}

impl Remote {
    /// Decode selected one-based field numbers from the in-memory subset.
    pub fn arrays(&self, fields: &[usize], max_cells: usize) -> Result<Dataset> {
        decode(&self.file, fields, max_cells)
    }
}
