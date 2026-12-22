//! NetCDF's random-access reader is synchronous. Run it on a blocking worker
//! and send range requests through the same bounded async client as GRIB.
use super::{Report, Selection, inspect, open_options};
use crate::{Client, Format, Source};
use anyhow::{Context, Result, ensure};
use netcdf_reader::{NcFile, RangeRequestStorage};
use serde::Serialize;
use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};

const PAGE: u64 = 128 * 1024;

// For a single cell across a long time or level axis the classic reader
// requests one contiguous numeric value per plane. Prefetch those byte
// ranges concurrently. Decoding, fill values and scale/offset stay with
// netcdf-reader. Dense or irregular selections keep the normal page cache.
type Warm<'a> = dyn Fn(&NcFile, &netcdf_reader::NcVariable, &[super::Axis]) -> Result<()> + 'a;

type Project<'a> = dyn Fn(&super::NcVariable, &[super::Axis]) -> Result<ndarray::ArrayD<f64>> + 'a;

pub(super) enum Access<'a> {
    Hdf(&'a netcdf_reader::DynStorage, Option<&'a Project<'a>>),
    Classic(&'a Warm<'a>),
}

fn strided(
    nc: &NcFile,
    var: &netcdf_reader::NcVariable,
    axes: &[super::Axis],
) -> Result<Vec<(u64, u64)>> {
    let mut active = axes.iter().enumerate().filter(|(_, a)| a.first != a.last);
    let Some((axis, selected)) = active.next() else {
        return Ok(vec![]);
    };
    let count = selected.last - selected.first + 1;
    if count > 512
        || active.next().is_some()
        || matches!(
            var.dtype,
            netcdf_reader::NcType::String | netcdf_reader::NcType::Char
        )
    {
        return Ok(vec![]);
    }
    let width = var.dtype.size()? as u64;
    let mut stride = width;
    let mut delta = 0;
    let mut start = var.data_offset;
    for (i, (a, d)) in axes.iter().zip(&var.dimensions).enumerate().rev() {
        if i == 0 && var.is_record_var {
            stride = netcdf_reader::classic::data::compute_record_stride(nc.variables()?)?;
        }
        if i == axis {
            delta = stride;
        }
        start = a
            .first
            .checked_mul(stride)
            .and_then(|x| start.checked_add(x))
            .context("invalid NetCDF data offset")?;
        if i != 0 {
            stride = stride
                .checked_mul(d.size)
                .context("invalid NetCDF stride")?;
        }
    }
    if delta < PAGE || width == 0 || width > 8 {
        return Ok(vec![]);
    }
    (0..count)
        .map(|i| {
            let pos = i
                .checked_mul(delta)
                .and_then(|x| start.checked_add(x))
                .context("invalid NetCDF stride offset")?;
            Ok((
                pos,
                pos.checked_add(width - 1).context("invalid NetCDF range")?,
            ))
        })
        .collect()
}

async fn preload(
    client: &Client,
    url: &str,
    cache: &Mutex<Cache>,
    mut spans: Vec<(u64, u64)>,
) -> Result<()> {
    use futures_util::{StreamExt, TryStreamExt, stream};
    let (total, tag) = {
        let c = cache.lock().unwrap();
        spans.retain(|&(lo, hi)| {
            let base = lo - lo % c.page;
            !(c.pages.contains_key(&base) && hi - lo <= (c.page - 1) - (lo - base)
                || c.cells
                    .get(&lo)
                    .is_some_and(|v| v.len() as u64 == hi - lo + 1))
        });
        if spans.is_empty() {
            return Ok(());
        }
        ensure!(
            c.transfer.validator.is_some(),
            "server did not supply an ETag or Last-Modified for range consistency"
        );
        ensure!(
            spans.iter().all(|&(_, hi)| hi < c.transfer.object_bytes),
            "range exceeds NetCDF object"
        );
        let bytes = spans.iter().map(|&(a, b)| b - a + 1).sum::<u64>();
        ensure!(
            bytes <= c.limit - c.transfer.bytes,
            "NetCDF query exceeds {} bytes, narrow the selection or raise --max-bytes",
            c.limit
        );
        (c.transfer.object_bytes, c.transfer.validator.clone())
    };
    let mut results = stream::iter(spans)
        .map(|(a, b)| async move {
            let (bytes, size, version) = client.read_window(url, a, b, false).await?;
            ensure!(
                bytes.len() as u64 == b - a + 1,
                "unexpected NetCDF range length"
            );
            Ok::<_, anyhow::Error>((a, bytes, size, version))
        })
        .buffer_unordered(8);
    let mut blocks = Vec::new();
    while let Some((offset, bytes, size, version)) = results.try_next().await? {
        ensure!(
            size == total && version == tag,
            "remote NetCDF object changed during read"
        );
        blocks.push((offset, bytes));
    }
    let mut c = cache.lock().unwrap();
    // One synchronous reader owns this cache. No other read advances the
    // byte budget between preparing a slice and installing the results.
    for (offset, bytes) in blocks {
        c.transfer.bytes += bytes.len() as u64;
        c.transfer.requests += 1;
        c.cells.insert(offset, bytes);
    }
    Ok(())
}

