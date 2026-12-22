use super::{
    Array, Client, Point, Transfer,
    blosc::{self, Frame},
};
use anyhow::{Context, Result, ensure};
use futures_util::{StreamExt, TryStreamExt, stream};
use std::{collections::BTreeMap, ops::Range};

pub(super) struct Reader<'a> {
    client: &'a Client,
    pub(super) base: String,
    pub(super) remaining: usize,
    pub transfer: Transfer,
}
type Slots = Vec<(usize, usize)>;

struct Chunk {
    url: String,
    prefix: Vec<u8>,
    total: usize,
    tag: Option<String>,
}

impl Reader<'_> {
    pub fn new(client: &Client, base: String, limit: u64) -> Reader<'_> {
        Reader {
            client,
            base,
            remaining: limit as usize,
            transfer: Transfer::default(),
        }
    }
    pub(super) fn record(&mut self, n: usize) {
        self.remaining -= n;
        self.transfer.bytes += n as u64;
        self.transfer.requests += 1;
    }
    pub async fn whole(&mut self, key: &str, max: usize) -> Result<Vec<u8>> {
        ensure!(self.transfer.requests < 512, "too many requests");
        let data = self
            .client
            .bounded_body(
                &format!("{}/{key}", self.base),
                None,
                max.min(self.remaining),
                "Zarr metadata or coordinate",
            )
            .await?;
        self.record(data.len());
        Ok(data)
    }
    /// Reserve the worst case before issuing requests concurrently. When the
    /// user budget only fits compressed coordinates, keep a running balance.
    pub async fn axes(
        &mut self,
        field: &Array,
        arrays: &BTreeMap<String, Array>,
    ) -> Result<BTreeMap<String, Vec<f64>>> {
        let mut pending = Vec::new();
        let mut bound = 0u64;
        let mut requests = self.transfer.requests;
        for (name, &n) in field.dimensions.iter().zip(&field.shape) {
            let Some(a) = arrays.get(name) else { continue };
            let (_, size) = a.layout()?;
            ensure!(
                a.shape == [n] && n <= 1_000_000 && size <= 8_000_000,
                "unsupported coordinate axis {name}"
            );
            let count = n.div_ceil(a.chunks[0]);
            requests += count;
            let cap = count as u64 * (size + 16) as u64;
            bound += cap;
            pending.push((name, a, cap));
        }
        ensure!(requests <= 512, "too many coordinate chunks");
        let mut axes = BTreeMap::new();
        if bound > self.remaining as u64 {
            for (name, a, _) in pending {
                axes.insert(name.clone(), self.axis(name, a).await?);
            }
        } else {
            let client = self.client;
            let base = &self.base;
            let mut tasks = Vec::with_capacity(pending.len());
            for (name, a, cap) in pending {
                tasks.push(async move {
                    let mut part = Reader::new(client, base.clone(), cap);
                    let values = part.axis(name, a).await?;
                    Ok::<_, anyhow::Error>((name.clone(), values, part.transfer))
                });
            }
            let mut parts = stream::iter(tasks).buffered(4);
            while let Some((name, values, used)) = parts.try_next().await? {
                self.remaining -= used.bytes as usize;
                self.transfer.bytes += used.bytes;
                self.transfer.requests += used.requests;
                axes.insert(name, values);
            }
        }
        Ok(axes)
    }

    pub(super) async fn axis(&mut self, name: &str, array: &Array) -> Result<Vec<f64>> {
        let (width, size) = array.layout()?;
        ensure!(
            array.shape.len() == 1
                && array.dimensions[0] == name
                && array.shape[0] <= 1_000_000
                && size <= 8_000_000,
            "unsupported coordinate axis {name}"
        );
        let n = array.shape[0];
        let mut axis = Vec::with_capacity(n);
        for i in 0..n.div_ceil(array.chunks[0]) {
            let data = self
                .whole(&format!("{name}/{i}"), size + 16)
                .await
                .with_context(|| format!("reading {name}"))?;
            let raw = if array.compressor.is_null() {
                data
            } else {
                blosc::unpack(&data, size)?
            };
            ensure!(raw.len() == size, "coordinate chunk length mismatch");
            for v in raw.chunks_exact(width).take(n - axis.len()) {
                axis.push(
                    array
                        .value(v)?
                        .with_context(|| format!("missing {name} coordinate"))?,
                );
            }
        }
        Ok(axis)
    }
    pub(super) async fn range(
        &mut self,
        url: &str,
        r: Range<usize>,
        initial: bool,
    ) -> Result<(Vec<u8>, usize, Option<String>)> {
        ensure!(self.transfer.requests < 512, "too many ranges");
        ensure!(
            !r.is_empty() && r.len() <= self.remaining,
            "Zarr transfer exceeds --max-bytes"
        );
        let (b, total, tag) = self
            .client
            .read_window(url, r.start as u64, r.end as u64 - 1, initial)
            .await?;
        self.record(b.len());
        self.transfer.field_bytes += b.len() as u64;
        Ok((b, total.try_into()?, tag))
    }
    async fn bytes(&mut self, c: &Chunk, r: Range<usize>) -> Result<Vec<u8>> {
        ensure!(!r.is_empty() && r.end <= c.total, "invalid data extent");
        let mut b = if r.start < c.prefix.len() {
            c.prefix[r.start..r.end.min(c.prefix.len())].to_vec()
        } else {
            vec![]
        };
        if b.len() < r.len() {
            ensure!(c.tag.is_some(), "missing validator on partial chunk");
            let (more, n, tag) = self.range(&c.url, r.start + b.len()..r.end, false).await?;
            ensure!(
                n == c.total && tag == c.tag,
                "object changed during Zarr read"
            );
            b.extend(more);
        }
        Ok(b)
    }

    pub async fn sample(
        &mut self,
        a: &Array,
        name: &str,
        points: &mut [Point],
        width: usize,
        size: usize,
    ) -> Result<()> {
        let mut chunks = BTreeMap::<String, Slots>::new();
        for (i, p) in points.iter().enumerate() {
            let mut flat = 0;
            let mut key = Vec::new();
            for (d, &len) in a.dimensions.iter().zip(&a.chunks) {
                let idx = p.indices[d];
                key.push((idx / len).to_string());
                flat = flat * len + idx % len;
            }
            let key = key.join(a.dimension_separator.as_deref().unwrap_or("."));
            chunks.entry(key).or_default().push((flat * width, i));
        }
        ensure!(
            chunks.len() <= 128,
            "more than 128 field chunks, reduce the selection"
        );
        for (key, slots) in chunks {
            let url = format!("{}/{name}/{key}", self.base);
            let (mut chunk, frame) = if a.compressor.is_null() {
                let (prefix, total, tag) = self.range(&url, 0..width, false).await?;
                ensure!(total == size, "wrong raw chunk size");
                (
                    Chunk {
                        url,
                        prefix,
                        total,
                        tag,
                    },
                    None,
                )
            } else {
                let end = 4096.min(self.remaining).min(size + 16);
                ensure!(end >= 16, "insufficient budget for Blosc header");
                let (prefix, total, tag) = self.range(&url, 0..end, true).await?;
                let frame = Frame::parse(&prefix, total, size)?;
                (
                    Chunk {
                        url,
                        prefix,
                        total,
                        tag,
                    },
                    Some(frame),
                )
            };
            self.transfer.chunks += 1;
            self.transfer.field_object_bytes += chunk.total as u64;
            if let Some(f) = frame.as_ref().filter(|f| !f.raw()) {
                ensure!(f.block % width == 0, "misaligned Blosc block size");
                if f.directory > chunk.prefix.len() {
                    let rest = self.bytes(&chunk, chunk.prefix.len()..f.directory).await?;
                    chunk.prefix.extend(rest);
                }
                let spans = f.spans(&chunk.prefix)?;
                let mut blocks = BTreeMap::<usize, Slots>::new();
                for (offset, i) in slots {
                    blocks
                        .entry(offset / f.block)
                        .or_default()
                        .push((offset % f.block, i));
                }
                let needed: usize = blocks
                    .keys()
                    .map(|&b| {
                        spans[b]
                            .end
                            .saturating_sub(spans[b].start.max(chunk.prefix.len()))
                    })
                    .sum();
                ensure!(
                    needed <= self.remaining,
                    "selected Zarr blocks exceed --max-bytes"
                );
                let requests = blocks
                    .keys()
                    .filter(|&&i| spans[i].end > chunk.prefix.len())
                    .count();
                ensure!(self.transfer.requests + requests <= 512, "too many ranges");
                let client = self.client;
                let c = &chunk;
                let mut parts = stream::iter(blocks)
                    .map(|(block, items)| {
                        let span = spans[block].clone();
                        async move {
                            let mut part = Reader::new(client, String::new(), span.len() as u64);
                            let data = part.bytes(c, span).await?;
                            Ok::<_, anyhow::Error>((block, items, data, part.transfer))
                        }
                    })
                    .buffered(4);
                while let Some((block, items, data, used)) = parts.try_next().await? {
                    self.remaining -= used.bytes as usize;
                    self.transfer.bytes += used.bytes;
                    self.transfer.field_bytes += used.field_bytes;
                    self.transfer.requests += used.requests;
                    let raw = f.decode(block, &data)?;
                    for (offset, i) in items {
                        points[i].value = a.value(&raw[offset..offset + width])?;
                    }
                }
            } else {
                let header = if frame.is_some() { 16 } else { 0 };
                // Many sites can land on one cell. Read duplicates once, and
                // combine adjacent raw elements without paying for gaps.
                let mut sorted = slots;
                sorted.sort_unstable_by_key(|&(offset, _)| offset);
                let mut rest = sorted.as_slice();
                while let Some(&(start, _)) = rest.first() {
                    let mut stop = start + width;
                    let mut n = 1;
                    while n < rest.len() && rest[n].0 <= stop {
                        stop = rest[n].0 + width;
                        n += 1;
                    }
                    let buf = self.bytes(&chunk, start + header..stop + header).await?;
                    for &(offset, i) in &rest[..n] {
                        let at = offset - start;
                        points[i].value = a.value(&buf[at..at + width])?;
                    }
                    rest = &rest[n..];
                }
            }
        }
        Ok(())
    }
}
