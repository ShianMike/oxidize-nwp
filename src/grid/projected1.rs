//! GRIB1 Mercator and Lambert grids. The decoder retains the raw grid
//! definition but reports a zero point count for these two templates.
//! <https://codes.ecmwf.int/grib/format/grib1/grids/1/>
//! <https://codes.ecmwf.int/grib/format/grib1/grids/3/>
use super::{Axes, Lambert};
use anyhow::{Context, Result, ensure};
use grib_reader::{GridDefinition, Message, grib1};

pub(super) fn matches(msg: &Message<'_>) -> bool {
    msg.edition() == 1 && matches!(msg.grid_definition(), GridDefinition::Unsupported(1 | 3))
}

pub(super) fn grid<'a>(msg: &'a Message<'_>) -> Result<&'a [u8]> {
    let raw = msg.raw_bytes();
    let section = grib1::parse_message_sections(raw)?
        .grid
        .context("missing GRIB1 grid")?;
    Ok(&raw[section.offset..section.offset + section.length])
}

fn dimensions(g: &[u8]) -> Result<(usize, usize)> {
    ensure!(
        g.len() >= 42 && matches!(g[5], 1 | 3),
        "invalid GRIB1 projected grid"
    );
    let nx = u16::from_be_bytes([g[6], g[7]]) as usize;
    let ny = u16::from_be_bytes([g[8], g[9]]) as usize;
    ensure!(
        (1..65535).contains(&nx) && (1..65535).contains(&ny) && nx * ny <= 16_777_216,
        "invalid or oversized GRIB1 dimensions {nx} x {ny}"
    );
    Ok((nx, ny))
}

pub(super) fn shape(msg: &Message<'_>) -> (usize, usize) {
    if matches(msg) {
        grid(msg).and_then(dimensions).unwrap_or_default()
    } else {
        msg.grid_shape()
    }
}

pub(super) fn axes(msg: &Message<'_>) -> Result<Axes> {
    let g = grid(msg)?;
    let (nx, ny) = dimensions(g)?;
    let unsigned = |i: usize| u32::from_be_bytes([0, g[i], g[i + 1], g[i + 2]]);
    let degrees = |i| {
        let raw = unsigned(i);
        let sign = if raw & 0x800000 != 0 { -1.0 } else { 1.0 };
        sign * f64::from(raw & 0x7fffff) / 1000.
    };
    if g[5] == 1 {
        ensure!(
            g[16] & 0xc0 == 0x80
                && (1..0xffffff).contains(&unsigned(28))
                && (1..0xffffff).contains(&unsigned(31))
                && degrees(23).abs() < 90.,
            "unsupported GRIB1 Mercator grid"
        );
        return mercator(
            nx,
            ny,
            (degrees(10), degrees(13)),
            (degrees(17), degrees(20)),
            g[27],
        );
    }
    let (lat, lon, meridian, p1, p2) = (
        degrees(10),
        degrees(13),
        degrees(17),
        degrees(28),
        degrees(31),
    );
    let (dx, dy, scan) = (unsigned(20), unsigned(23), g[27]);
    // GRIB1 grid 3, note 7: resolution flag bit 1 does not apply to
    // Lambert grids. Archived RUC files clear it but supply valid Dx/Dy.
    // Keep rejecting oblate Earth, unsupported poles and irregular scans.
    ensure!(
        g[16] & 0x40 == 0 && g[26] == 0 && scan & 0x3f == 0,
        "unsupported GRIB1 Lambert Earth, projection centre or scan mode"
    );
    ensure!(
        lat.abs() < 90.
            && lon.abs() <= 360.
            && meridian.abs() <= 360.
            && p1.abs() < 90.
            && p2.abs() < 90.
            && (1..0xffffff).contains(&dx)
            && (1..0xffffff).contains(&dy),
        "invalid GRIB1 Lambert coordinates or spacing"
    );
    let l = Lambert::spherical(6_367_470., p1.to_radians(), p2.to_radians(), meridian)?;
    let (x0, y0) = l.xy(lat, lon);
    let dx = f64::from(dx) * if scan & 0x80 != 0 { -1. } else { 1. };
    let dy = f64::from(dy) * if scan & 0x40 != 0 { 1. } else { -1. };
    Ok(Axes {
        xs: (0..nx).map(|i| i as f64 * dx).collect(),
        ys: (0..ny).map(|j| j as f64 * dy).collect(),
        projection: Some((l, x0, y0)),
    })
}

