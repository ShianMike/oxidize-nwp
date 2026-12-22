//! Read a single GRIB2 field over bounded ranges.
//! Section lengths let us skip unrelated subfields in a physical message.
//! JPEG 2000 needs the field's compressed bytes but only decodes the site window.
use super::{
    Axes, FieldSamples, Location, Metadata, PointValue, Selection, Transfer, complex, grid_name,
    packed::unpack_at, parameter_labels, remote::reserve, timestamp, validate_locations,
};
use crate::{Client, Format, Source, artifact};
use anyhow::{Context, Result, bail, ensure};
use futures_util::{StreamExt, TryStreamExt, stream};
use grib_reader::{
    GridDefinition, ReferenceTime,
    data::DataRepresentation,
    parameter::lookup_parameter,
    product::{Identification, ProductDefinition},
};
use serde::Serialize;
use std::ops::Range;
mod bulletins;
pub use bulletins::{NdfdQuery, NdfdReport};

#[derive(Debug, Serialize)]
pub struct SparseReport {
    pub transfer: Transfer,
    /// One-based field within the selected physical message.
    pub subfield: usize,
    /// One entry, with the same structure as a regular point request.
    pub fields: Vec<FieldSamples>,
}

impl Client {
    /// Sample a single GRIB2 field (templates 5.0, 5.2, 5.3 and 5.40) over validated
    /// HTTP ranges. Spatial differencing requires the prefix through the last site.
    /// Select one unambiguous inventory entry or a physical message and
    /// one-based subfield (1..=128). Never falls back to a full-field transfer.
    pub async fn grib_sparse(
        &self,
        sources: &[Source],
        selection: Selection<'_>,
        subfield: usize,
        locations: &[Location],
        max_bytes: u64,
    ) -> Result<SparseReport> {
        validate_locations(locations)?;
        ensure!(!sources.is_empty(), "missing GRIB source");
        ensure!(
            (1..=134_217_728).contains(&max_bytes),
            "GRIB transfer limit must be 1 to 134217728 bytes"
        );
        ensure!((1..=128).contains(&subfield), "subfield must be 1 to 128");
        match selection {
            Selection::Message(n) => ensure!((1..=128).contains(&n), "message must be 1 to 128"),
            Selection::Fields(s) => {
                ensure!(!s.trim().is_empty(), "empty match pattern");
                ensure!(
                    subfield == 1,
                    "select a physical message to choose a subfield"
                );
            }
        }
        let mut left = max_bytes;
        let mut errors = Vec::new();
        for src in sources {
            let prior = max_bytes - left;
            match Reader::start(self, src, selection, &mut left, prior).await {
                Ok(mut reader) => match reader.sample(subfield, locations).await {
                    Ok(field) => {
                        return Ok(SparseReport {
                            transfer: reader.transfer,
                            subfield,
                            fields: vec![field],
                        });
                    }
                    Err(e) => errors.push(format!("{} - {e:#}", src.name)),
                },
                Err(e) => errors.push(format!("{} - {e:#}", src.name)),
            }
            if left == 0 {
                break;
            }
        }
        bail!("sparse GRIB read failed\n{}", errors.join("\n"))
    }
}

// One lookahead window is enough to parse the short sections preceding each
// data payload. A large Section 2 or a skipped Section 7 costs only its header.
struct Reader<'a> {
    client: &'a Client,
    url: String,
    left: &'a mut u64,
    transfer: Transfer,
    window: Vec<u8>,
    offset: u64,
    next: u64,
    trailer: u64,
    discipline: u8,
}

