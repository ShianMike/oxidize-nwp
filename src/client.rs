//! Bounded parallel range retrieval. Each mirror gets its own inventory and temporary file.
use crate::{ByteRange, Format, Inventory, Plan, Query, Receipt, Source, artifact, model, verify};
use anyhow::{Context, Result, bail, ensure};
use chrono::{DateTime, Duration as Hours, Timelike, Utc};
use futures_util::{StreamExt, TryStreamExt, stream};
use reqwest::{Response, StatusCode, header};
use serde::Serialize;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tempfile::NamedTempFile;
use tokio::{
    fs,
    io::{AsyncSeekExt, AsyncWriteExt, BufWriter},
    sync::Semaphore,
};

const INDEX_LIMIT: usize = 64 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct Client {
    http: reqwest::Client,
    auth: Arc<Vec<crate::auth::Rule>>,
    authenticated: Arc<tokio::sync::OnceCell<reqwest::Client>>,
    navy: Arc<tokio::sync::OnceCell<reqwest::Client>>,
    pub(crate) road_stations: Arc<tokio::sync::OnceCell<Vec<crate::mos::Station>>>,
    pub(crate) mos_stations: Arc<tokio::sync::OnceCell<Vec<crate::mos::Station>>>,
    #[cfg(feature = "grid")]
    pub(crate) icon: Arc<crate::om::native::Cache>,
    recent: Arc<Mutex<Option<RecentIndex>>>,
    jobs: usize,
    slots: Arc<Semaphore>,
    gdex_slots: Arc<Semaphore>,
    retries: u8,
    budget: Option<Arc<Mutex<Budget>>>,
}

#[derive(Debug)]
struct Budget {
    limit: u64,
    used: u64,
}

// Account for the high-water mark of a file across parallel and out-of-order
// ranges. A failed attempt, including cancellation, gives its reservation back.
pub(crate) struct Reservation<'a> {
    budget: Option<&'a Mutex<Budget>>,
    reserved: Mutex<u64>,
}

impl Reservation<'_> {
    fn grow(&self, end: u64) -> Result<()> {
        let Some(shared) = self.budget else {
            return Ok(());
        };
        let mut held = self.reserved.lock().unwrap();
        if end > *held {
            let mut budget = shared.lock().unwrap();
            let delta = end - *held;
            ensure!(
                delta <= budget.limit - budget.used,
                "shared download limit of {} bytes exceeded",
                budget.limit
            );
            budget.used += delta;
            *held = end;
        }
        Ok(())
    }

    pub(crate) fn commit(mut self, bytes: u64) {
        // Normalizing framed products can shrink the final data file.
        if let Some(shared) = self.budget.take() {
            let excess = *self.reserved.get_mut().unwrap() - bytes;
            shared.lock().unwrap().used -= excess;
        }
    }
}

impl Drop for Reservation<'_> {
    fn drop(&mut self) {
        if let Some(shared) = self.budget {
            shared.lock().unwrap().used -= *self.reserved.get_mut().unwrap();
        }
    }
}

// Hand the already parsed inventory from latest() to inventory() or fetch().
// Keep only one, expire it promptly, and never hold this lock across I/O.
#[derive(Debug)]
struct RecentIndex {
    url: String,
    object: String,
    saved: Instant,
    inventory: Arc<Inventory>,
}

#[derive(Debug, Clone, Default)]
pub struct Download {
    /// A regular expression against inventory rows. None streams the complete file.
    pub pattern: Option<String>,
    pub max_bytes: Option<u64>,
    pub overwrite: bool,
    pub offline: bool,
}