// The grid specifies both endpoints. Interpolate the spherical Mercator
// ordinates, where the scale cancels. Using integer metre increments would
// accumulate rounding error across a row. Longitude is linear in easting.
fn mercator(
    nx: usize,
    ny: usize,
    (lat1, lon1): (f64, f64),
    (lat2, lon2): (f64, f64),
    scan: u8,
) -> Result<Axes> {
    ensure!(
        nx > 1
            && ny > 1
            && lat1.abs() < 90.
            && lat2.abs() < 90.
            && lon1.abs() <= 360.
            && lon2.abs() <= 360.
            && scan & 0x3f == 0,
        "invalid GRIB1 Mercator grid or scan mode"
    );
    let dir = if scan & 0x80 == 0 { 1. } else { -1. };
    let span = dir * ((lon2 - lon1) * dir).rem_euclid(360.);
    ensure!(
        span != 0. && lat1 != lat2 && (lat2 > lat1) == (scan & 0x40 != 0),
        "inconsistent Mercator endpoints"
    );
    let y0 = lat1.to_radians().tan().asinh();
    let dy = (lat2.to_radians().tan().asinh() - y0) / (ny - 1) as f64;
    let dx = span / (nx - 1) as f64;
    Ok(Axes {
        xs: (0..nx).map(|i| lon1 + i as f64 * dx).collect(),
        ys: (0..ny)
            .map(|j| (y0 + j as f64 * dy).sinh().atan().to_degrees())
            .collect(),
        projection: None,
    })
}

pub(super) fn values(msg: &Message<'_>) -> Result<Vec<f32>> {
    if !matches(msg) {
        let mut values = msg.read_flat_data_as_f32()?;
        // Some GRIB2 encoders use no data bits for an entirely missing
        // outlook. Keep the full-grid path consistent with the group reader.
        if let grib_reader::data::DataRepresentation::ComplexPacking(p) =
            &msg.metadata().data_representation
            && p.missing_value_management > 0
            && p.group_reference_bits == 0
            && p.group_width_reference == 0
            && p.group_width_bits == 0
            && p.num_groups > 0
        {
            values.fill(f32::NAN);
        }
        return Ok(values);
    }
    let (nx, ny) = dimensions(grid(msg)?)?;
    let n = nx * ny;
    let raw = msg.raw_bytes();
    let sections = grib1::parse_message_sections(raw)?;
    let bitmap = sections
        .bitmap
        .map(|s| grib1::bitmap_payload(&raw[s.offset..s.offset + s.length]))
        .transpose()?
        .flatten();
    let encoded = if let Some(bits) = bitmap {
        ensure!(bits.len() * 8 >= n, "truncated GRIB1 bitmap");
        let (whole, tail) = (n / 8, n % 8);
        let count: usize = bits[..whole].iter().map(|v| v.count_ones() as usize).sum();
        count
            + if tail > 0 {
                (bits[whole] >> (8 - tail)).count_ones() as usize
            } else {
                0
            }
    } else {
        n
    };
    let s = sections.data;
    let bds = &raw[s.offset..s.offset + s.length];
    let (header, repr) =
        grib1::BinaryDataSection::parse(bds, sections.product.decimal_scale, encoded)?;
    ensure!(
        header.flags & 0b1101 == 0,
        "expected GRIB1 simple grid packing"
    );
    ensure!(
        (bds.len() - 11) * 8
            == encoded * usize::from(header.bits_per_value) + usize::from(header.unused_bits),
        "GRIB1 payload length does not match grid and bitmap"
    );
    let data = grib1::decode_simple_field(&bds[11..], &repr, bitmap, n)?;
    ensure!(data.len() == n, "inconsistent GRIB1 field size");
    Ok(data.into_iter().map(|v| v as f32).collect())
}

#[test]
fn mercator_matches_projected_cyprus_cell_and_wraps_longitude() {
    let a = mercator(153, 119, (36.240, 31.279), (33.531, 35.533), 0).unwrap();
    let (i, j, lat, lon) = a.locate(35.17, 33.36).unwrap();
    assert_eq!((i, j), (74, 47));
    assert!((lat - 35.17170856949439).abs() < 1e-9);
    assert!((lon - 33.35002631578948).abs() < 1e-9);
    let b = mercator(3, 3, (-10., -179.), (10., 179.), 0xc0).unwrap();
    assert_eq!(b.locate(0., -180.).unwrap(), (1, 1, 0., -180.));
}
