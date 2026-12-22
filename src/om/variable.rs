//! OM v3 directory, array geometry, and lookup table navigation.
use super::{
    packing,
    storage::{Object, Span},
};
use anyhow::{Context, Result, ensure};

fn number(data: &[u8], i: usize) -> Result<u64> {
    Ok(u64::from_le_bytes(
        data.get(i..i + 8)
            .context("short OM metadata")?
            .try_into()?,
    ))
}
#[derive(Debug)]
pub(super) struct Array {
    pub kind: u8,
    pub codec: u8,
    pub shape: Vec<usize>,
    tile: Vec<usize>,
    table: Span,
    scale: f32,
    offset: f32,
}

pub(super) struct Variable {
    pub name: String,
    pub array: Option<Array>,
    pub text: Option<String>,
    pub integer: Option<i64>,
    pub children: Vec<Span>,
}

impl Variable {
    pub fn parse(data: &[u8]) -> Result<Self> {
        ensure!(data.len() >= 8, "truncated OM metadata");
        let kind = data[0];
        let codec = data[1];
        let name_len = u16::from_le_bytes(data[2..4].try_into()?) as usize;
        let count = u32::from_le_bytes(data[4..8].try_into()?) as usize;
        ensure!(
            count <= 8192 && name_len <= data.len() - 8,
            "invalid OM directory"
        );
        let (body, name) = data.split_at(data.len() - name_len);
        let name = std::str::from_utf8(name)?.to_owned();
        let base = match kind {
            0..=10 => 8,
            11 => 16,
            12..=22 => 40,
            _ => anyhow::bail!("unknown OM type {kind}"),
        };
        let start = base + count * 16;
        ensure!(start <= body.len(), "truncated OM directory");
        let mut children = Vec::with_capacity(count);
        for k in 0..count {
            let len = number(body, base + k * 8)?;
            let pos = number(body, base + (count + k) * 8)?;
            ensure!((8..=1024 * 1024).contains(&len), "invalid OM child length");
            children.push(Span::new(pos, len));
        }
        let array = if kind >= 12 {
            let axes = usize::try_from(number(body, 24)?)?;
            ensure!(
                (1..=8).contains(&axes) && start + axes * 16 == body.len(),
                "invalid OM rank"
            );
            let dims = |i| -> Result<Vec<usize>> {
                (0..axes)
                    .map(|k| {
                        let value = number(body, i + k * 8)?;
                        ensure!(
                            (1..=i32::MAX as u64).contains(&value),
                            "invalid OM dimension"
                        );
                        Ok(value as usize)
                    })
                    .collect()
            };
            let shape = dims(start)?;
            let tile = dims(start + axes * 8)?;
            let scale = f32::from_le_bytes(body[32..36].try_into()?);
            let offset = f32::from_le_bytes(body[36..40].try_into()?);
            let table = Span::new(number(body, 16)?, number(body, 8)?);
            Some(Array {
                kind,
                codec,
                shape,
                tile,
                scale,
                offset,
                table,
            })
        } else {
            None
        };
        let text = if kind == 11 {
            ensure!(
                number(body, 8)? == (body.len() - start) as u64,
                "invalid text length"
            );
            Some(std::str::from_utf8(&body[start..])?.to_owned())
        } else {
            None
        };
        let integer = if kind == 7 {
            Some(number(body, start)? as i64)
        } else {
            None
        };
        Ok(Self {
            name,
            array,
            text,
            integer,
            children,
        })
    }

    pub async fn root(file: &mut Object<'_>) -> Result<Self> {
        let tail = file.size.checked_sub(24).context("short OM file")?;
        let trailer = file.load(Span::new(tail, 24)).await?;
        ensure!(
            &trailer[..3] == b"OM\x03",
            "expected an OM version 3 trailer"
        );
        let root = Span::new(number(trailer, 8)?, number(trailer, 16)?);
        ensure!(
            (8..=1024 * 1024).contains(&root.len) && root.end()? <= tail,
            "invalid root descriptor"
        );
        Self::parse(file.load(root).await?)
    }

