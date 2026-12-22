//! Blosc v1 block directory. Offsets are in logical block order, while the
//! payloads can arrive in any physical order. Never infer size from the next ID.
use anyhow::{Context, Result, ensure};
use std::ops::Range;

fn word(bytes: &[u8], at: usize) -> Result<usize> {
    Ok(u32::from_le_bytes(
        bytes
            .get(at..at + 4)
            .context("short Blosc header")?
            .try_into()?,
    ) as usize)
}
pub(super) struct Frame {
    flags: u8,
    width: usize,
    pub size: usize,
    pub block: usize,
    pub total: usize,
    pub directory: usize,
}
impl Frame {
    pub fn parse(b: &[u8], encoded: usize, expected: usize) -> Result<Self> {
        ensure!(
            b.len() >= 16 && matches!(b[0], 1 | 2),
            "invalid Blosc v1 header"
        );
        let (flags, width, size, block, total) = (
            b[2],
            usize::from(b[3]),
            word(b, 4)?,
            word(b, 8)?,
            word(b, 12)?,
        );
        ensure!(
            flags & 0x0c == 0 && width > 0 && (flags & 2 != 0 || flags >> 5 == 1),
            "expected byte-shuffled or plain LZ4 blocks"
        );
        ensure!(
            total == encoded && total >= 16 && size == expected && size > 0,
            "Blosc chunk size mismatch"
        );
        ensure!(
            (1..=8 * 1024 * 1024).contains(&block)
                && block <= size
                && block % width == 0
                && size % width == 0,
            "invalid Blosc block size"
        );
        let directory = if flags & 2 != 0 {
            ensure!(total - 16 == size, "wrong raw chunk length");
            16
        } else {
            let n = size.div_ceil(block);
            ensure!(n <= 262144, "too many Blosc blocks");
            16 + 4 * n
        };
        ensure!(directory <= total, "oversized block directory");
        Ok(Self {
            flags,
            width,
            size,
            block,
            total,
            directory,
        })
    }
    pub fn raw(&self) -> bool {
        self.flags & 2 != 0
    }
    pub fn spans(&self, b: &[u8]) -> Result<Vec<Range<usize>>> {
        ensure!(
            !self.raw() && b.len() >= self.directory,
            "missing Blosc directory"
        );
        let n = self.size.div_ceil(self.block);
        let mut offsets = (0..n)
            .map(|i| Ok((word(b, 16 + i * 4)?, i)))
            .collect::<Result<Vec<_>>>()?;
        offsets.sort_unstable();
        ensure!(offsets[0].0 == self.directory, "invalid first block");
        let mut spans = vec![0..0; n];
        let mut end = self.total;
        for (start, i) in offsets.into_iter().rev() {
            ensure!(
                start < end && end - start <= self.block + 4 * self.width,
                "invalid Blosc block extent"
            );
            spans[i] = start..end;
            end = start;
        }
        Ok(spans)
    }
    pub fn decode(&self, index: usize, mut src: &[u8]) -> Result<Vec<u8>> {
        ensure!(
            index < self.size.div_ceil(self.block),
            "invalid Blosc block number"
        );
        let len = self.block.min(self.size - index * self.block);
        let splits = if self.flags & 16 != 0 || len != self.block {
            1
        } else {
            self.width
        };
        let mut buf = vec![0; len];
        for dst in buf.chunks_exact_mut(len / splits) {
            let n = word(src, 0)?;
            ensure!(n > 0 && n <= src.len() - 4, "invalid LZ4 split");
            let split = &src[4..4 + n];
            src = &src[4 + n..];
            if n == dst.len() {
                dst.copy_from_slice(split);
            } else {
                ensure!(
                    lz4_flex::block::decompress_into(split, dst)? == dst.len(),
                    "truncated LZ4 block"
                );
            }
        }
        ensure!(src.is_empty(), "trailing bytes of compressed block");
        if self.flags & 1 == 0 || self.width == 1 {
            return Ok(buf);
        }
        let elements = len / self.width;
        let mut plain = vec![0; len];
        for (i, dst) in plain.chunks_exact_mut(self.width).enumerate() {
            for (j, byte) in dst.iter_mut().enumerate() {
                *byte = buf[j * elements + i];
            }
        }
        Ok(plain)
    }
}

/// Coordinate chunks are small and fully required for nearest-neighbour lookup.
pub(super) fn unpack(b: &[u8], expected: usize) -> Result<Vec<u8>> {
    let frame = Frame::parse(b, b.len(), expected)?;
    if frame.raw() {
        return Ok(b[16..].to_vec());
    }
    let mut bytes = Vec::with_capacity(expected);
    for (i, r) in frame.spans(b)?.into_iter().enumerate() {
        bytes.extend(frame.decode(i, &b[r])?);
    }
    Ok(bytes)
}

#[test]
fn out_of_order_blocks_and_short_tail() {
    // Two u16 values per full block, byte-shuffled, with an uncompressed tail.
    let mut data = vec![
        2, 1, 33, 2, 6, 0, 0, 0, 4, 0, 0, 0, 42, 0, 0, 0, 30, 0, 0, 0, 24, 0, 0, 0, 2, 0, 0, 0, 5,
        6, 2, 0, 0, 0, 1, 3, 2, 0, 0, 0, 2, 4,
    ];
    assert_eq!(unpack(&data, 6).unwrap(), vec![1, 2, 3, 4, 5, 6]);
    data[16] = 24;
    assert!(unpack(&data, 6).is_err());
    data[16] = 30;
    data[30] = 100;
    assert!(unpack(&data, 6).is_err());
    for n in 0..data.len() {
        assert!(unpack(&data[..n], 6).is_err());
    }
}
