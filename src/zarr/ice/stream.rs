//! Decode a prefix of each Zstandard frame. Retain only requested f32 cells.
//! Keep one decoder alive across validator-checked ranges of the same object.
use super::{Array, Reader};
use anyhow::{Context, Result, ensure};
use std::{io::Read, ops::Range};
use zstd::stream::raw::{DParameter, Decoder, Operation};

pub(super) fn unpack(data: &[u8], max: usize) -> Result<Vec<u8>> {
    let mut decoder = zstd::stream::read::Decoder::with_buffer(data)?.single_frame();
    decoder.window_log_max(24)?;
    let mut out = Vec::new();
    decoder
        .by_ref()
        .take(max as u64 + 1)
        .read_to_end(&mut out)?;
    ensure!(
        out.len() <= max && decoder.finish().is_empty(),
        "invalid or oversized Zstandard payload"
    );
    Ok(out)
}

const BLOCK: usize = 128 * 1024;

pub(super) async fn sample(
    r: &mut Reader<'_>,
    url: &str,
    span: Range<usize>,
    size: usize,
    a: &Array,
    mut slots: &[(usize, usize)],
    out: &mut [Option<f64>],
) -> Result<()> {
    let end = slots.last().context("no seasonal cells")?.0 + 4;
    ensure!(end <= size, "seasonal cell outside chunk");
    let mut z = Decoder::new()?;
    z.set_parameter(DParameter::WindowLogMax(24))?;
    let mut buf = vec![0; BLOCK + 4];
    let (mut used, mut decoded, mut carry) = (0, 0, 0);
    let mut validator = None;
    // One block of lookahead normally finishes a point in the first range.
    // Later ranges grow to amortize latency for long leads and large members.
    let mut window = usize::try_from((end as u64 * span.len() as u64) / size as u64)?
        .saturating_add(BLOCK)
        .min(4 << 20);
    while used < span.len() {
        let n = window.min(r.remaining).min(span.len() - used);
        ensure!(n > 0, "seasonal chunk exceeds --max-bytes");
        let start = span.start + used;
        let (bytes, total, tag) = r.range(url, start..start + n, false).await?;
        ensure!(
            total >= span.end && bytes.len() == n,
            "truncated seasonal chunk"
        );
        if used == 0 {
            ensure!(
                n >= 6
                    && bytes[4] & 4 == 0
                    && zstd::zstd_safe::get_frame_content_size(&bytes)
                        .ok()
                        .flatten()
                        == Some(size as u64),
                "unexpected seasonal frame size, checksum or truncated header"
            );
            validator = tag.map(|t| (total, t));
        } else {
            ensure!(
                validator.is_some() && validator == tag.map(|t| (total, t)),
                "seasonal chunk changed during read"
            );
        }
        used += n;
        let mut src = bytes.as_slice();
        loop {
            let status = z.run_on_buffers(src, &mut buf[carry..carry + BLOCK])?;
            src = &src[status.bytes_read..];
            let n = carry + status.bytes_written;
            ensure!(
                decoded + n <= size,
                "seasonal output exceeds expected shape"
            );
            let whole = n - n % 4;
            while let Some(&(offset, i)) = slots.first() {
                if offset >= decoded + whole {
                    break;
                }
                let j = offset - decoded;
                out[i] = a.value(&buf[j..j + 4])?;
                slots = &slots[1..];
            }
            decoded += whole;
            carry = n - whole;
            buf.copy_within(whole..n, 0);
            if status.remaining == 0 {
                ensure!(
                    decoded == size
                        && carry == 0
                        && used == span.len()
                        && src.is_empty()
                        && slots.is_empty(),
                    "seasonal frame length mismatch"
                );
                return Ok(());
            }
            if slots.is_empty() && used < span.len() {
                return Ok(());
            }
            if src.is_empty() && status.bytes_written < BLOCK {
                break;
            }
            ensure!(
                status.bytes_written + status.bytes_read > 0,
                "stalled Zstandard stream"
            );
        }
        ensure!(validator.is_some(), "seasonal chunk needs a validator");
        window = (window * 2).min(4 << 20);
    }
    anyhow::bail!("truncated seasonal frame")
}
