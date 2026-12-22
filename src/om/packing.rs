//! Bounds-checked decoding for OM v3's compressed offset blocks and weather
//! arrays. All bit positions below are relative to a single short block.
use anyhow::{Context, Result, ensure};

struct Input<'a>(&'a [u8]);

impl<'a> Input<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (data, rest) = self.0.split_at_checked(n).context("truncated OM block")?;
        self.0 = rest;
        Ok(data)
    }

    fn byte(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn little(&mut self, n: usize) -> Result<u64> {
        let mut bytes = [0; 8];
        bytes[..n].copy_from_slice(self.take(n)?);
        Ok(u64::from_le_bytes(bytes))
    }

    // The first absolute value uses a prefix code. The low-order groups of
    // two and four bytes are little-endian, the prefix itself is big-endian.
    fn first(&mut self) -> Result<u64> {
        let h = self.byte()?;
        let n = h.leading_ones() as usize;
        if n == 8 {
            return self.little(8);
        }
        let mut value = (h & (0x7f >> n)) as u64;
        if n == 3 || n == 7 {
            for &b in self.take(n)? {
                value = (value << 8) | u64::from(b);
            }
        } else {
            for len in [1, 2, 4] {
                if n & len != 0 {
                    value = (value << (8 * len)) | self.little(len)?;
                }
            }
        }
        Ok(value)
    }

    fn exception(&mut self) -> Result<u64> {
        let byte = self.byte()? as u64;
        Ok(match byte {
            0..=176 => byte,
            177..=240 => 177 + ((byte - 177) << 8) + self.little(1)?,
            241..=248 => 16561 + ((byte - 241) << 16) + self.little(2)?,
            249..=254 => self.little(byte as usize - 246)?,
            _ => anyhow::bail!("invalid exception prefix"),
        })
    }

    fn unpack(&mut self, values: &mut [u64], width: usize, lane_bits: usize) -> Result<()> {
        if width == 0 {
            values.fill(0);
            return Ok(());
        }
        let bytes = self.take((values.len() * width).div_ceil(8))?;
        // Full SIMD blocks are interleaved in 128-bit rows. Transpose each
        // lane while consuming its packed bitstream. Partial blocks are flat.
        let lanes = 128usize.checked_div(lane_bits).unwrap_or(1);
        let word = if lane_bits == 0 { 1 } else { lane_bits / 8 };
        let mask = u64::MAX >> (64 - width);
        for lane in 0..lanes {
            let mut bits = 0u128;
            let mut available = 0;
            let mut i = lane * word;
            for x in values.iter_mut().skip(lane).step_by(lanes) {
                while available < width {
                    let next = match word {
                        1 => bytes[i] as u128,
                        2 => u16::from_le_bytes(bytes[i..i + 2].try_into()?) as u128,
                        4 => u32::from_le_bytes(bytes[i..i + 4].try_into()?) as u128,
                        _ => unreachable!(),
                    };
                    bits |= next << available;
                    available += word * 8;
                    i += word * lanes;
                }
                *x = bits as u64 & mask;
                bits >>= width;
                available -= width;
            }
        }
        Ok(())
    }

    fn block(&mut self, values: &mut [u64], bits: usize) -> Result<()> {
        let header = self.byte()?;
        let mode = header >> 6;
        let mut width = usize::from(header & 63);
        if bits == 64 && width == 63 && mode != 2 {
            width = 64;
        }
        ensure!(width <= bits, "invalid packed width {width}");
        let lane = if values.len() == 128 && bits != 64 {
            bits
        } else {
            0
        };
        match mode {
            0 => self.unpack(values, width, lane)?,
            1 => {
                let n = self.byte()? as usize;
                ensure!(
                    n <= values.len() && width < bits,
                    "invalid exception count or width"
                );
                self.unpack(values, width, lane)?;
                let raw = self.0.first() == Some(&255);
                if raw {
                    self.byte()?;
                }
                let mut patches = [0u64; 128];
                for hi in &mut patches[..n] {
                    *hi = if raw {
                        self.little(bits / 8)?
                    } else {
                        self.exception()?
                    };
                    ensure!(*hi <= u64::MAX >> (64 - bits + width), "invalid high bits");
                }
                let mut previous = None;
                for (&index, &hi) in self.take(n)?.iter().zip(&patches) {
                    ensure!(previous.is_none_or(|v| index > v), "unordered OM exception");
                    let slot = values
                        .get_mut(index as usize)
                        .context("invalid exception index")?;
                    *slot |= hi << width;
                    previous = Some(index);
                }
            }
            2 => {
                let extra = self.byte()? as usize;
                ensure!(
                    width + extra <= bits && width < bits,
                    "invalid exception width"
                );
                let bitmap = self.take(values.len().div_ceil(8))?;
                let marked = |i: usize| bitmap[i / 8] & (1 << (i % 8)) != 0;
                let n = (0..values.len()).filter(|&i| marked(i)).count();
                let mut high = [0u64; 128];
                self.unpack(&mut high[..n], extra, 0)?;
                self.unpack(values, width, lane)?;
                let mut next = 0;
                for (i, x) in values.iter_mut().enumerate() {
                    if marked(i) {
                        *x |= high[next] << width;
                        next += 1;
                    }
                }
            }
            3 => {
                let mut single = [0];
                self.unpack(&mut single, width, 0)?;
                values.fill(single[0]);
            }
            _ => unreachable!(),
        }
        Ok(())
    }
}

// Index pages have fixed-width padding. Array chunks use their exact size.
pub(super) fn decode(bytes: &[u8], n: usize, bits: usize, index: bool) -> Result<Vec<u64>> {
    ensure!(
        (1..=1_048_576).contains(&n) && matches!(bits, 16 | 32 | 64),
        "unsupported OM chunk shape"
    );
    let mut src = Input(bytes);
    let mask = u64::MAX >> (64 - bits);
    let mut prev = src.first()?;
    ensure!(prev <= mask, "OM initial value out of bounds");
    let mut result = vec![0; n];
    result[0] = prev;
    for group in result[1..].chunks_mut(128) {
        src.block(group, bits)?;
        for x in group {
            if index {
                prev = prev.checked_add(*x).context("OM offset overflow")?;
            } else {
                let delta = (*x >> 1) ^ (0u64.wrapping_sub(*x & 1));
                prev = prev.wrapping_add(delta) & mask;
            }
            *x = prev;
        }
    }
    ensure!(index || src.0.is_empty(), "unconsumed bytes in OM chunk");
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exception_blocks_and_signed_deltas() {
        // low bits [1,0,1,0], high bits on positions 0 and 3
        for data in [
            &[3, 0x41, 2, 5, 1, 3, 0, 3][..],
            &[3, 0x81, 2, 9, 13, 5][..],
        ] {
            assert_eq!(decode(data, 5, 16, false).unwrap(), [3, 1, 1, 0, 3]);
        }
        assert_eq!(decode(&[3, 0xc2, 3], 4, 64, true).unwrap(), [3, 6, 9, 12]);
        assert_eq!(
            decode(&[0xc0, 0xff, 0xff, 1, 1], 2, 16, false).unwrap(),
            [65535, 65534]
        );
    }

    #[test]
    fn malformed_blocks_fail_without_reading_past_input() {
        for bytes in [
            &[][..],
            &[0xff],
            &[0, 33],
            &[0, 0x41, 1, 0, 1, 9],
            &[0, 0x87, 10],
            &[0, 1],
        ] {
            assert!(decode(bytes, 5, 16, false).is_err());
        }
        assert!(decode(&[0], usize::MAX, 16, false).is_err());
    }
}