impl<'a> Reader<'a> {
    async fn start(
        client: &'a Client,
        src: &Source,
        selection: Selection<'_>,
        left: &'a mut u64,
        prior: u64,
    ) -> Result<Self> {
        ensure!(
            matches!(src.format, Format::Grib | Format::Ndfd) && !src.generated,
            "sparse reads require a range-addressable GRIB2 object"
        );
        let mut read = Self {
            client,
            url: client.asset(src).await?,
            left,
            transfer: Transfer::new(src, prior)?,
            window: Vec::new(),
            offset: 0,
            next: 0,
            trailer: u64::MAX,
            discipline: 0,
        };
        if src.format == Format::Ndfd {
            let Selection::Message(n) = selection else {
                bail!("select an NWS bulletin by message number")
            };
            let mut offset = 0;
            for i in 1..=n {
                offset = read.bulletin(offset, i == n).await?.end;
                ensure!(
                    i == n || offset < read.transfer.object_bytes,
                    "no message {n}"
                );
            }
            read.transfer.message = Some(n);
            return Ok(read);
        }
        let mut start = 0;
        let mut advertised = None;
        match selection {
            Selection::Message(n) => {
                ensure!(
                    !src.single_message || n == 1,
                    "this product has one GRIB message"
                );
                read.transfer.message = Some(n);
                for _ in 1..n {
                    let header: [u8; 16] = read.bytes(start, 16, 16).await?.try_into()?;
                    start += artifact::message_size(&header, start, read.transfer.object_bytes)?;
                    ensure!(read.transfer.object_bytes - start >= 20, "no message {n}");
                }
            }
            Selection::Fields(s) => {
                let idx = client.index(src).await?;
                let matches = idx.select(s)?;
                ensure!(
                    matches.len() == 1,
                    "sparse read needs one inventory field, matched {}",
                    matches.len()
                );
                start = matches[0].offset;
                advertised = matches[0].length;
                ensure!(
                    idx.fields.iter().filter(|f| f.offset == start).count() == 1,
                    "shared inventory offset, select a physical message and subfield"
                );
                read.transfer.matched_fields = Some(1);
            }
        }
        let header: [u8; 16] = read
            .bytes(start, 16, advertised.unwrap_or(224).min(224))
            .await?
            .try_into()?;
        let size = read.transfer.object_bytes;
        let len = artifact::message_size(&header, start, size)?;
        ensure!(header[7] == 2, "sparse reads require GRIB2");
        ensure!(
            !src.single_message || len == size,
            "expected one GRIB message"
        );
        ensure!(
            advertised.is_none_or(|n| n == len),
            "inventory length differs from GRIB header"
        );
        read.discipline = header[6];
        read.next = start + 16;
        read.trailer = start + len - 4;
        if let Some(run) = src.expected_run {
            ensure!(len >= 41, "truncated GRIB2 time header");
            artifact::check_run(read.bytes(start, 37, 37).await?, run)?;
        }
        Ok(read)
    }

    async fn bulletin(&mut self, offset: u64, wanted: bool) -> Result<Range<u64>> {
        let n = if offset == 0 {
            crate::ndfd::PREFIX
        } else {
            crate::ndfd::NEXT
        } as u64;
        let header = self
            .bytes(offset, n, if wanted { n + 224 } else { n })
            .await?
            .to_vec();
        let range = crate::ndfd::frame(&header, offset, self.transfer.object_bytes)?;
        self.discipline = header[(range.start - offset) as usize + 6];
        self.next = range.start + 16;
        self.trailer = range.end - 4;
        Ok(range)
    }

    fn cached(&self, start: u64, n: u64) -> Option<Range<usize>> {
        let i = usize::try_from(start.checked_sub(self.offset)?).ok()?;
        let end = i.checked_add(usize::try_from(n).ok()?)?;
        (end <= self.window.len()).then_some(i..end)
    }

    async fn bytes(&mut self, start: u64, n: u64, ahead: u64) -> Result<&[u8]> {
        if let Some(r) = self.cached(start, n) {
            return Ok(&self.window[r]);
        }
        let avail = if self.transfer.requests == 0 {
            u64::MAX
        } else {
            self.transfer.object_bytes
        };
        ensure!(
            n > 0 && n <= avail.saturating_sub(start),
            "truncated GRIB range"
        );
        // A bitmap often starts inside the header window. Keep the prefix
        // already paid for, including when only a partial header is cached.
        let keep = start
            .checked_sub(self.offset)
            .and_then(|d| self.window.len().checked_sub(usize::try_from(d).ok()?))
            .unwrap_or(0);
        let resume = start + keep as u64;
        let want = (n - keep as u64).max(
            ahead
                .saturating_sub(keep as u64)
                .min(*self.left)
                .min(avail - resume),
        );
        reserve(self.left, want)?;
        let (bytes, size, tag) = self
            .client
            .read_window(&self.url, resume, resume + want - 1, true)
            .await?;
        self.transfer.accept(size, tag, bytes.len())?;
        *self.left += want - bytes.len() as u64;
        self.offset = start;
        if keep == 0 {
            self.window = bytes;
        } else {
            self.window.drain(..self.window.len() - keep);
            self.window.extend(bytes);
        }
        self.window
            .get(..n as usize)
            .context("truncated GRIB range")
    }

