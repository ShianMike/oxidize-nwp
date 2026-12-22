//! Template 5.40. Decode the smallest enclosing rectangle in packed
//! coordinates and scale only the requested samples.
use super::{packed, projected1};
use anyhow::{Result, ensure};
use grib_reader::{
    Message,
    data::{DataRepresentation, ScaledPackingParams},
};
use jpeg2k::{DecodeArea, DecodeParameters, Image};

pub(super) fn local(
    msg: &Message<'_>,
    cells: impl IntoIterator<Item = (usize, usize)>,
    emit: impl FnMut(usize, Option<f32>),
) -> Result<bool> {
    let DataRepresentation::Jpeg2000Packing(j) = &msg.metadata().data_representation else {
        return Ok(false);
    };
    let Some(mode) = msg.grid_definition().scanning_mode() else {
        return Ok(false);
    };
    if mode & 0x2f != 0 || msg.edition() != 2 {
        return Ok(false);
    }
    let Some(stream) = packed::dense_payload(msg)? else {
        return Ok(false);
    };
    let (nx, ny) = projected1::shape(msg);
    ensure!(
        nx.checked_mul(ny) == Some(j.packing.encoded_values),
        "JPEG 2000 grid length mismatch"
    );
    let mut indices = vec![];
    for (i, (x, y)) in cells.into_iter().enumerate() {
        ensure!(x < nx && y < ny, "JPEG 2000 point outside grid");
        indices.push((i, y * nx + packed::scan_column(nx, x, y, mode & 16 != 0)));
    }
    sample(stream, &j.packing, &indices, emit)?;
    Ok(true)
}

pub(super) fn sample(
    stream: &[u8],
    p: &ScaledPackingParams,
    indices: &[(usize, usize)],
    mut emit: impl FnMut(usize, Option<f32>),
) -> Result<()> {
    if indices.is_empty() {
        return Ok(());
    }
    ensure!(
        indices.iter().all(|&(_, i)| i < p.encoded_values),
        "JPEG 2000 point outside field"
    );
    if p.bits_per_value == 0 {
        ensure!(stream.is_empty(), "unexpected constant field payload");
        for &(site, _) in indices {
            emit(
                site,
                p.reference_value.is_finite().then_some(p.reference_value),
            );
        }
        return Ok(());
    }
    // Validate SOC and the single-component SIZ marker before native allocation.
    ensure!(
        stream.len() >= 45
            && stream.starts_with(&[0xff, 0x4f, 0xff, 0x51, 0, 41])
            && stream[40..42] == [0, 1]
            && stream[42] < p.bits_per_value
            && p.bits_per_value <= 31
            && stream[43..45] == [1, 1],
        "expected a single unsigned JPEG 2000 component"
    );
    let word = |i: usize| u32::from_be_bytes(stream[i..i + 4].try_into().unwrap()) as usize;
    let (xs, ys, ox, oy) = (word(8), word(12), word(16), word(20));
    ensure!(
        xs > ox
            && ys > oy
            && xs <= i32::MAX as usize
            && ys <= i32::MAX as usize
            && (xs - ox).checked_mul(ys - oy) == Some(p.encoded_values)
            && p.encoded_values <= 100_000_000,
        "invalid JPEG 2000 dimensions"
    );
    let nx = xs - ox;
    let (mut left, mut top, mut right, mut bottom) = (nx, ys - oy, 0, 0);
    for &(_, i) in indices {
        let (x, y) = (i % nx, i / nx);
        left = left.min(x);
        top = top.min(y);
        right = right.max(x + 1);
        bottom = bottom.max(y + 1);
    }
    let area = DecodeArea::new(
        (ox + left) as u32,
        (oy + top) as u32,
        (ox + right) as u32,
        (oy + bottom) as u32,
    );
    let image =
        Image::from_bytes_with(stream, DecodeParameters::default().decode_area(Some(area)))?;
    let [band] = image.components() else {
        anyhow::bail!("unexpected JPEG 2000 components")
    };
    let w = right - left;
    ensure!(
        !band.is_signed()
            && band.precision() <= u32::from(p.bits_per_value)
            && band.width() as usize == w
            && band.height() as usize == bottom - top,
        "unexpected JPEG 2000 window"
    );
    let binary = 2f64.powi(p.binary_scale.into());
    let decimal = 10f64.powi(-i32::from(p.decimal_scale));
    for &(site, i) in indices {
        let raw = band.data()[(i / nx - top) * w + (i % nx - left)];
        ensure!(raw >= 0, "negative JPEG 2000 code");
        let value = ((f64::from(p.reference_value) + f64::from(raw) * binary) * decimal) as f32;
        emit(site, value.is_finite().then_some(value));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    // Losslessly encoded 5 x 4 unsigned ramp, values 0..19.
    const RAMP: &[u8] = &[
        255, 79, 255, 81, 0, 41, 0, 0, 0, 0, 0, 5, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5,
        0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 7, 1, 1, 255, 82, 0, 12, 0, 0, 0, 1, 0, 1, 4, 4,
        0, 1, 255, 92, 0, 7, 64, 64, 72, 72, 80, 255, 100, 0, 37, 0, 1, 67, 114, 101, 97, 116, 101,
        100, 32, 98, 121, 32, 79, 112, 101, 110, 74, 80, 69, 71, 32, 118, 101, 114, 115, 105, 111,
        110, 32, 50, 46, 53, 46, 52, 255, 144, 0, 10, 0, 0, 0, 0, 0, 30, 0, 1, 255, 147, 223, 128,
        56, 7, 163, 108, 68, 105, 153, 12, 160, 62, 16, 128, 11, 59, 255, 217,
    ];
    #[test]
    fn window_offsets_scaling_repetition_and_bounds() {
        let mut p = ScaledPackingParams {
            encoded_values: 20,
            reference_value: 10.,
            binary_scale: 1,
            decimal_scale: 1,
            bits_per_value: 8,
            original_field_type: 0,
        };
        let mut v = [None; 3];
        sample(RAMP, &p, &[(0, 13), (1, 7), (2, 7)], |i, n| v[i] = n).unwrap();
        assert_eq!(v, [Some(3.6), Some(2.4), Some(2.4)]);
        sample(RAMP, &p, &[(0, 19)], |_, n| assert_eq!(n, Some(4.8))).unwrap();
        assert!(sample(RAMP, &p, &[(0, 20)], |_, _| {}).is_err());
        assert!(sample(&RAMP[..42], &p, &[(0, 0)], |_, _| {}).is_err());
        p.encoded_values = 19;
        assert!(sample(RAMP, &p, &[(0, 0)], |_, _| {}).is_err());
        p.bits_per_value = 0;
        sample(&[], &p, &[(0, 1)], |_, v| assert_eq!(v, Some(10.))).unwrap();
    }
}