impl Download {
    pub fn validate(&self) -> Result<()> {
        if let Some(pattern) = &self.pattern {
            ensure!(
                !pattern.trim().is_empty(),
                "empty match pattern, omit it to download the whole file"
            );
            regex::Regex::new(pattern).context("invalid field regex")?;
        }
        ensure!(
            !(self.offline && self.overwrite),
            "offline and overwrite are incompatible"
        );
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Saved {
    pub path: PathBuf,
    pub cached: bool,
    pub receipt: Receipt,
}

#[derive(Debug, Serialize)]
pub struct Availability {
    pub source: Source,
    pub bytes: Option<u64>,
    pub ranges: bool,
}

#[derive(PartialEq, Debug)]
struct Object {
    bytes: Option<u64>,
    etag: Option<String>,
}

fn content_range(resp: &Response, range: ByteRange) -> Result<(u64, u64)> {
    validate_range(resp, range, false)
}

// An initial random-access read may extend past EOF when the length is unknown.
fn validate_range(resp: &Response, range: ByteRange, allow_eof: bool) -> Result<(u64, u64)> {
    ensure!(
        resp.status() == StatusCode::PARTIAL_CONTENT,
        "server ignored {} (HTTP {})",
        range.header(),
        resp.status()
    );
    let raw = resp
        .headers()
        .get(header::CONTENT_RANGE)
        .context("missing Content-Range")?
        .to_str()?;
    let (span, total) = raw
        .strip_prefix("bytes ")
        .and_then(|s| s.split_once('/'))
        .context("invalid Content-Range")?;
    let (start, end) = span.split_once('-').context("invalid Content-Range span")?;
    let (start, end, total) = (
        start.parse::<u64>()?,
        end.parse::<u64>()?,
        total.parse::<u64>()?,
    );
    ensure!(
        start <= end
            && end < total
            && start == range.start
            && range
                .end
                .is_none_or(|x| x == end || (allow_eof && end < x && end + 1 == total))
            && (range.end.is_some() || end + 1 == total),
        "wrong Content-Range {raw} for {}",
        range.header()
    );
    Ok((end - start + 1, total))
}

fn check_limit(bytes: u64, max: Option<u64>) -> Result<()> {
    if let Some(limit) = max {
        ensure!(bytes <= limit, "request exceeds {limit} bytes");
    }
    Ok(())
}

fn errors(what: &str, failures: Vec<String>) -> anyhow::Error {
    anyhow::anyhow!("{what} failed on all sources\n{}", failures.join("\n"))
}

impl Client {
    fn builder() -> reqwest::ClientBuilder {
        reqwest::Client::builder()
            .user_agent(concat!("oxidize-nwp/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(45))
    }
    /// Connections are pooled. Clones share the same global bound on in-flight transfers.
    pub fn new(jobs: usize) -> Result<Self> {
        ensure!((1..=64).contains(&jobs), "jobs must be between 1 and 64");
        let http = Self::builder().build()?;
        let auth = std::env::var_os("OXINWP_AUTH_FILE")
            .map(|p| crate::auth::read(Path::new(&p)))
            .transpose()?
            .unwrap_or_default();
        Ok(Self {
            http,
            auth: Arc::new(auth),
            authenticated: Default::default(),
            navy: Default::default(),
            road_stations: Default::default(),
            mos_stations: Default::default(),
            #[cfg(feature = "grid")]
            icon: Default::default(),
            recent: Default::default(),
            jobs,
            slots: Arc::new(Semaphore::new(jobs)),
            gdex_slots: Arc::new(Semaphore::new(2)),
            retries: 2,
            budget: None,
        })
    }

    /// Replace provider rules on this client. Credentials come from the environment
    /// only when the HTTPS origin and directory match the requested resource.
    pub fn with_auth_file(mut self, path: impl AsRef<Path>) -> Result<Self> {
        self.auth = Arc::new(crate::auth::read(path.as_ref())?);
        // Do not reuse metadata from a different credential configuration.
        self.recent = Default::default();
        self.mos_stations = Default::default();
        self.road_stations = Default::default();
        #[cfg(feature = "grid")]
        {
            self.icon = Default::default();
        }
        Ok(self)
    }

    /// Bound total new data bytes for all subsequent fetches on this client
    /// and its clones. Verified cache hits, receipts and filesystem overhead
    /// are excluded. A fresh client starts with no aggregate limit.
    pub fn with_download_budget(mut self, limit: u64) -> Self {
        self.budget = Some(Arc::new(Mutex::new(Budget { limit, used: 0 })));
        self
    }

    pub fn retries(mut self, retries: u8) -> Self {
        self.retries = retries.min(6);
        self
    }

    // THREDDS limits concurrent transfers. Wait for a provider slot first
    // so a large GDEX batch leaves capacity for other origins.
    async fn slot(
        &self,
        url: &str,
    ) -> Result<(
        tokio::sync::SemaphorePermit<'_>,
        Option<tokio::sync::SemaphorePermit<'_>>,
    )> {
        let gdex = if url.starts_with(crate::catalog::gdex::ROOT) {
            Some(self.gdex_slots.acquire().await?)
        } else {
            None
        };
        Ok((self.slots.acquire().await?, gdex))
    }

    async fn get(&self, url: &str, range: Option<ByteRange>) -> Result<Response> {
        self.request(url, range.map(|r| r.header()), None).await
    }

    async fn request(
        &self,
        url: &str,
        range: Option<String>,
        body: Option<&serde_json::Value>,
    ) -> Result<Response> {
        let credential = crate::auth::header(&self.auth, url)?;
        for attempt in 0..=self.retries {
            // The public NAVGEM file server needs session cookies across
            // its index and data redirects. Keep them in a dedicated in-memory
            // jar. Never accept redirects away from the provider's origin.
            let client = if credential.is_some() {
                // Never forward a custom key to a redirect target, even on the same host.
                self.authenticated
                    .get_or_try_init(|| async {
                        Self::builder()
                            .redirect(reqwest::redirect::Policy::none())
                            .build()
                    })
                    .await?
                    .clone()
            } else if url.starts_with(crate::catalog::godae::ROOT) {
                self.navy
                    .get_or_try_init(|| async {
                        Self::builder()
                            .cookie_store(true)
                            .redirect(reqwest::redirect::Policy::custom(|attempt| {
                                let previous = attempt.previous();
                                if previous.len() >= 8
                                    || previous
                                        .first()
                                        .is_none_or(|u| u.origin() != attempt.url().origin())
                                {
                                    attempt.error("invalid NAVGEM redirect")
                                } else {
                                    attempt.follow()
                                }
                            }))
                            .build()
                    })
                    .await?
                    .clone()
            } else if url.starts_with("https://nomads.ncep.noaa.gov/") && url.ends_with('/') {
                // Some NOMADS directory listings reset HTTP/2 streams.
                Self::builder().http1_only().build()?
            } else {
                self.http.clone()
            };
            let req = if let Some(json) = body {
                client
                    .post(url)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(serde_json::to_vec(json)?)
            } else {
                client.get(url)
            };
            let mut req = req.header(header::ACCEPT_ENCODING, "identity");
            if let Some((name, value)) = &credential {
                req = req.header(name, value);
            }
            if let Some(r) = &range {
                req = req.header(header::RANGE, r);
            }
            let mut delay = Duration::from_millis(250 << attempt);
            let sent = if url.starts_with(crate::catalog::iberia::SOCIB) {
                // Bound the time to first response without limiting a healthy large transfer.
                tokio::time::timeout(Duration::from_secs(8), req.send())
                    .await
                    .context(
                        "SOCIB did not respond within 8 s, set OXINWP_SOCIB_ROOT for a mirror",
                    )?
            } else {
                req.send().await
            };
            match sent {
                Ok(r) => {
                    let status = r.status();
                    if status.is_success() {
                        return Ok(r);
                    }
                    if attempt == self.retries
                        || !(status.is_server_error()
                            || status == StatusCode::TOO_MANY_REQUESTS
                            || status == StatusCode::REQUEST_TIMEOUT)
                    {
                        bail!("HTTP {status}");
                    }
                    // A throttled archive often needs longer than the
                    // short retry delay used for a dropped connection.
                    if status == StatusCode::TOO_MANY_REQUESTS {
                        delay = delay.max(Duration::from_secs(2 << attempt.min(3)));
                    }
                    if let Some(secs) = r
                        .headers()
                        .get(header::RETRY_AFTER)
                        .and_then(|v| v.to_str().ok()?.parse::<u64>().ok())
                    {
                        ensure!(secs <= 60, "HTTP {status}, retry after {secs}s");
                        delay = delay.max(Duration::from_secs(secs));
                    }
                }
                Err(e) if attempt == self.retries || e.is_builder() => {
                    return Err(e.without_url().into());
                }
                Err(_) => {}
            }
            tokio::time::sleep(delay).await;
        }
        unreachable!()
    }

    pub(crate) async fn read_window(
        &self,
        url: &str,
        start: u64,
        end: u64,
        initial: bool,
    ) -> Result<(Vec<u8>, u64, Option<String>)> {
        let _slot = self.slot(url).await?;
        let range = ByteRange {
            start,
            end: Some(end),
        };
        let response = self.get(url, Some(range)).await?;
        let (length, total) = validate_range(&response, range, initial)?;
        Self::collect_window(response, length, total).await
    }

    pub(crate) async fn read_tail(
        &self,
        url: &str,
        len: u64,
    ) -> Result<(Vec<u8>, u64, Option<String>)> {
        ensure!(len > 0, "empty suffix request");
        let _slot = self.slot(url).await?;
        let response = self
            .request(url, Some(format!("bytes=-{len}")), None)
            .await?;
        ensure!(
            response.status() == StatusCode::PARTIAL_CONTENT,
            "server ignored suffix range"
        );
        let size = response
            .headers()
            .get(header::CONTENT_RANGE)
            .context("missing Content-Range")?
            .to_str()?
            .rsplit_once('/')
            .context("invalid Content-Range")?
            .1
            .parse::<u64>()?;
        let range = ByteRange {
            start: size.saturating_sub(len),
            end: None,
        };
        let (length, total) = content_range(&response, range)?;
        Self::collect_window(response, length, total).await
    }

    async fn collect_window(
        mut response: Response,
        length: u64,
        total: u64,
    ) -> Result<(Vec<u8>, u64, Option<String>)> {
        let validator = response
            .headers()
            .get(header::ETAG)
            .or_else(|| response.headers().get(header::LAST_MODIFIED))
            .map(|h| h.to_str().map(str::to_owned))
            .transpose()?;
        let mut data = Vec::with_capacity(usize::try_from(length)?);
        while let Some(chunk) = response.chunk().await.map_err(|e| e.without_url())? {
            ensure!(
                data.len() as u64 + chunk.len() as u64 <= length,
                "excess bytes in range response"
            );
            data.extend_from_slice(&chunk);
        }
        ensure!(data.len() as u64 == length, "incomplete byte range");
        Ok((data, total, validator))
    }

    pub(crate) async fn text(&self, url: &str) -> Result<String> {
        self.metadata(url, None).await
    }

    async fn metadata(&self, url: &str, body: Option<&serde_json::Value>) -> Result<String> {
        Ok(String::from_utf8(
            self.bounded_body(url, body, INDEX_LIMIT, "metadata")
                .await?,
        )?)
    }

    pub(crate) async fn bounded_body(
        &self,
        url: &str,
        body: Option<&serde_json::Value>,
        limit: usize,
        kind: &str,
    ) -> Result<Vec<u8>> {
        ensure!(limit > 0, "{kind} transfer limit exhausted");
        let _slot = self.slot(url).await?;
        let mut resp = self.request(url, None, body).await?;
        ensure!(
            resp.status() == StatusCode::OK,
            "unexpected HTTP {}",
            resp.status()
        );
        ensure!(
            resp.content_length().unwrap_or(0) <= limit as u64,
            "{kind} exceeds {limit} bytes"
        );
        let mut data = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(|e| e.without_url())? {
            ensure!(
                chunk.len() <= limit - data.len(),
                "{kind} exceeds {limit} bytes"
            );
            data.extend_from_slice(&chunk);
        }
        Ok(data)
    }

    async fn aifs_index(&self, src: &Source, text: &str) -> Result<Inventory> {
        let segments = crate::inventory::aifs_segments(text)?;
        let headers: Vec<_> = stream::iter(segments.headers)
            .map(|(offset, length)| async move {
                let (header, size, tag) = self
                    .read_window(&src.url, offset, offset + 15, false)
                    .await?;
                ensure!(
                    size == segments.bytes
                        && header[7] == 2
                        && artifact::message_size(&header.try_into().unwrap(), offset, size)?
                            == length,
                    "AIFS segment does not match data at byte {offset}"
                );
                tag.context("missing AIFS object validator")
            })
            .buffered(3)
            .try_collect()
            .await?;
        ensure!(
            headers.windows(2).all(|a| a[0] == a[1]),
            "AIFS data changed during index verification"
        );
        Ok(segments.inventory)
    }

    pub(crate) async fn index(&self, src: &Source) -> Result<Arc<Inventory>> {
        let url = src.index.as_ref().context(
            "no remote inventory for this product, select a variable or download the whole file",
        )?;
        if let Some(cached) = self.recent.lock().unwrap().as_ref()
            && cached.url == *url
            && cached.object == src.url
            && cached.saved.elapsed() < Duration::from_secs(15)
        {
            return Ok(cached.inventory.clone());
        }
        let text = self.text(url).await?;
        let parsed = Inventory::parse(&text);
        let segmented = src.url.contains("/aifs-ens/0p25/enfo/")
            && src.url.ends_with("-enfo-ep.grib2")
            && parsed
                .as_ref()
                .map_or(true, |inv| inv.fields.get(1).is_some_and(|f| f.offset == 0));
        let inventory = Arc::new(if segmented {
            self.aifs_index(src, &text).await?
        } else {
            parsed?
        });
        *self.recent.lock().unwrap() = Some(RecentIndex {
            url: url.clone(),
            object: src.url.clone(),
            saved: Instant::now(),
            inventory: inventory.clone(),
        });
        Ok(inventory)
    }

    pub async fn inventory(&self, sources: &[Source]) -> Result<(Source, Arc<Inventory>)> {
        let mut failed = vec![];
        for s in sources {
            match self.index(s).await {
                Ok(index) => return Ok((s.clone(), index)),
                Err(e) => failed.push(format!("{} - {e:#}", s.name)),
            }
        }
        Err(errors("inventory", failed))
    }

    // Keep signed assets out of receipts, logs and cache keys. Store the
    // reproducible public search instead. Only trust the Swiss asset host.
    pub(crate) async fn asset(&self, s: &Source) -> Result<String> {
        let Some(query) = &s.stac else {
            return Ok(s.url.clone());
        };
        ensure!(
            s.url == "https://data.geo.admin.ch/api/stac/v1/search",
            "unsupported STAC endpoint"
        );
        let raw = self.metadata(&s.url, Some(query)).await?;
        let catalog: serde_json::Value = serde_json::from_str(&raw)?;
        let href = catalog["features"][0]["assets"]
            .as_object()
            .and_then(|a| a.values().find(|v| v["type"] == "application/grib"))
            .and_then(|v| v["href"].as_str())
            .context("no matching GRIB asset")?;
        ensure!(
            href.starts_with("https://rgw.cscs.ch/"),
            "unexpected STAC asset host"
        );
        Ok(href.to_owned())
    }
    pub async fn probe(&self, s: &Source) -> Result<Availability> {
        let url = self.asset(s).await?;
        let _slot = self.slot(&url).await?;
        let needed = if s.format == Format::Arl {
            crate::arl::HEADER
        } else if s.format == Format::Ndfd {
            crate::ndfd::PREFIX
        } else if s.format == Format::Tar {
            512
        } else if s.expected_run.is_some() || s.format == Format::Wmo {
            72usize
        } else {
            16
        };
        let r = ByteRange {
            start: 0,
            end: Some(needed as u64 - 1),
        };
        let mut resp = self.get(&url, Some(r)).await?;
        let ranges = resp.status() == StatusCode::PARTIAL_CONTENT;
        let bytes = if ranges {
            Some(content_range(&resp, r)?.1)
        } else {
            resp.content_length()
        };
        let mut head = Vec::with_capacity(needed);
        while head.len() < needed {
            let Some(chunk) = resp.chunk().await? else {
                break;
            };
            head.extend_from_slice(&chunk[..chunk.len().min(needed - head.len())]);
        }
        ensure!(
            artifact::matches_format(&head, s.format),
            "unexpected response signature"
        );
        if s.format == Format::Ndfd
            && let Some(size) = bytes
        {
            crate::ndfd::frame(&head, 0, size)?;
        }
        if let Some(expected) = s.expected_run {
            artifact::check_run(&head, expected)?;
        }
        Ok(Availability {
            source: s.clone(),
            bytes,
            ranges,
        })
    }

    /// Probe a known cycle, starting a second mirror after 750 ms if needed.
    /// With indexed=true the winning source must also serve ranges and a valid index.
    pub async fn probe_mirrors(&self, sources: &[Source], indexed: bool) -> Result<Availability> {
        let mut failures = Vec::new();
        let probe = |s| async move {
            let result = async {
                let a = self.probe(s).await?;
                if indexed {
                    ensure!(a.ranges, "range requests unavailable");
                    self.index(s).await?;
                }
                Ok::<_, anyhow::Error>(a)
            }
            .await;
            result.map_err(|e| format!("{} - {e:#}", s.name))
        };
        let mut remaining = sources
            .iter()
            .filter(|s| !indexed || s.index.is_some())
            .collect::<Vec<_>>()
            .into_iter();
        let mut active = stream::FuturesUnordered::new();
        active.push(probe(remaining.next().context("no eligible mirror")?));
        loop {
            let can_start = active.len() < 2 && remaining.len() != 0;
            tokio::select! {
                biased;
                result = active.next() => match result.context("missing probe")? {
                    Ok(a) => return Ok(a),
                    Err(e) => {
                        failures.push(e);
                        if let Some(s) = remaining.next() {
                            active.push(probe(s));
                        } else if active.is_empty() {
                            return Err(errors("probe", failures));
                        }
                    }
                },
                _ = tokio::time::sleep(Duration::from_millis(750)), if can_start => {
                    if let Some(s) = remaining.next() {
                        active.push(probe(s));
                    }
                }
            }
        }
    }

    // NLDAS arrives in delayed daily batches. Start from the newest listed
    // hour for this product so a short search can span a multi-day delay.
    async fn latest_land_hour(&self, q: &Query, before: DateTime<Utc>) -> Result<DateTime<Utc>> {
        let mut search = q.clone();
        search.run = before;
        let mut dates = self
            .discover("nomads", "nldas/prod/", None)
            .await?
            .entries
            .into_iter()
            .filter(|e| e.directory)
            .filter_map(|e| {
                chrono::NaiveDate::parse_from_str(&e.path, "nldas/prod/nldas.%Y%m%d/").ok()
            })
            .filter(|d| *d <= before.date_naive())
            .collect::<Vec<_>>();
        dates.sort_unstable();
        for day in dates.into_iter().rev().take(2) {
            let path = format!("nldas/prod/nldas.{}/", day.format("%Y%m%d"));
            let listing = self.discover("nomads", &path, None).await?;
            for hour in (0..24).rev() {
                search.run = day.and_hms_opt(hour, 0, 0).unwrap().and_utc();
                if search.run > before {
                    continue;
                }
                let url = &search.resolve()?[0].url;
                if listing.entries.iter().any(|e| &e.url == url) {
                    return Ok(search.run);
                }
            }
        }
        bail!("no published NLDAS hour before {before}")
    }

    /// Find the newest published run at or before the given time, testing the
    /// requested forecast hour, product and (optionally) index on each mirror.
    pub async fn latest(
        &self,
        query: &Query,
        before: DateTime<Utc>,
        attempts: usize,
        source: Option<&str>,
        indexed: bool,
    ) -> Result<(Query, Availability)> {
        let m = model(&query.model)?;
        ensure!(!m.archive, "{} is archived, provide an explicit run", m.id);
        ensure!(
            (1..=96).contains(&attempts),
            "attempts must be between 1 and 96"
        );
        let mut run = before
            .date_naive()
            .and_hms_opt(
                before.hour(),
                before.minute() / m.cycle_minutes * m.cycle_minutes,
                0,
            )
            .unwrap()
            .and_utc();
        let monthly = matches!(m.id, "cansips" | "mmsf")
            || (m.provider == "NOAA CPC" && m.id.starts_with("cpc-"));
        if matches!(m.id, "cansips" | "mmsf") {
            use chrono::Datelike;
            run = before
                .date_naive()
                .with_day(1)
                .context("invalid forecast month")?
                .and_time(chrono::NaiveTime::MIN)
                .and_utc();
        } else if monthly {
            ensure!(
                !query.product.starts_with("grib-"),
                "historical GRIB1 files require a run"
            );
            run = crate::catalog::cpc::latest_issue(before)?;
        }
        if m.id == "nwps" {
            ensure!(!indexed, "NWPS has no inventory, select a message number");
            ensure!(
                source.is_none_or(|s| s == "nomads"),
                "unknown source for NWPS"
            );
            return crate::catalog::nwps::latest(self, query, run, attempts).await;
        }
        if m.id == "ndfd" {
            ensure!(!indexed, "use ndfd to inspect the bulletin times");
            ensure!(source.is_none_or(|s| s == "aws"), "unknown source for ndfd");
            let mut q = query.clone();
            q.run = run;
            let mut q = q.normalized()?;
            let mut last = String::new();
            for issue in self.ndfd_issues(&q, attempts).await? {
                q.run = issue;
                match self.probe(&q.resolve()?[0]).await {
                    Ok(a) => return Ok((q, a)),
                    Err(e) => last = format!("{e:#}"),
                }
            }
            bail!("NDFD issue probes failed: {last}");
        }
        if m.id == "nldas" || m.id.starts_with("nldas-") {
            ensure!(!indexed, "no remote inventory for NLDAS");
            run = self.latest_land_hour(query, run).await?;
        }
        let mut last = String::new();
        let mut tried = 0;
        let started = Instant::now();
        // A longer lead may be published only on extended cycles.
        for _ in 0..(attempts * 24) {
            if m.scheduled(&query.product, run) {
                let mut q = query.clone();
                q.run = run;
                let q = q.normalized()?;
                match q.resolve() {
                    Ok(list) => {
                        let candidates: Vec<_> = list
                            .into_iter()
                            .filter(|s| source.is_none_or(|name| name == s.name))
                            .collect();
                        ensure!(!candidates.is_empty(), "unknown source for {}", m.id);
                        ensure!(
                            !indexed || candidates.iter().any(|s| s.index.is_some()),
                            "no remote inventory for this product, select a variable or download the whole file"
                        );
                        let probe = self.probe_mirrors(&candidates, indexed);
                        let result = if m.id == "wmop" {
                            let left = Duration::from_secs(18).saturating_sub(started.elapsed());
                            tokio::time::timeout(left,probe).await.context("WMOP availability timed out after 18 s, set OXINWP_SOCIB_ROOT for a mirror")?
                        } else {
                            probe.await
                        };
                        match result {
                            Ok(a) => return Ok((q, a)),
                            Err(e) => last = format!("{e:#}"),
                        }
                        tried += 1;
                        if tried == attempts {
                            break;
                        }
                    }
                    Err(e) if monthly => return Err(e),
                    Err(e) => last = e.to_string(),
                }
            }
            run = if monthly {
                run.checked_sub_months(chrono::Months::new(1))
            } else {
                run.checked_sub_signed(Hours::minutes(m.cycle_minutes.into()))
            }
            .context("run out of range")?;
        }
        bail!(
            "no available {} run after checking {tried} cycles ({last})",
            m.id
        )
    }

    async fn transfer(
        &self,
        src: &Source,
        range: Option<ByteRange>,
        offset: u64,
        file: &NamedTempFile,
        limit: Option<u64>,
        reservation: &Reservation<'_>,
    ) -> Result<(Object, u64)> {
        let _slot = self.slot(&src.url).await?;
        let mut resp = self.get(&src.url, range).await?;
        let (expected, bytes) = if let Some(r) = range {
            let (n, total) = content_range(&resp, r)?;
            (Some(n), Some(total))
        } else {
            ensure!(
                resp.status() == StatusCode::OK,
                "unexpected HTTP {} for whole file",
                resp.status()
            );
            (resp.content_length(), resp.content_length())
        };
        let etag = resp
            .headers()
            .get(header::ETAG)
            .map(|v| v.to_str().map(str::to_owned))
            .transpose()?;
        let expected_end = offset
            .checked_add(expected.unwrap_or(0))
            .context("file size overflow")?;
        check_limit(expected_end, limit)?;
        reservation.grow(expected_end)?;
        // Reopen creates an independent cursor. Writes never overlap, and the
        // final range is the only one allowed to have an unknown length.
        let mut dest = fs::File::from_std(file.reopen()?);
        dest.seek(std::io::SeekFrom::Start(offset)).await?;
        let mut out = BufWriter::with_capacity(256 * 1024, dest);
        let mut n = 0u64;
        while let Some(buf) = resp.chunk().await? {
            n = n
                .checked_add(buf.len() as u64)
                .context("file size overflow")?;
            ensure!(
                expected.is_none_or(|len| n <= len),
                "response exceeded requested range"
            );
            if expected.is_none() {
                let end = offset.checked_add(n).context("size overflow")?;
                check_limit(end, limit)?;
                reservation.grow(end)?;
            }
            out.write_all(&buf).await?;
        }
        ensure!(
            n > 0 && expected.is_none_or(|len| len == n),
            "incomplete response ({n} bytes)"
        );
        out.flush().await?;
        Ok((Object { bytes, etag }, n))
    }

    async fn attempt(
        &self,
        src: &Source,
        dest: &Path,
        opts: &Download,
        reservation: &Reservation<'_>,
    ) -> Result<(NamedTempFile, Receipt)> {
        ensure!(
            opts.pattern.is_none() || !matches!(src.format, Format::ZipGrib | Format::ZipNetcdf),
            "select a ZIP member by product and lead"
        );
        let plan = if let Some(re) = &opts.pattern {
            let plan = self.index(src).await?.plan(re)?;
            if let Some(n) = plan.bytes {
                check_limit(n, opts.max_bytes)?;
                reservation.grow(n)?;
            }
            Some(plan)
        } else {
            None
        };
        let temp = NamedTempFile::new_in(artifact::parent(dest))?;
        let (temp, blake3, object) = if matches!(src.format, Format::ZipGrib | Format::ZipNetcdf) {
            let z = self
                .zip_payload(src, opts.max_bytes.unwrap_or(u64::MAX))
                .await?;
            let bytes = z.data.len() as u64;
            check_limit(bytes, opts.max_bytes)?;
            reservation.grow(bytes)?;
            let object = Object {
                bytes: Some(z.object_bytes),
                etag: z.validator,
            };
            let (temp, hash) = tokio::task::spawn_blocking(move || -> Result<_> {
                let mut temp = temp;
                std::io::Write::write_all(&mut temp, &z.data)?;
                Ok((temp, blake3::hash(&z.data).to_hex().to_string()))
            })
            .await??;
            (temp, hash, object)
        } else {
            let mut segments = Vec::new();
            if let Some(Plan { ranges, .. }) = &plan {
                let mut start = 0u64;
                for r in ranges {
                    segments.push((Some(*r), start));
                    start = start
                        .checked_add(r.size().unwrap_or(0))
                        .context("file size overflow")?;
                }
            } else {
                segments.push((None, 0));
            }
            let mut remote = src.clone();
            remote.url = self.asset(src).await?;
            let parts: Vec<_> = stream::iter(segments)
                .map(|(range, offset)| {
                    self.transfer(&remote, range, offset, &temp, opts.max_bytes, reservation)
                })
                .buffer_unordered(self.jobs)
                .try_collect()
                .await?;
            let object = &parts.first().context("empty download plan")?.0;
            ensure!(
                parts.iter().all(|(o, _)| o == object),
                "object changed between range requests"
            );
            let bytes = parts.iter().map(|(_, n)| *n).sum::<u64>();
            ensure!(
                temp.as_file().metadata()?.len() == bytes,
                "output size mismatch"
            );
            let format = src.format;
            let expected_run = src.expected_run;
            let (temp, blake3) = tokio::task::spawn_blocking(move || -> Result<_> {
                let temp = artifact::normalize(temp, format)?;
                if let Some(expected) = expected_run {
                    let mut header = [0; 36];
                    std::io::Read::read_exact(&mut temp.reopen()?, &mut header)?;
                    artifact::check_run(&header, expected)?;
                }
                let hash = artifact::hash(temp.path())?;
                Ok((temp, hash))
            })
            .await??;

            (
                temp,
                blake3,
                Object {
                    bytes: object.bytes,
                    etag: object.etag.clone(),
                },
            )
        };
        let mut source = src.clone();
        // Avoid putting signed query strings or embedded credentials in receipts.
        source.url = redact(&source.url)?;
        source.index = source.index.as_deref().map(redact).transpose()?;
        let receipt = Receipt {
            source_id: src.id(),
            source,
            pattern: opts.pattern.clone(),
            plan,
            bytes: temp.as_file().metadata()?.len(),
            remote_bytes: object.bytes,
            etag: object.etag,
            blake3,
            retrieved_at: Utc::now(),
        };
        Ok((temp, receipt))
    }

    pub(crate) fn reservation(&self, bytes: u64) -> Result<Reservation<'_>> {
        let r = Reservation {
            budget: self.budget.as_deref(),
            reserved: Mutex::new(0),
        };
        r.grow(bytes)?;
        Ok(r)
    }

    pub async fn fetch(
        &self,
        sources: &[Source],
        path: impl AsRef<Path>,
        opts: &Download,
    ) -> Result<Saved> {
        let path = path.as_ref().to_owned();
        ensure!(!sources.is_empty(), "no sources specified");
        opts.validate()?;
        if !opts.overwrite && path.try_exists()? {
            let local = path.clone();
            let receipt = tokio::task::spawn_blocking(move || verify(local)).await??;
            ensure!(
                receipt.pattern == opts.pattern
                    && sources.iter().any(|s| s.id() == receipt.source_id),
                "existing output belongs to a different request, choose a new path or use --overwrite"
            );
            check_limit(receipt.bytes, opts.max_bytes)?;
            return Ok(Saved {
                path,
                cached: true,
                receipt,
            });
        }
        ensure!(!opts.offline, "file unavailable offline");
        ensure!(
            opts.max_bytes.is_some() || sources.iter().all(|s| s.format != Format::Tar),
            "large model archive, use archive to select one member or specify an explicit download byte limit"
        );
        ensure!(
            opts.max_bytes.is_some() || sources.iter().all(|s| s.format != Format::GzipNetcdf),
            "large WRF archive, use nc for selected variables or specify an explicit download byte limit"
        );
        ensure!(
            opts.max_bytes.is_some() || sources.iter().all(|s| s.format != Format::Arl),
            "large ARL grid, use arl for point reads or specify an explicit download byte limit"
        );
        ensure!(
            opts.max_bytes.is_some() || sources.iter().all(|s| s.format != Format::Ndfd),
            "use ndfd for point reads or specify an explicit download byte limit"
        );
        if opts.overwrite {
            for target in [&path, &artifact::receipt_path(&path)] {
                if let Some(info) = target
                    .try_exists()?
                    .then(|| target.symlink_metadata())
                    .transpose()?
                {
                    ensure!(
                        info.is_file() && !info.permissions().readonly(),
                        "cannot replace {} with a regular file",
                        target.display()
                    );
                }
            }
        }
        ensure!(
            opts.overwrite || !artifact::receipt_path(&path).try_exists()?,
            "existing receipt at output path"
        );
        fs::create_dir_all(artifact::parent(&path)).await?;
        let mut failed = vec![];
        for s in sources {
            let reservation = self.reservation(0)?;
            match self.attempt(s, &path, opts, &reservation).await {
                Ok((file, receipt)) => {
                    reservation.grow(receipt.bytes)?;
                    artifact::publish(file, &path, &receipt, opts.overwrite)?;
                    reservation.commit(receipt.bytes);
                    return Ok(Saved {
                        path,
                        cached: false,
                        receipt,
                    });
                }
                Err(e) => failed.push(format!("{} - {e:#}", s.name)),
            }
        }
        Err(errors("download", failed))
    }
}

pub(crate) fn redact(raw: &str) -> Result<String> {
    let mut url = reqwest::Url::parse(raw)?;
    url.set_query(None);
    url.set_fragment(None);
    let _ = url.set_password(None);
    let _ = url.set_username("");
    Ok(url.to_string())
}