    async fn section(&mut self) -> Result<(u8, Range<u64>)> {
        let start = self.next;
        ensure!(
            self.trailer - start >= 5,
            "missing subfield or truncated section"
        );
        let h = self.bytes(start, 5, 160).await?;
        let id = h[4];
        let n = u64::from(u32::from_be_bytes(h[..4].try_into()?));
        ensure!(
            (5..=self.trailer - start).contains(&n),
            "invalid section {id} length {n}"
        );
        self.next += n;
        Ok((id, start..self.next))
    }

    async fn expect(&mut self, id: u8) -> Result<Range<u64>> {
        let (actual, r) = self.section().await?;
        ensure!(actual == id, "expected GRIB section {id}, got {actual}");
        Ok(r)
    }

    async fn metadata_bytes(&mut self, r: Range<u64>) -> Result<&[u8]> {
        let n = r.end - r.start;
        ensure!(n <= 65536, "oversized GRIB metadata section");
        self.bytes(r.start, n, n + 128).await
    }

    async fn sample(&mut self, target: usize, sites: &[Location]) -> Result<FieldSamples> {
        let r = self.expect(1).await?;
        let section = self.metadata_bytes(r).await?;
        let seasonal = super::seasonal::issue(section);
        let ident = Identification::parse(section)?;
        let mut grid = None;
        for field in 1..=target {
            let (mut id, mut r) = self.section().await?;
            if id == 2 {
                (id, r) = self.section().await?;
            }
            if id == 3 {
                grid = Some(self.metadata_bytes(r).await?.to_owned());
                (id, r) = self.section().await?;
            }
            ensure!(id == 4 && grid.is_some(), "missing grid or product section");
            let product = r;
            let packing = self.expect(5).await?;
            let bitmap = self.expect(6).await?;
            if field != target {
                self.expect(7).await?;
                continue;
            }
            let grid = GridDefinition::parse(grid.as_deref().context("missing grid")?)?;
            ensure!(
                grid.scanning_mode().is_some_and(|mode| mode & 0x2f == 0),
                "sparse reads require a rectangular row-major grid"
            );
            let count = grid.shape_num_points()?;
            ensure!(
                count > 0 && count == grid.num_points(),
                "invalid GRIB grid size"
            );
            let raw = self.metadata_bytes(product).await?;
            let product = if let Some(issue) = seasonal {
                let mut normalized = raw.to_owned();
                super::seasonal::restore(issue, &mut normalized);
                ProductDefinition::parse(&normalized)?
            } else {
                ProductDefinition::parse(raw)?
            };
            let packing = DataRepresentation::parse(self.metadata_bytes(packing).await?)?;
            let (encoded, extra) = match &packing {
                DataRepresentation::SimplePacking(p) if p.bits_per_value <= 64 => {
                    (p.encoded_values, if p.bits_per_value == 0 { 9 } else { 5 })
                }
                DataRepresentation::ComplexPacking(p) => (p.encoded_values, 5),
                DataRepresentation::Jpeg2000Packing(p) => (p.packing.encoded_values, 5),
                _ => bail!("sparse reads support GRIB2 templates 5.0, 5.2, 5.3 and 5.40"),
            };
            ensure!(encoded <= count, "invalid packed value count");
            let metadata = describe(&grid, &product, &ident, self.discipline, field);
            let mut points = Axes::from_grid(&grid)?.points(sites)?;
            let length = bitmap.end - bitmap.start;
            ensure!(
                (6..=4_194_310).contains(&length),
                "invalid or oversized bitmap"
            );
            let mask = self.bytes(bitmap.start, length, length + extra).await?;
            let indices = packed_indices(
                &points,
                metadata.width,
                count,
                &mask[5..],
                encoded,
                grid.scanning_mode().is_some_and(|mode| mode & 0x10 != 0),
            )?;
            let data = self.expect(7).await?;
            let start = data.start + 5;
            let len = data.end - start;
            match &packing {
                DataRepresentation::SimplePacking(p) => {
                    let width = usize::from(p.bits_per_value);
                    let bits = encoded.checked_mul(width).context("field size overflow")?;
                    ensure!(
                        len == bits.div_ceil(8) as u64,
                        "packed length differs from section 7"
                    );
                    let spans = indices.iter().filter(|_| width > 0).map(|&(_, i)| {
                        let bit = i * width;
                        start + (bit / 8) as u64..start + (bit + width).div_ceil(8) as u64
                    });
                    let bytes = self.fetch(spans).await?;
                    for &(site, i) in &indices {
                        let bit = i * width;
                        let buf = bytes.at(
                            start + (bit / 8) as u64,
                            (bit % 8 + width).div_ceil(8) as u64,
                        )?;
                        let value = unpack_at(buf, p, bit % 8)?;
                        points[site].value = value.is_finite().then_some(value);
                    }
                }
                DataRepresentation::Jpeg2000Packing(p) => {
                    if !indices.is_empty() {
                        let bytes = if len == 0 {
                            &[][..]
                        } else {
                            self.bytes(start, len, len).await?
                        };
                        super::jpeg::sample(bytes, &p.packing, &indices, |site, v| {
                            points[site].value = v
                        })?;
                    }
                }
                DataRepresentation::ComplexPacking(p) => {
                    let layout = complex::Layout::new(p, len, metadata.width, count)?;
                    let n = layout.header_bytes;
                    let header = if n == 0 {
                        &[][..]
                    } else {
                        self.bytes(start, n, n).await?
                    };
                    let plan = layout.plan(header, &indices)?;
                    let base = start + n;
                    let bytes = self.fetch(plan.spans(base)).await?;
                    plan.sample(
                        p,
                        &indices,
                        |site, v| points[site].value = v,
                        |i, size| bytes.at(base + i, size),
                    )?;
                }
                _ => unreachable!(),
            }
            return Ok(FieldSamples { metadata, points });
        }
        bail!("missing GRIB subfield")
    }