// Sparse HDF5 chunk indexes can touch hundreds of distant metadata pages
// for a single point. Keep the initial header read and shrink later pages.
const HDF_PAGE: u64 = 16 * 1024;
const CACHE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_RANGE: u64 = 8 * 1024 * 1024;

/// Data received during a single random-access read. Excludes HTTP headers,
/// connection setup and any separate probes made while finding the latest run.
#[derive(Clone, Debug, Serialize)]
pub struct Transfer {
    pub source: String,
    /// Query, fragment and credentials are removed.
    pub url: String,
    pub object_bytes: u64,
    pub bytes: u64,
    pub requests: u64,
    /// Number of DAP2 data responses included in the total requests.
    #[serde(skip_serializing_if = "is_zero")]
    pub subset_requests: u64,
    pub validator: Option<String>,
}

fn is_zero(count: &u64) -> bool {
    *count == 0
}

// Compact metadata lookups reuse pages. A large compressed chunk is fetched
// in contiguous spans instead of one HTTP round trip per page.
struct Cache {
    pages: BTreeMap<u64, Vec<u8>>,
    cells: BTreeMap<u64, Vec<u8>>,
    order: VecDeque<u64>,
    page: u64,
    limit: u64,
    transfer: Transfer,
}

impl Cache {
    fn insert(&mut self, start: u64, bytes: Vec<u8>) {
        if self.pages.len() as u64 == CACHE_BYTES / self.page {
            let oldest = self.order.pop_front().unwrap();
            self.pages.remove(&oldest);
        }
        self.order.push_back(start);
        self.pages.insert(start, bytes);
    }

    fn read(
        &mut self,
        start: u64,
        len: usize,
        mut fetch: impl FnMut(u64, u64) -> Result<(Vec<u8>, u64, Option<String>)>,
    ) -> Result<Vec<u8>> {
        let stop = start
            .checked_add(len as u64)
            .context("range size overflow")?;
        let total = self.transfer.object_bytes;
        ensure!(stop <= total, "range exceeds NetCDF object");
        ensure!(len <= 128 * 1024 * 1024, "NetCDF read exceeds 128 MiB");
        ensure!(
            len as u64 <= self.limit,
            "NetCDF read exceeds byte limit of {}",
            self.limit
        );
        if let Some(bytes) = self.cells.get(&start)
            && bytes.len() == len
        {
            return Ok(bytes.clone());
        }
        let mut out = Vec::with_capacity(len);
        let mut pos = start;
        while pos < stop {
            let base = pos - pos % self.page;
            if let Some(page) = self.pages.get(&base) {
                let offset = (pos - base) as usize;
                let n = (page.len() - offset).min(len - out.len());
                out.extend_from_slice(&page[offset..offset + n]);
                pos += n as u64;
                continue;
            }
            ensure!(
                self.transfer.validator.is_some(),
                "server did not supply an ETag or Last-Modified for range consistency"
            );
            let mut end = base;
            while end < stop && end - base < MAX_RANGE && !self.pages.contains_key(&end) {
                end = end.saturating_add(self.page).min(total);
            }
            ensure!(
                end - base <= self.limit - self.transfer.bytes,
                "NetCDF query exceeds {} bytes, narrow the selection or raise --max-bytes",
                self.limit
            );
            let (bytes, size, tag) = fetch(base, end - 1)?;
            ensure!(
                size == total && tag == self.transfer.validator,
                "remote NetCDF object changed during read"
            );
            ensure!(
                bytes.len() as u64 == end - base,
                "unexpected NetCDF range length"
            );
            self.transfer.bytes += end - base;
            self.transfer.requests += 1;
            for (i, chunk) in bytes.chunks(self.page as usize).enumerate() {
                self.insert(base + i as u64 * self.page, chunk.to_vec());
            }
        }
        Ok(out)
    }
}

