use crate::Client;
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

#[derive(Clone, Copy, Debug)]
pub(super) struct Span {
    pub pos: u64,
    pub len: u64,
}
impl Span {
    pub fn end(self) -> Result<u64> {
        self.pos
            .checked_add(self.len)
            .context("OM address overflow")
    }
    pub fn new(pos: u64, len: u64) -> Self {
        Self { pos, len }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Transfer {
    pub url: String,
    pub object_bytes: u64,
    pub bytes: u64,
    pub requests: u32,
    pub validator: Option<String>,
    /// Optional static grid lookup. Zero bytes indicate a client cache hit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grid: Option<Box<Transfer>>,
}

impl Transfer {
    /// Payload received for this object and its optional coordinate index.
    pub fn total_bytes(&self) -> u64 {
        self.bytes + self.grid.as_ref().map_or(0, |g| g.bytes)
    }
    pub fn total_requests(&self) -> u32 {
        self.requests + self.grid.as_ref().map_or(0, |g| g.requests)
    }
}

enum Origin<'a> {
    Local(File),
    Http(&'a Client, &'a str),
}

pub(super) struct Object<'a> {
    origin: Origin<'a>,
    cache: Vec<(u64, Vec<u8>)>,
    pub size: u64,
    pub usage: Option<Transfer>,
    remaining: u64,
}
const MAX_READ: u64 = 16 * 1024 * 1024;

impl<'a> Object<'a> {
    pub fn local(path: &Path) -> Result<Self> {
        let file = File::open(path)?;
        let size = file.metadata()?.len();
        Ok(Self {
            origin: Origin::Local(file),
            cache: vec![],
            size,
            usage: None,
            remaining: MAX_READ,
        })
    }

    pub async fn remote(client: &'a Client, url: &'a str, max_bytes: u64) -> Result<Self> {
        ensure!(
            max_bytes >= 24,
            "OM transfer limit must permit the 24-byte trailer"
        );
        let budget = max_bytes.min(MAX_READ);
        // A small trailer covers single-variable and small spatial files.
        // Larger directories fetch only their missing descriptors on demand.
        let count = budget.min(4096);
        let (data, size, validator) = client.read_tail(url, count).await?;
        let bytes = data.len() as u64;
        let transfer = Transfer {
            url: crate::client::redact(url)?,
            object_bytes: size,
            bytes,
            requests: 1,
            validator,
            grid: None,
        };
        Ok(Self {
            origin: Origin::Http(client, url),
            cache: vec![(size - bytes, data)],
            size,
            usage: Some(transfer),
            remaining: budget - bytes,
        })
    }

    pub async fn locate(
        &mut self,
        wkt: &str,
        ny: usize,
        nx: usize,
        lat: f64,
        lon: f64,
    ) -> Result<(usize, usize, f64, f64)> {
        if ny != 1 || !wkt.starts_with("GEOGCRS[\"ICON Native Grid\"") {
            return super::reader::geographic(wkt, ny, nx, lat, lon);
        }
        ensure!(
            (-90.0..=90.).contains(&lat) && (-180.0..=360.).contains(&lon),
            "invalid coordinates"
        );
        let Origin::Http(client, url) = self.origin else {
            anyhow::bail!("local ICON files require --row 0 and --column")
        };
        let path = url.strip_prefix(super::ROOT).unwrap_or("");
        let mut parts = path.split('/');
        ensure!(
            parts.next() == Some("")
                && matches!(parts.next(), Some("data" | "data_run" | "data_spatial"))
                && parts.next().is_some_and(|s| (s.starts_with("dwd_icon_")
                    || s.starts_with("dwd_aicon_"))
                    && s.contains("_native")),
            "unrecognized ICON source, use --row 0 and --column"
        );
        let hit = client
            .icon
            .locate(client, nx, lat, lon, self.remaining)
            .await?;
        self.remaining = self
            .remaining
            .checked_sub(hit.transfer.bytes)
            .context("ICON lookup exceeds transfer limit")?;
        self.usage
            .as_mut()
            .context("missing OM transfer state")?
            .grid = Some(Box::new(hit.transfer));
        Ok((0, hit.column, hit.latitude, hit.longitude))
    }

    pub fn slice(&self, r: Span) -> Option<&[u8]> {
        self.cache.iter().rev().find_map(|(pos, b)| {
            let start = usize::try_from(r.pos.checked_sub(*pos)?).ok()?;
            b.get(start..start.checked_add(r.len.try_into().ok()?)?)
        })
    }

    pub async fn load(&mut self, r: Span) -> Result<&[u8]> {
        let end = r.end()?;
        ensure!(r.len > 0, "empty OM range");
        ensure!(end <= self.size, "OM range exceeds file");
        if self.slice(r).is_none() {
            ensure!(r.len <= self.remaining, "OM read exceeds transfer limit");
            ensure!(
                self.cache.len() < 128,
                "too many fragments for one OM selection"
            );
            let data = match &mut self.origin {
                Origin::Local(file) => {
                    let mut data = vec![0; r.len as usize];
                    file.seek(SeekFrom::Start(r.pos))?;
                    file.read_exact(&mut data)?;
                    data
                }
                Origin::Http(client, url) => {
                    let transfer = self.usage.as_mut().context("missing OM transfer state")?;
                    ensure!(
                        transfer.validator.is_some(),
                        "OM range reads require an ETag or Last-Modified"
                    );
                    let (data, size, validator) =
                        client.read_window(url, r.pos, end - 1, false).await?;
                    ensure!(
                        size == self.size && validator == transfer.validator,
                        "OM object changed during read"
                    );
                    transfer.bytes += r.len;
                    transfer.requests += 1;
                    data
                }
            };
            self.remaining -= r.len;
            self.cache.push((r.pos, data));
        }
        self.slice(r).context("missing OM data")
    }

    // Adjacent descriptors may sit together far from the root directory.
    // Merge only nearby descriptors, never entire gaps filled with grid data.
    pub async fn prefetch(&mut self, spans: &[Span]) -> Result<()> {
        let mut needed = spans.to_vec();
        needed.sort_unstable_by_key(|r| r.pos);
        // Reject repeated descriptors even when they point into cached bytes.
        // Each parsed descriptor allocates its own strings and child list.
        let mut end = 0;
        let mut total = 0;
        for &r in &needed {
            ensure!(r.pos >= end, "overlapping OM variable descriptors");
            end = r.end()?;
            ensure!(end <= self.size, "OM descriptor outside file");
            total += r.len;
            ensure!(total <= 8 * 1024 * 1024, "OM directory too large");
        }
        needed.retain(|&r| self.slice(r).is_none());
        let mut i = 0;
        while i < needed.len() {
            let pos = needed[i].pos;
            let mut end = needed[i].end()?;
            i += 1;
            while i < needed.len() && needed[i].pos <= end.saturating_add(512) {
                end = end.max(needed[i].end()?);
                i += 1;
            }
            self.load(Span::new(pos, end - pos)).await?;
        }
        Ok(())
    }
}