    pub async fn children(&self, file: &mut Object<'_>) -> Result<Vec<Variable>> {
        file.prefetch(&self.children).await?;
        self.children
            .iter()
            .map(|&r| Self::parse(file.slice(r).context("missing OM child")?))
            .collect()
    }
}

#[derive(Debug)]
pub(super) struct Tile {
    pub id: usize,
    pub count: usize,
    pub width: usize,
    pub index: usize,
    total: usize,
}

impl Array {
    // The final chunk of an axis may be shorter. Its actual extent changes
    // both the row stride and the number of values in a compressed block.
    pub fn locate(&self, coords: &[usize]) -> Result<Tile> {
        ensure!(
            coords.len() == self.shape.len(),
            "wrong number of OM indices"
        );
        let mut t = Tile {
            id: 0,
            count: 1,
            width: 0,
            index: 0,
            total: 1,
        };
        for ((&x, &len), &part) in coords.iter().zip(&self.shape).zip(&self.tile) {
            ensure!(x < len, "index {x} outside axis of length {len}");
            let blocks = len.div_ceil(part);
            t.total = t.total.checked_mul(blocks).context("OM grid too large")?;
            t.id = t.id * blocks + x / part;
            t.width = part.min(len - x / part * part);
            t.count = t
                .count
                .checked_mul(t.width)
                .context("OM chunk size overflow")?;
            ensure!(t.count <= 1_048_576, "OM chunk too large");
            t.index = t.index * t.width + x % part;
        }
        Ok(t)
    }

    pub fn last_chunk(&self) -> usize {
        *self.tile.last().unwrap()
    }

    fn pages(&self, size: u64, t: &Tile) -> Result<Span> {
        let entries = t.total.checked_add(1).context("OM offset count overflow")?;
        let pages = entries.div_ceil(64) as u64;
        ensure!(
            self.table.end()? <= size && self.table.len.is_multiple_of(pages),
            "invalid OM offset table"
        );
        let stride = self.table.len / pages;
        ensure!((1..=2048).contains(&stride), "invalid OM offset page size");
        let first = t.id / 64;
        let page_count = 1 + usize::from(t.id % 64 == 63);
        Ok(Span::new(
            self.table.pos + first as u64 * stride,
            stride * page_count as u64,
        ))
    }

    // A point in a forecast with a full-length time chunk has a contiguous
    // run of member tiles. Read their offset pages and compressed data once.
    pub async fn prefetch_members(
        &self,
        file: &mut Object<'_>,
        first: &[usize],
        last: &[usize],
    ) -> Result<()> {
        let a = self.locate(first)?;
        let b = self.locate(last)?;
        if a.id == b.id || self.last_chunk() < *self.shape.last().unwrap() {
            return Ok(());
        }
        let span = |x: Span, y: Span| -> Result<Span> {
            Ok(Span::new(
                x.pos,
                y.end()?.checked_sub(x.pos).context("reversed OM range")?,
            ))
        };
        let pages = span(self.pages(file.size, &a)?, self.pages(file.size, &b)?)?;
        file.load(pages).await?;
        let data = span(self.bounds(file, &a).await?, self.bounds(file, &b).await?)?;
        if data.len > 0 {
            file.load(data).await?;
        }
        Ok(())
    }

    async fn bounds(&self, file: &mut Object<'_>, t: &Tile) -> Result<Span> {
        let span = self.pages(file.size, t)?;
        let entries = t.total + 1;
        let first = t.id / 64;
        let page_count = 1 + usize::from(t.id % 64 == 63);
        let stride = span.len as usize / page_count;
        let raw = file.load(span).await?;
        let mut offsets = Vec::with_capacity(64 * page_count);
        for (i, part) in raw.chunks_exact(stride).enumerate() {
            let n = (entries - (first + i) * 64).min(64);
            offsets.extend(packing::decode(part, n, 64, true).context("OM offset block")?);
        }
        let pos = offsets[t.id % 64];
        let end = offsets[t.id % 64 + 1];
        ensure!(
            pos >= 3 && pos <= end && end <= self.table.pos,
            "invalid OM chunk range"
        );
        Ok(Span::new(pos, end - pos))
    }

