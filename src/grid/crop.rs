//! Geographic GRIB2 output. Each selected logical field becomes one physical
//! message with a new rectangular grid, explicit missing cells and IEEE packing.
use super::{Axes, Bounds, GribFile, GridDefinition, Message, Remote, open, wrap};
use crate::{Format, artifact};
use anyhow::{Context, Result, bail, ensure};
use grib_reader::sections::{FieldSections, SectionRef, index_fields};
use serde::Serialize;
use std::{
    collections::BTreeSet,
    io::{BufWriter, Write},
    path::Path,
};
use tempfile::NamedTempFile;

#[derive(Debug, Serialize)]
pub struct Crop {
    pub bytes: u64,
    pub fields: Vec<CroppedField>,
}

#[derive(Debug, Serialize)]
pub struct CroppedField {
    pub field: usize,
    pub width: usize,
    pub height: usize,
    pub missing: usize,
}

fn put(buf: &mut [u8], pos: usize, n: u32) {
    buf[pos..pos + 4].copy_from_slice(&n.to_be_bytes());
}

fn origin(buf: &mut [u8], pos: usize, lat: f64, lon: f64) -> Result<()> {
    ensure!(
        lat.abs() <= 90. && lon.is_finite(),
        "invalid GRIB coordinates"
    );
    // WMO uses signed magnitude for negative latitude. A new longitude
    // is always canonical, including the point just west of the prime meridian.
    let y = (lat * 1e6).round() as i32;
    put(buf, pos, y.unsigned_abs() | if y < 0 { 1 << 31 } else { 0 });
    put(
        buf,
        pos + 4,
        (lon.rem_euclid(360.) * 1e6).round() as u32 % 360_000_000,
    );
    Ok(())
}

struct Window {
    source_width: usize,
    source_cells: usize,
    columns: Vec<usize>,
    rows: Vec<usize>,
    // For a projected grid the bounding rectangle can include outside cells.
    inside: Vec<bool>,
    first: (f64, f64),
    last: (f64, f64),
}

impl Window {
    fn new(msg: &Message<'_>, b: Bounds) -> Result<Self> {
        let grid = msg.grid_definition();
        let (nx, ny) = super::projected1::shape(msg);
        ensure!(
            nx > 0 && ny > 0 && nx <= 16_777_216 / ny,
            "cropping is limited to 16,777,216 input cells per field"
        );
        ensure!(
            matches!(
                grid,
                GridDefinition::LatLon(_)
                    | GridDefinition::Mercator(_)
                    | GridDefinition::LambertConformal(_)
                    | GridDefinition::PolarStereographic(_)
            ),
            "crop supports regular latitude/longitude, Mercator, Lambert conformal and polar stereographic GRIB2 grids"
        );
        let axes = Axes::new(msg)?;
        ensure!(
            axes.xs.len() == nx && axes.ys.len() == ny,
            "inconsistent grid dimensions"
        );
        let (columns, rows, inside, first, last) = if let Some((proj, x0, y0)) = &axes.projection {
            let ll = |i: usize, j: usize| proj.ll(x0 + axes.xs[i], y0 + axes.ys[j]);
            let (mut left, mut top, mut right, mut bottom) = (nx, ny, 0, 0);
            let mut mask = vec![false; nx * ny];
            for j in 0..ny {
                for i in 0..nx {
                    let (lat, lon) = ll(i, j);
                    if b.contains(lon, lat) {
                        left = left.min(i);
                        right = right.max(i);
                        top = top.min(j);
                        bottom = bottom.max(j);
                        mask[j * nx + i] = true;
                    }
                }
            }
            ensure!(
                left <= right && top <= bottom,
                "no grid cell centres inside these bounds"
            );
            (
                (left..=right).collect(),
                (top..=bottom).collect(),
                mask,
                ll(left, top),
                ll(right, bottom),
            )
        } else {
            let (mut columns, rows) = b.axes(&axes);
            ensure!(
                !columns.is_empty() && !rows.is_empty(),
                "no grid cell centres inside these bounds"
            );
            // A global grid may wrap in the middle of the requested region.
            // Sort only its one-dimensional column indices, preserving the scan.
            if matches!(grid, GridDefinition::LatLon(_)) && nx > 1 {
                let step = wrap(axes.xs[1] - axes.xs[0]);
                columns.sort_by(|&a, &c| {
                    b.distance_east(axes.xs[a])
                        .total_cmp(&b.distance_east(axes.xs[c]))
                });
                if step < 0. {
                    columns.reverse();
                }
                ensure!(
                    columns
                        .windows(2)
                        .all(
                            |pair| (wrap(axes.xs[pair[1]] - axes.xs[pair[0]]) - step).abs()
                                <= 1.1e-6
                        ),
                    "requested longitude range is disconnected on this grid"
                );
            } else {
                ensure!(
                    columns.windows(2).all(|p| p[1] == p[0] + 1),
                    "disconnected Mercator window"
                );
            }
            let first = (axes.ys[rows[0]], axes.xs[columns[0]]);
            let last = (
                axes.ys[*rows.last().unwrap()],
                axes.xs[*columns.last().unwrap()],
            );
            (columns, rows, Vec::new(), first, last)
        };
        Ok(Self {
            source_width: nx,
            source_cells: nx * ny,
            columns,
            rows,
            inside,
            first,
            last,
        })
    }

