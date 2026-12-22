//! Forward inflation for single-member gzip streams containing classic NetCDF.
//! A small suffix read supplies the uncompressed length. Retain the decoded
//! prefix so backward seeks never repeat a request or restart decompression.
use super::{Transfer, open_options};
use crate::{Client, Source};
use anyhow::{Result, ensure};
use flate2::read::GzDecoder;
use netcdf_reader::{NcFile, RangeRequestStorage};
use std::{
    io::{self, Cursor, Read},
    sync::{Arc, Mutex},
};

const HEAD: u64 = 64 * 1024;
const MAX_EXPANDED: u64 = 128 * 1024 * 1024;

struct Compressed {
    client: Client,
    runtime: tokio::runtime::Handle,
    url: String,
    limit: u64,
    transfer: Transfer,
    page: Cursor<Vec<u8>>,
    tail: Vec<u8>,
    next: u64,
}
impl Compressed {
    fn advance(&mut self) -> Result<()> {
        let t = &mut self.transfer;
        // The suffix has already been charged to the transfer budget.
        let offset = t.bytes - self.tail.len() as u64;
        if t.bytes == t.object_bytes {
            self.page = Cursor::new(std::mem::take(&mut self.tail));
            return Ok(());
        }
        let size = self
            .next
            .min(t.object_bytes - t.bytes)
            .min(self.limit - t.bytes);
        ensure!(
            size > 0,
            "gzip NetCDF exceeds {} byte transfer limit",
            self.limit
        );
        let (bytes, total, tag) = self.runtime.block_on(self.client.read_window(
            &self.url,
            offset,
            offset + size - 1,
            false,
        ))?;
        ensure!(
            total == t.object_bytes && tag == t.validator,
            "gzip NetCDF object changed"
        );
        self.next = (self.next * 2).min(2 * 1024 * 1024);
        t.bytes += size;
        t.requests += 1;
        self.page = Cursor::new(bytes);
        Ok(())
    }
}
impl Read for Compressed {
    fn read(&mut self, dst: &mut [u8]) -> io::Result<usize> {
        if !dst.is_empty() && self.page.position() == self.page.get_ref().len() as u64 {
            self.advance().map_err(io::Error::other)?;
        }
        self.page.read(dst)
    }
}

struct Prefix<R: Read> {
    decoder: GzDecoder<R>,
    size: usize,
    data: Vec<u8>,
}
impl<R: Read> Prefix<R> {
    fn range(&mut self, start: u64, len: usize) -> io::Result<Vec<u8>> {
        let start = usize::try_from(start).map_err(io::Error::other)?;
        let end = start
            .checked_add(len)
            .filter(|&n| n <= self.size)
            .ok_or_else(|| io::Error::other("read outside gzip NetCDF"))?;
        if end > self.data.len() {
            let n = end - self.data.len();
            let count = self
                .decoder
                .by_ref()
                .take(n as u64)
                .read_to_end(&mut self.data)?;
            if count != n {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "short gzip NetCDF",
                ));
            }
            // Reaching the declared end must also check the CRC and length.
            if end == self.size && self.decoder.read(&mut [0])? != 0 {
                return Err(io::Error::other("incorrect gzip length"));
            }
        }
        Ok(self.data[start..end].to_vec())
    }
}

pub(super) async fn read<T: Send + 'static>(
    client: &Client,
    source: &Source,
    limit: u64,
    inspect: impl FnOnce(&NcFile) -> Result<T> + Send + 'static,
) -> Result<(T, Transfer)> {
    ensure!(limit >= 32, "gzip NetCDF needs at least 32 bytes");
    let (head, total, tag) = client
        .read_window(&source.url, 0, HEAD.min(limit - 4) - 1, true)
        .await?;
    ensure!(
        total >= 18 && head.starts_with(b"\x1f\x8b"),
        "expected gzip NetCDF"
    );
    let offset = head.len() as u64;
    let tail = if offset < total {
        ensure!(tag.is_some(), "missing gzip range validator");
        let (b, n, id) = client
            .read_window(&source.url, offset.max(total - 4), total - 1, false)
            .await?;
        ensure!(total == n && tag == id, "gzip NetCDF object changed");
        b
    } else {
        vec![]
    };
    let mut footer = [0; 4];
    let n = 4 - tail.len();
    footer[..n].copy_from_slice(&head[head.len() - n..]);
    footer[n..].copy_from_slice(&tail);
    let size = u64::from(u32::from_le_bytes(footer));
    ensure!(
        (8..=MAX_EXPANDED).contains(&size),
        "gzip NetCDF expanded size outside 8..={MAX_EXPANDED} bytes"
    );
    let transfer = Transfer {
        source: source.name.clone(),
        url: crate::client::redact(&source.url)?,
        object_bytes: total,
        bytes: offset + tail.len() as u64,
        requests: 1 + u64::from(!tail.is_empty()),
        subset_requests: 0,
        validator: tag,
    };
    let input = Compressed {
        client: client.clone(),
        runtime: tokio::runtime::Handle::current(),
        url: source.url.clone(),
        limit,
        transfer,
        page: Cursor::new(head),
        tail,
        next: HEAD * 2,
    };
    tokio::task::spawn_blocking(move || {
        let mut prefix = Prefix {
            decoder: GzDecoder::new(input),
            size: size as usize,
            data: vec![],
        };
        ensure!(
            matches!(
                prefix.range(0, 4)?.as_slice(),
                b"CDF\x01" | b"CDF\x02" | b"CDF\x05"
            ),
            "expected classic NetCDF inside gzip"
        );
        let prefix = Arc::new(Mutex::new(prefix));
        let p = prefix.clone();
        let backend = RangeRequestStorage::new(size, move |offset, len| {
            Ok(p.lock().unwrap().range(offset, len)?)
        });
        let nc = NcFile::from_storage_with_options(Arc::new(backend), open_options())?;
        let report = inspect(&nc)?;
        let transfer = prefix.lock().unwrap().decoder.get_ref().transfer.clone();
        Ok((report, transfer))
    })
    .await?
}