    pub async fn time(&self, file: &mut Object<'_>) -> Result<Vec<i64>> {
        ensure!(
            self.kind == 18 && self.codec == 2 && self.shape.len() == 1 && self.shape[0] <= 65536,
            "unsupported OM time array"
        );
        let mut result = vec![];
        for i in (0..self.shape[0]).step_by(self.tile[0]) {
            let tile = self.locate(&[i])?;
            let window = self.bounds(file, &tile).await?;
            let data = packing::decode(file.load(window).await?, tile.count, 64, false)
                .context("OM forecast times")?;
            result.extend(data.into_iter().map(|x| x as i64));
        }
        Ok(result)
    }

    pub async fn values(&self, file: &mut Object<'_>, t: &Tile) -> Result<Vec<Option<f32>>> {
        ensure!(
            self.kind == 20 && matches!(self.codec, 0 | 2 | 3),
            "unsupported OM field type {} or compression {}",
            self.kind,
            self.codec
        );
        ensure!(
            self.scale.is_finite() && self.scale != 0. && self.offset.is_finite(),
            "invalid OM scaling"
        );
        let window = self.bounds(file, t).await?;
        if window.len == 0 {
            return Ok(vec![None; t.count]);
        }
        let bits = if self.codec == 2 { 32 } else { 16 };
        let mut words = packing::decode(file.load(window).await?, t.count, bits, false)
            .with_context(|| format!("OM data chunk {}", t.id))?;
        // Restore the vertical difference predictor after the packed stream.
        for i in t.width..t.count {
            words[i] = words[i].wrapping_add(words[i - t.width]);
        }
        Ok(words
            .into_iter()
            .map(|x| {
                let v = if bits == 16 {
                    let v = x as i16;
                    if v == i16::MAX {
                        return None;
                    }
                    v as f32
                } else {
                    let v = x as i32;
                    if v == i32::MAX {
                        return None;
                    }
                    v as f32
                };
                let y = if self.codec == 3 {
                    10f32.powf(v / self.scale) - 1.
                } else {
                    v / self.scale - self.offset
                };
                y.is_finite().then_some(y)
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn consecutive_member_tiles_share_data_across_offset_pages() {
        // 65 chunks of two values. Chunk 63 straddles the two index pages.
        let mut bytes = b"OM\x03".to_vec();
        for i in 0..65u8 {
            bytes.extend([i, 0xc2, 2]);
        }
        let lut = bytes.len() as u64;
        bytes.extend([3, 0xc2, 3, 0, 0x80, 195, 0xc2, 3]);
        let tmp = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(tmp.path(), &bytes).unwrap();
        let mut file = Object::local(tmp.path()).unwrap();
        let a = Array {
            kind: 20,
            codec: 0,
            shape: vec![1, 1, 65, 2],
            tile: vec![1, 1, 1, 2],
            table: Span::new(lut, 8),
            scale: 1.,
            offset: 0.,
        };
        a.prefetch_members(&mut file, &[0, 0, 61, 0], &[0, 0, 64, 0])
            .await
            .unwrap();
        assert_eq!(
            file.slice(Span::new(3 + 61 * 3, 12)).unwrap(),
            &bytes[186..198]
        );
        assert!(file.slice(Span::new(3, 3)).is_none());
        for i in 61..=64 {
            let tile = a.locate(&[0, 0, i, 0]).unwrap();
            assert_eq!(
                a.values(&mut file, &tile).await.unwrap(),
                [Some(i as f32), Some(i as f32 + 1.)]
            );
        }
    }
    #[test]
    fn edge_tiles_are_compact() {
        let a = Array {
            kind: 20,
            codec: 0,
            shape: vec![3, 8, 5],
            tile: vec![2, 3, 3],
            table: Span::new(0, 0),
            scale: 1.0,
            offset: 0.0,
        };
        let t = a.locate(&[2, 7, 3]).unwrap();
        assert_eq!(
            (t.id, t.total, t.count, t.index, t.width),
            (11, 12, 4, 2, 2)
        );
        assert!(a.locate(&[3, 0, 0]).is_err());
        assert!(Variable::parse(&[20, 0, 0, 0, 0, 0, 0, 0]).is_err());
        assert!(Variable::parse(&[11, 0, 200, 1, 0, 0, 0, 0]).is_err());
    }
}