    fn grid(&self, raw: &[u8]) -> Result<Vec<u8>> {
        ensure!(
            raw.len() >= 65 && raw[5] == 0 && raw[10] == 0,
            "expected a regular, explicitly specified grid"
        );
        ensure!(
            raw[6..10] == (self.source_cells as u32).to_be_bytes(),
            "inconsistent GRIB point count"
        );
        let mut g = raw.to_vec();
        let nx = self.columns.len() as u32;
        let ny = self.rows.len() as u32;
        put(&mut g, 6, nx * ny);
        put(&mut g, 30, nx);
        put(&mut g, 34, ny);
        let (first, last, scan) = match (u16::from_be_bytes([g[12], g[13]]), g.len()) {
            (0, 72) => {
                ensure!(
                    g[38..42] == [0; 4] || g[38..42] == [255; 4],
                    "crop requires microdegree coordinates"
                );
                (46, Some(55), 71)
            }
            (10, 72) => (38, Some(51), 59),
            (20, 65) | (30, 81) => (38, None, 64),
            _ => bail!("unsupported grid definition for crop"),
        };
        ensure!(
            g[scan] & 0x3f == 0,
            "crop requires consecutive rows in a consistent direction"
        );
        origin(&mut g, first, self.first.0, self.first.1)?;
        if let Some(pos) = last {
            origin(&mut g, pos, self.last.0, self.last.1)?;
        }
        Ok(g)
    }

    fn indices(&self) -> impl Iterator<Item = usize> + '_ {
        self.rows
            .iter()
            .flat_map(move |&j| self.columns.iter().map(move |&i| j * self.source_width + i))
    }
}

fn write_field(
    out: &mut impl Write,
    msg: &Message<'_>,
    parts: &FieldSections,
    w: &Window,
    remaining: u64,
) -> Result<(u64, CroppedField)> {
    let raw = msg.raw_bytes();
    let section = |r: SectionRef| &raw[r.offset..r.offset + r.length];
    let grid = w.grid(section(parts.grid))?;
    let id = section(parts.identification);
    let local = parts.local_use.map(section).unwrap_or_default();
    let product = section(parts.product);
    let count = w.rows.len() * w.columns.len();
    let prefix = 16 + id.len() + local.len() + grid.len() + product.len() + 12 + 6 + 5 + 4;
    ensure!(prefix as u64 <= remaining, "crop exceeds output byte limit");
    let data = super::projected1::values(msg)?;
    ensure!(
        data.len() == w.source_cells,
        "incorrect decoded grid length"
    );
    let mut bits = vec![0u8; count.div_ceil(8)];
    let mut valid = 0usize;
    for (i, k) in w.indices().enumerate() {
        if (w.inside.is_empty() || w.inside[k]) && data[k].is_finite() {
            bits[i / 8] |= 128 >> (i % 8);
            valid += 1;
        }
    }
    let bitmap = if valid == count {
        &[][..]
    } else {
        bits.as_slice()
    };
    let length = (prefix + bitmap.len() + 4 * valid) as u64;
    ensure!(length <= remaining, "crop exceeds output byte limit");
    out.write_all(&raw[..8])?;
    out.write_all(&length.to_be_bytes())?;
    for s in [id, local, &grid, product] {
        out.write_all(s)?;
    }
    // Template 5.4, code table 5.7 value 1, IEEE single precision.
    out.write_all(&[0, 0, 0, 12, 5])?;
    out.write_all(&(valid as u32).to_be_bytes())?;
    out.write_all(&[0, 4, 1])?;
    out.write_all(&((6 + bitmap.len()) as u32).to_be_bytes())?;
    out.write_all(&[6, if bitmap.is_empty() { 255 } else { 0 }])?;
    out.write_all(bitmap)?;
    out.write_all(&((5 + 4 * valid) as u32).to_be_bytes())?;
    out.write_all(&[7])?;
    for (i, k) in w.indices().enumerate() {
        if bits[i / 8] & (128 >> (i % 8)) != 0 {
            out.write_all(&data[k].to_be_bytes())?;
        }
    }
    out.write_all(b"7777")?;
    Ok((
        length,
        CroppedField {
            field: msg.index() + 1,
            width: w.columns.len(),
            height: w.rows.len(),
            missing: count - valid,
        },
    ))
}