impl Client {
    /// Pick a direct NetCDF mirror. When several names are possible, probe
    /// the headers for range support before spending the slice budget.
    pub async fn netcdf_source(&self, sources: Vec<Source>) -> Result<Source> {
        ensure!(!sources.is_empty(), "no source");
        ensure!(
            sources.iter().all(|s| matches!(
                s.format,
                Format::Netcdf | Format::GzipNetcdf | Format::ZipNetcdf
            ) && s.stac.is_none()),
            "expected a direct NetCDF product"
        );
        if sources.len() == 1 {
            return sources.into_iter().next().context("no source");
        }
        let mut errors = Vec::new();
        for source in sources {
            match self.probe(&source).await {
                Ok(found) if found.ranges => return Ok(source),
                Ok(_) => errors.push(format!("{} ignored range", source.name)),
                Err(e) => errors.push(format!("{} - {e:#}", source.name)),
            }
        }
        anyhow::bail!("no available NetCDF source\n{}", errors.join("\n"))
    }

    /// Inspect an HTTP range-addressable NetCDF object or a server-generated grid.
    /// The server must return a stable ETag or Last-Modified value for reads
    /// spanning more than one range. Generated grids use a bounded body.
    /// Small GDEX IFS and MET Nordic arrays use DAP2 between file version checks.
    /// ZIP sources contain one NetCDF member up to 64 MiB expanded.
    /// Gzip sources must contain one classic file up to 128 MiB expanded.
    /// The byte limit counts compressed ranges, including the size footer.
    pub async fn netcdf(
        &self,
        source: &Source,
        selection: Option<&Selection>,
        max_bytes: u64,
    ) -> Result<Report> {
        let selection = selection.cloned();
        let (mut report, transfer) = self
            .with_netcdf(source, max_bytes, move |nc, storage| {
                inspect(nc, selection.as_ref(), storage)
            })
            .await?;
        report.transfer = Some(transfer);
        Ok(report)
    }

    /// Sample one field at multiple sites with one open object, shared
    /// coordinate arrays, page cache, version check and aggregate byte limit.
    pub async fn netcdf_points(
        &self,
        source: &Source,
        selection: &Selection,
        sites: &[crate::Location],
        max_bytes: u64,
    ) -> Result<super::PointReport> {
        super::validate_sites(selection, sites)?;
        let selection = selection.clone();
        let sites = sites.to_vec();
        let (mut report, transfer) = self
            .with_netcdf(source, max_bytes, move |nc, storage| {
                super::inspect_points(nc, &selection, &sites, storage)
            })
            .await?;
        report.transfer = Some(transfer);
        Ok(report)
    }