    async fn fetch(&mut self, spans: impl IntoIterator<Item = Range<u64>>) -> Result<Blocks<'_>> {
        // Offsets are sorted in scan order, so duplicate sites and neighbours
        // in a row can share a single HTTP range without changing output order.
        let mut ranges: Vec<Range<u64>> = Vec::new();
        let mut want = |r: Range<u64>| {
            if self.cached(r.start, r.end - r.start).is_none() {
                if let Some(last) = ranges.last_mut()
                    && r.start <= last.end.saturating_add(32)
                {
                    last.end = last.end.max(r.end);
                } else {
                    ranges.push(r);
                }
            }
        };
        for span in spans {
            want(span);
        }
        want(self.trailer..self.trailer + 4);
        ensure!(
            ranges.len() <= 129,
            "too many sparse ranges, reduce the number of sites"
        );
        reserve(self.left, ranges.iter().map(|r| r.end - r.start).sum())?;
        let (client, url) = (self.client, &self.url);
        let mut parts = stream::iter(ranges.clone())
            .map(|r| async move { client.read_window(url, r.start, r.end - 1, false).await })
            .buffered(4);
        let mut payloads = Vec::new();
        while let Some((bytes, size, tag)) = parts.try_next().await? {
            self.transfer.accept(size, tag, bytes.len())?;
            payloads.push(bytes);
        }
        let bytes = Blocks {
            ranges,
            payloads,
            offset: self.offset,
            window: &self.window,
        };
        ensure!(
            bytes.at(self.trailer, 4)? == b"7777",
            "missing GRIB terminator"
        );
        Ok(bytes)
    }
}

struct Blocks<'a> {
    ranges: Vec<Range<u64>>,
    payloads: Vec<Vec<u8>>,
    offset: u64,
    window: &'a [u8],
}