fn save(
    file: &GribFile,
    bounds: Bounds,
    fields: &[usize],
    output: &Path,
    max_bytes: u64,
) -> Result<Crop> {
    ensure!(
        !output.try_exists()? && !crate::receipt_path(output).try_exists()?,
        "output or receipt already exists"
    );
    let selected: BTreeSet<_> = fields.iter().copied().collect();
    ensure!(
        selected.len() == fields.len()
            && selected
                .iter()
                .all(|&i| (1..=file.message_count()).contains(&i)),
        "expected unique one-based field numbers"
    );
    let mut tmp = NamedTempFile::new_in(artifact::parent(output))?;
    let mut out = BufWriter::new(&mut tmp);
    let mut report = Crop {
        bytes: 0,
        fields: Vec::new(),
    };
    let mut cached: Option<(GridDefinition, Window)> = None;
    let mut offset = None;
    let mut sections = Vec::new();
    for msg in file.messages() {
        if !selected.is_empty() && !selected.contains(&(msg.index() + 1)) {
            continue;
        }
        ensure!(msg.edition() == 2, "crop requires GRIB2 fields");
        if cached
            .as_ref()
            .is_none_or(|(g, _)| g != msg.grid_definition())
        {
            cached = Some((msg.grid_definition().clone(), Window::new(&msg, bounds)?));
        }
        let meta = msg.metadata();
        if offset != Some(meta.message_offset) {
            offset = Some(meta.message_offset);
            sections = index_fields(msg.raw_bytes())?;
        }
        let parts = sections
            .get(meta.field_index_in_message)
            .context("missing GRIB field sections")?;
        let w = &cached.as_ref().unwrap().1;
        let (length, field) = write_field(&mut out, &msg, parts, w, max_bytes - report.bytes)?;
        report.bytes += length;
        report.fields.push(field);
    }
    out.flush()?;
    drop(out);
    ensure!(
        !report.fields.is_empty() && tmp.as_file().metadata()?.len() == report.bytes,
        "incomplete GRIB2 output"
    );
    artifact::validate(tmp.path(), Format::Grib)?;
    tmp.persist_noclobber(output)?;
    Ok(report)
}

/// Save grid cells inside inclusive bounds as single-precision GRIB2.
/// Select one-based logical fields (empty for all). Writes in source order,
/// refuses existing destinations and applies the byte limit to the entire output.
pub fn crop(
    path: impl AsRef<Path>,
    bounds: Bounds,
    fields: &[usize],
    output: impl AsRef<Path>,
    max_bytes: u64,
) -> Result<Crop> {
    save(
        &open(path.as_ref())?,
        bounds,
        fields,
        output.as_ref(),
        max_bytes,
    )
}

impl Remote {
    /// Crop in memory without writing the downloaded source messages to disk.
    /// Field numbers refer to the logical fields in this remote selection.
    pub fn crop(
        &self,
        bounds: Bounds,
        fields: &[usize],
        output: impl AsRef<Path>,
        max_bytes: u64,
    ) -> Result<Crop> {
        save(&self.file, bounds, fields, output.as_ref(), max_bytes)
    }
}