    async fn with_netcdf<T: Send + 'static>(
        &self,
        source: &Source,
        max_bytes: u64,
        read: impl FnOnce(&NcFile, Option<&Access<'_>>) -> Result<T> + Send + 'static,
    ) -> Result<(T, Transfer)> {
        if source.format == Format::ZipNetcdf {
            let z = self.zip_payload(source, max_bytes).await?;
            let transfer = Transfer {
                source: source.name.clone(),
                url: crate::client::redact(&source.url)?,
                object_bytes: z.object_bytes,
                bytes: z.bytes,
                requests: z.requests as u64,
                subset_requests: 0,
                validator: z.validator,
            };
            return tokio::task::spawn_blocking(move || {
                let nc = NcFile::from_bytes_with_options(&z.data, open_options())?;
                Ok((read(&nc, None)?, transfer))
            })
            .await?;
        }
        if source.format == Format::GzipNetcdf && source.stac.is_none() && !source.generated {
            return super::gzip::read(self, source, max_bytes, move |nc| read(nc, None)).await;
        }
        ensure!(
            source.format == Format::Netcdf && source.stac.is_none(),
            "expected a direct NetCDF source"
        );
        ensure!(
            max_bytes >= 8,
            "NetCDF byte limit must allow at least 8 bytes"
        );
        if source.generated {
            let body = self
                .bounded_body(
                    &source.url,
                    None,
                    max_bytes.min(134_217_728) as usize,
                    "generated NetCDF response",
                )
                .await?;
            let size = body.len() as u64;
            let transfer = Transfer {
                source: source.name.clone(),
                url: crate::client::redact(&source.url)?,
                object_bytes: size,
                bytes: size,
                requests: 1,
                subset_requests: 0,
                validator: None,
            };
            return tokio::task::spawn_blocking(move || {
                let nc = NcFile::from_bytes_with_options(&body, open_options())?;
                Ok((read(&nc, None)?, transfer))
            })
            .await?;
        }
        let page = PAGE.min(max_bytes);
        let url = source.url.clone();
        let (head, total, validator) = self.read_window(&url, 0, page - 1, true).await?;
        ensure!(
            crate::artifact::matches_format(&head, Format::Netcdf),
            "unexpected NetCDF signature"
        );
        let hdf = head.starts_with(b"\x89HDF");
        let page = if page == PAGE && hdf { HDF_PAGE } else { page };
        let client = self.clone();
        let runtime = tokio::runtime::Handle::current();
        let transfer = Transfer {
            source: source.name.clone(),
            url: crate::client::redact(&url)?,
            object_bytes: total,
            bytes: head.len() as u64,
            requests: 1,
            subset_requests: 0,
            validator,
        };
        tokio::task::spawn_blocking(move || {
            let mut cache = Cache {
                pages: BTreeMap::new(),
                cells: BTreeMap::new(),
                order: VecDeque::new(),
                page,
                limit: max_bytes,
                transfer,
            };
            for (i, chunk) in head.chunks(page as usize).enumerate() {
                cache.insert(i as u64 * page, chunk.to_vec());
            }
            let shared = Arc::new(Mutex::new(cache));
            let reader = shared.clone();
            let range_client = client.clone();
            let range_url = url.clone();
            let blocking = runtime.clone();
            let storage = RangeRequestStorage::new(total, move |start, len| {
                let data = reader.lock().unwrap().read(start, len, |first, last| {
                    blocking.block_on(range_client.read_window(&range_url, first, last, false))
                });
                Ok(data.map_err(|e| std::io::Error::other(format!("{e:#}")))?)
            });
            let storage: netcdf_reader::DynStorage = Arc::new(storage);
            let nc = NcFile::from_storage_with_options(storage.clone(), open_options())?;
            let warm = |file: &NcFile, var: &netcdf_reader::NcVariable, axes: &[super::Axis]| {
                let spans = strided(file, var, axes)?;
                if !spans.is_empty() {
                    runtime.block_on(preload(&client, &url, &shared, spans))?;
                }
                Ok(())
            };
            let path = super::dap::dataset(&url);
            let subsets = std::cell::RefCell::new(BTreeMap::<String, ndarray::ArrayD<f64>>::new());
            let project = |var: &super::NcVariable, axes: &[super::Axis]| {
                let q =
                    super::dap::Projection::new(path.context("no DAP2 dataset")?, &var.name, axes)?;
                if let Some(values) = subsets.borrow().get(&q.url) {
                    return Ok(values.clone());
                }
                // Reserve one byte to recheck the file version after all
                // generated subsets. These responses have no file validator.
                let limit = {
                    let cache = shared.lock().unwrap();
                    ensure!(
                        cache.transfer.validator.is_some(),
                        "missing NetCDF object validator"
                    );
                    (cache.limit - cache.transfer.bytes)
                        .saturating_sub(1)
                        .min(q.max_bytes() as u64)
                };
                let body = runtime.block_on(client.bounded_body(
                    &q.url,
                    None,
                    limit as usize,
                    "OPeNDAP subset",
                ))?;
                let values = q.values(var, &body)?;
                let mut cache = shared.lock().unwrap();
                cache.transfer.requests += 1;
                cache.transfer.subset_requests += 1;
                cache.transfer.bytes += body.len() as u64;
                subsets.borrow_mut().insert(q.url, values.clone());
                Ok(values)
            };
            let access = if hdf {
                Access::Hdf(&storage, path.map(|_| &project as &Project<'_>))
            } else {
                Access::Classic(&warm)
            };
            let report = read(&nc, Some(&access))?;
            let mut transfer = shared.lock().unwrap().transfer.clone();
            if transfer.subset_requests > 0 {
                ensure!(
                    transfer.bytes < max_bytes,
                    "file version check exceeds transfer limit"
                );
                let (byte, length, version) =
                    runtime.block_on(client.read_window(&url, 0, 0, false))?;
                ensure!(
                    length == transfer.object_bytes
                        && version == transfer.validator
                        && byte.len() == 1,
                    "NetCDF object changed during subset read"
                );
                transfer.requests += 1;
                transfer.bytes += 1;
            }
            Ok((report, transfer))
        })
        .await?
    }
}
