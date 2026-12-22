//! Random access for dense, simple-packed fields. Each cell is a fixed-width
//! unsigned integer in scan order. See complex.rs for grouped fields.
use super::{cell_value, projected1};
use anyhow::{Context, Result, ensure};
use grib_reader::{
    Message,
    data::{DataRepresentation, ScaledPackingParams},
    grib1, sections,
};

// Coordinates are in grid order. Both the GRIB bitmap and value stream
// follow physical scan order, which reverses odd rows on NWS grids.
pub(super) fn scan_column(nx: usize, column: usize, row: usize, alternating: bool) -> usize {
    if alternating && row % 2 == 1 {
        nx - 1 - column
    } else {
        column
    }
}

pub(super) enum Values<'a> {
    Grid(Vec<f32>),
    Simple {
        payload: &'a [u8],
        params: &'a ScaledPackingParams,
        alternating: bool,
    },
}

impl<'a> Values<'a> {
    pub(super) fn new(msg: &'a Message<'_>) -> Result<Self> {
        if let DataRepresentation::SimplePacking(params) = &msg.metadata().data_representation
            && let Some(payload) = simple_payload(msg, params)?
        {
            let alternating = msg.edition() == 2
                && msg
                    .grid_definition()
                    .scanning_mode()
                    .is_some_and(|m| m & 0x10 != 0);
            return Ok(Self::Simple {
                payload,
                params,
                alternating,
            });
        }
        Ok(Self::Grid(projected1::values(msg)?))
    }

    pub(super) fn cell(&self, nx: usize, column: usize, row: usize) -> Result<Option<f32>> {
        match self {
            Self::Grid(data) => cell_value(data, nx, column, row),
            Self::Simple {
                payload,
                params,
                alternating,
            } => {
                ensure!(column < nx, "column outside GRIB grid");
                let column = scan_column(nx, column, row, *alternating);
                let i = row
                    .checked_mul(nx)
                    .and_then(|n| n.checked_add(column))
                    .context("grid offset overflow")?;
                let value = unpack(payload, params, i)?;
                Ok(value.is_finite().then_some(value))
            }
        }
    }
}

fn simple_payload<'a>(
    msg: &'a Message<'_>,
    params: &ScaledPackingParams,
) -> Result<Option<&'a [u8]>> {
    let raw = msg.raw_bytes();
    let (nx, ny) = projected1::shape(msg);
    let count = nx.checked_mul(ny).context("grid dimensions overflow")?;
    let projected = projected1::matches(msg);
    if !projected
        && (msg
            .grid_definition()
            .scanning_mode()
            .is_none_or(|m| m & 0x2f != 0 || (msg.edition() != 2 && m & 0x10 != 0))
            || params.encoded_values != count)
    {
        return Ok(None);
    }
    ensure!(
        count > 0 && params.bits_per_value <= 64,
        "invalid simple-packed field"
    );
    let bits = count
        .checked_mul(usize::from(params.bits_per_value))
        .context("field size overflow")?;
    if msg.edition() == 1 {
        let s = grib1::parse_message_sections(raw)?;
        if s.bitmap.is_some() {
            return Ok(None);
        }
        let bds = &raw[s.data.offset..s.data.offset + s.data.length];
        let data = bds.get(11..).context("truncated GRIB1 data")?;
        ensure!(
            data.len() * 8 == bits + usize::from(bds[3] & 15),
            "GRIB1 payload length does not match grid"
        );
        return Ok(Some(data));
    }
    let Some(payload) = dense_payload(msg)? else {
        return Ok(None);
    };
    ensure!(
        payload.len() >= bits.div_ceil(8),
        "truncated simple-packed field"
    );
    Ok(Some(payload))
}

pub(super) fn dense_payload<'a>(msg: &'a Message<'_>) -> Result<Option<&'a [u8]>> {
    let raw = msg.raw_bytes();
    let fields = sections::index_fields(raw)?;
    let field = fields
        .get(msg.metadata().field_index_in_message)
        .context("missing GRIB2 subfield")?;
    if field.bitmap.is_some() {
        return Ok(None);
    }
    let data = &raw[field.data.offset..field.data.offset + field.data.length];
    let payload = data.get(5..).context("truncated GRIB2 data")?;
    Ok(Some(payload))
}

fn unpack(data: &[u8], p: &ScaledPackingParams, i: usize) -> Result<f32> {
    let bit = i
        .checked_mul(usize::from(p.bits_per_value))
        .context("packed offset overflow")?;
    unpack_at(data, p, bit)
}

pub(super) fn unpack_at(data: &[u8], p: &ScaledPackingParams, bit: usize) -> Result<f32> {
    let width = usize::from(p.bits_per_value);
    if width == 0 {
        return Ok(p.reference_value);
    }
    let value = unsigned(data, bit, width)?;
    let scaled = (f64::from(p.reference_value)
        + value as f64 * 2f64.powi(i32::from(p.binary_scale)))
        * 10f64.powi(-i32::from(p.decimal_scale));
    Ok(scaled as f32)
}

/// Big-endian GRIB integers can cross byte boundaries. Short values in
/// differenced fields are the hot path, often millions in a single read.
#[inline]
pub(super) fn unsigned(data: &[u8], bit: usize, width: usize) -> Result<u64> {
    if width == 0 {
        return Ok(0);
    }
    ensure!(width <= 64, "unsupported packing width");
    let first = bit / 8;
    if width <= 25
        && let Some(word) = data.get(first..first + 4)
    {
        let word = u32::from_be_bytes(word.try_into()?);
        return Ok(u64::from((word << (bit % 8)) >> (32 - width)));
    }
    let needed = (bit % 8 + width).div_ceil(8);
    // Up to nine bytes cover any unaligned 64-bit sample.
    let bytes = data
        .get(first..first + needed)
        .context("truncated packed sample")?;
    let word = bytes.iter().fold(0u128, |v, &b| (v << 8) | u128::from(b));
    let value = (word >> (needed * 8 - bit % 8 - width)) & ((1u128 << width) - 1);
    Ok(value as u64)
}

#[test]
fn sparse_and_full_decoder_agree_at_every_bit_width() {
    let data: Vec<_> = (0..280u32).map(|i| (i * 157 + 83) as u8).collect();
    for bits_per_value in 0..=64 {
        let p = ScaledPackingParams {
            encoded_values: 33,
            reference_value: -5.375,
            binary_scale: -4,
            decimal_scale: 2,
            bits_per_value,
            original_field_type: 0,
        };
        let full = grib_reader::data::unpack_simple(&data, &p, 33).unwrap();
        for (i, &v) in full.iter().enumerate() {
            assert_eq!(
                unpack(&data, &p, i).unwrap(),
                v as f32,
                "width {bits_per_value} cell {i}"
            );
        }
        if bits_per_value > 0 {
            assert!(unpack(&[], &p, 0).is_err())
        }
    }
}