impl Blocks<'_> {
    fn at(&self, pos: u64, n: u64) -> Result<&[u8]> {
        if n == 0 {
            return Ok(&[]);
        }
        if let Some(i) = pos.checked_sub(self.offset)
            && i <= self.window.len() as u64
            && n <= self.window.len() as u64 - i
        {
            return Ok(&self.window[i as usize..(i + n) as usize]);
        }
        let i = self.ranges.partition_point(|r| r.end <= pos);
        let r = self.ranges.get(i).context("missing GRIB range")?;
        ensure!(r.start <= pos && n <= r.end - pos, "truncated GRIB range");
        let j = (pos - r.start) as usize;
        self.payloads[i]
            .get(j..j + n as usize)
            .context("short GRIB range")
    }
}

/// Rank set bits up to each requested cell in a single pass. Unset cells
/// stay null. Check the bitmap count, including the tail after the last site.
pub(super) async fn bulletin_message(
    client: &Client,
    src: &Source,
    left: &mut u64,
    prior: u64,
    n: usize,
) -> Result<(Transfer, Vec<u8>)> {
    let mut reader = Reader::start(client, src, Selection::Message(n), left, prior).await?;
    let start = reader.next - 16;
    let length = reader.trailer + 4 - start;
    let body = reader.bytes(start, length, 0).await?.to_vec();
    Ok((reader.transfer, body))
}

fn packed_indices(
    points: &[PointValue],
    nx: usize,
    count: usize,
    mask: &[u8],
    encoded_values: usize,
    alternating_rows: bool,
) -> Result<Vec<(usize, usize)>> {
    let bitmap = match mask {
        [255] => None,
        [0, bytes @ ..] if bytes.len() == count.div_ceil(8) => Some(bytes),
        _ => bail!("unsupported or malformed GRIB bitmap"),
    };
    let mut cells: Vec<_> = points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let x = super::packed::scan_column(nx, p.column, p.row, alternating_rows);
            (p.row * nx + x, i)
        })
        .collect();
    cells.sort_unstable();
    let (mut byte, mut rank) = (0usize, 0usize);
    let mut offsets = Vec::with_capacity(cells.len());
    for (cell, site) in cells {
        ensure!(cell < count, "cell outside GRIB grid");
        let index = if let Some(mask) = bitmap {
            let target = cell / 8;
            while byte < target {
                rank += mask[byte].count_ones() as usize;
                byte += 1;
            }
            let bit = 0x80_u8 >> (cell % 8);
            if mask[target] & bit == 0 {
                continue;
            }
            rank + (mask[target] & !(bit | (bit - 1))).count_ones() as usize
        } else {
            cell
        };
        offsets.push((site, index));
    }
    let encoded = if let Some(mask) = bitmap {
        if !count.is_multiple_of(8) {
            ensure!(
                mask[count / 8] << (count % 8) == 0,
                "nonzero bitmap padding"
            );
        }
        rank + mask[byte..]
            .iter()
            .map(|b| b.count_ones() as usize)
            .sum::<usize>()
    } else {
        count
    };
    ensure!(
        encoded == encoded_values,
        "bitmap and encoded value count differ"
    );
    Ok(offsets)
}

fn describe(
    grid: &GridDefinition,
    p: &ProductDefinition,
    id: &Identification,
    discipline: u8,
    field: usize,
) -> Metadata {
    let parameter = lookup_parameter(
        discipline,
        p.parameter_category,
        p.parameter_number,
        id.center_id,
        id.subcenter_id,
        id.local_table_version,
    );
    let (variable, description) = parameter_labels(id.center_id, &parameter);
    let reference = ReferenceTime {
        year: id.reference_year,
        month: id.reference_month,
        day: id.reference_day,
        hour: id.reference_hour,
        minute: id.reference_minute,
        second: id.reference_second,
    };
    let valid = p.end_of_overall_time_interval().or_else(|| {
        reference.checked_add_forecast_time(p.forecast_time_unit()?, p.forecast_time()?.into())
    });
    let (width, height) = grid.shape();
    Metadata {
        field,
        edition: 2,
        center: id.center_id,
        discipline: Some(discipline),
        category: Some(p.parameter_category),
        parameter_number: p.parameter_number,
        table_version: parameter.table_version,
        probability: super::probability(p),
        variable,
        description,
        level_type: p.first_surface().map(|s| s.surface_type),
        level: p.first_surface().and_then(|s| s.scaled_value_f64()),
        reference_time: timestamp(&reference),
        valid_time: valid.as_ref().map(timestamp),
        width,
        height,
        grid: grid_name(grid, false).into(),
    }
}
