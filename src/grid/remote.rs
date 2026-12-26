//! Bounded in-memory reads of selected GRIB messages.
use super::{FieldSamples, Location, Metadata, Profile, metadata, profile, sample_fields};
use crate::{Client, Format, Source, artifact, client::redact};
use anyhow::{Context, Result, bail, ensure};
use futures_util::{StreamExt, TryStreamExt, stream};
use grib_reader::GribFile;
use serde::Serialize;
use std::io::Cursor;

/// Select indexed fields or walk message headers on a file without an index.
#[derive(Clone, Copy, Debug)]
pub enum Selection<'a> {
    /// Regular expression matched against the provider's complete inventory.
    Fields(&'a str),
    /// One-based physical message, including all its subfields. At most 128.
    Message(usize),
}

#[derive(Debug, Serialize)]
pub struct Transfer {
    pub source: String,
    pub url: String,
    pub object_bytes: u64,
    pub validator: Option<String>,
    /// Successful data payload including skipped message headers. Index
    /// metadata and probes made during run discovery are separate.
    pub bytes: u64,
    pub requests: usize,
    /// Pessimistic bytes reserved for earlier mirrors that failed.
    pub prior_reserved_bytes: u64,
    pub matched_fields: Option<usize>,
    pub message: Option<usize>,
}

/// An in-memory GRIB subset. Each operation reuses the same encoded messages.
pub struct Remote {
    pub transfer: Transfer,
    pub(super) file: GribFile,
}

impl Remote {
    pub fn inspect(&self) -> Vec<Metadata> {
        self.file.messages().map(|m| metadata(&m)).collect()
    }
    pub fn sample_many(&self, locations: &[Location]) -> Result<Vec<FieldSamples>> {
        sample_fields(&self.file, locations)
    }
    pub fn profile(&self, lat: f64, lon: f64) -> Result<Profile> {
        profile::from_file(&self.file, lat, lon)
    }
}

impl Transfer {
    pub(super) fn new(src: &Source, prior_reserved_bytes: u64) -> Result<Self> {
        Ok(Self {
            source: src.name.clone(),
            url: redact(&src.url)?,
            object_bytes: 0,
            validator: None,
            bytes: 0,
            requests: 0,
            prior_reserved_bytes,
            matched_fields: None,
            message: None,
        })
    }
    pub(super) fn accept(&mut self, size: u64, tag: Option<String>, bytes: usize) -> Result<()> {
        if self.requests == 0 {
            self.object_bytes = size;
            self.validator = tag;
        } else {
            ensure!(
                self.validator.is_some(),
                "missing object validator for multi-range GRIB read"
            );
            ensure!(
                self.object_bytes == size && self.validator == tag,
                "GRIB object changed between requests"
            );
        }
        self.requests += 1;
        self.bytes += bytes as u64;
        Ok(())
    }
}

pub(super) fn reserve(left: &mut u64, n: u64) -> Result<()> {
    ensure!(
        n <= *left,
        "GRIB read needs {n} bytes with {left} remaining under transfer limit"
    );
    *left -= n;
    Ok(())
}

fn check(data: &[u8]) -> Result<()> {
    artifact::validate_grib(&mut Cursor::new(data), data.len() as u64)
}

impl Client {
    /// Read a half-degree GEFS pressure column from the complementary A and B
    /// products. Both transfers, including failed mirror reservations, share one cap.
    pub async fn gefs_profile(
        &self,
        query: &crate::Query,
        mirror: Option<&str>,
        lat: f64,
        lon: f64,
        max_bytes: u64,
    ) -> Result<(Profile, [Transfer; 2])> {
        crate::location::coordinates(lat, lon)?;
        let q = query.normalized()?;
        ensure!(
            q.model == "gefs"
                && matches!(q.product.as_str(), "atmos.5" | "atmos.5b")
                && !matches!(q.member.as_str(), "mean" | "avg" | "spread" | "spr"),
            "GEFS paired profiles require a single half-degree member"
        );
        let sources = |product: &str| -> Result<Vec<Source>> {
            let mut sources = q.clone().product(product).resolve()?;
            if let Some(name) = mirror {
                sources.retain(|s| s.name == name);
                ensure!(!sources.is_empty(), "no such GEFS mirror: {name}");
            }
            Ok(sources)
        };
        let fields = Selection::Fields(r":(HGT|TMP|RH|SPFH|UGRD|VGRD):[0-9]+ mb:");
        let a = self.grib(&sources("atmos.5")?, fields, max_bytes).await?;
        let remaining = max_bytes - a.transfer.prior_reserved_bytes - a.transfer.bytes;
        let b = self.grib(&sources("atmos.5b")?, fields, remaining).await?;
        let column = profile::from_files(&[&a.file, &b.file], lat, lon)?;
        Ok((column, [a.transfer, b.transfer]))
    }

    /// Retrieve a GRIB subset without touching disk. The shared payload budget
    /// across mirrors is at most 128 MiB. A failed request retains its reservation.
    /// A multi-request read requires matching object size and ETag or Last-Modified.
    pub async fn grib(
        &self,
        sources: &[Source],
        selection: Selection<'_>,
        max_bytes: u64,
    ) -> Result<Remote> {
        ensure!(!sources.is_empty(), "missing GRIB source");
        ensure!(
            (1..=134_217_728).contains(&max_bytes),
            "GRIB transfer limit must be 1 to 134217728 bytes"
        );
        match selection {
            Selection::Message(n) => ensure!((1..=128).contains(&n), "message must be 1 to 128"),
            Selection::Fields(s) => ensure!(!s.trim().is_empty(), "empty match pattern"),
        }
        let mut left = max_bytes;
        let mut errors = Vec::new();
        for src in sources {
            let prior = max_bytes - left;
            match self.grib_mirror(src, selection, &mut left, prior).await {
                Ok(remote) => return Ok(remote),
                Err(e) => errors.push(format!("{} - {e:#}", src.name)),
            }
            if left == 0 {
                break;
            }
        }
        bail!("GRIB read failed\n{}", errors.join("\n"))
    }

    /// Read one GRIB message inside a regular file in an uncompressed tar.
    /// The payload limit includes the tar header and all skipped GRIB headers.
    pub async fn tar_grib(
        &self,
        src: &Source,
        offset: u64,
        number: usize,
        max_bytes: u64,
    ) -> Result<(crate::archive::Entry, Remote)> {
        ensure!((1..=128).contains(&number), "message must be 1 to 128");
        ensure!(
            (532..=134_217_728).contains(&max_bytes),
            "archive GRIB budget must be 532 to 134217728 bytes"
        );
        let page = self.tar_list(src, offset, 1).await?;
        let entry = page
            .files
            .into_iter()
            .next()
            .context("selected offset is not a regular tar file")?;
        let start = entry
            .offset
            .checked_add(512)
            .context("invalid tar offset")?;
        let end = start
            .checked_add(entry.bytes)
            .context("tar member size overflow")?;
        ensure!(end <= page.archive_bytes, "tar member exceeds archive");
        let mut left = max_bytes - page.header_bytes;
        let mut transfer = Transfer::new(src, 0)?;
        transfer.accept(page.archive_bytes, page.validator, 512)?;
        let data = self
            .read_message(
                &src.url,
                number,
                &mut transfer,
                &mut left,
                false,
                Some(start..end),
            )
            .await?;
        let file = GribFile::from_bytes(data)?;
        ensure!(file.message_count() > 0, "no decodable GRIB fields");
        Ok((entry, Remote { transfer, file }))
    }

    async fn read_message(
        &self,
        url: &str,
        n: usize,
        transfer: &mut Transfer,
        left: &mut u64,
        wmo: bool,
        bounds: Option<std::ops::Range<u64>>,
    ) -> Result<Vec<u8>> {
        transfer.message = Some(n);
        let mut pos = bounds.as_ref().map_or(0, |r| r.start);
        let mut current = 1;
        // WMO headings occupy 21 or 34 bytes. Paired components can share a heading.
        let prefix = if wmo { 50u64 } else { 16 };
        loop {
            if let Some(bound) = &bounds {
                ensure!(
                    bound.end.saturating_sub(pos) >= prefix,
                    "message header exceeds tar member"
                );
            }
            reserve(left, prefix)?;
            let (raw, size, tag) = self
                .read_window(
                    url,
                    pos,
                    pos.checked_add(prefix - 1).context("invalid GRIB offset")?,
                    false,
                )
                .await?;
            transfer.accept(size, tag, raw.len())?;
            let mut header = if wmo {
                let payload = artifact::bulletin_payload(&raw)?;
                pos += (raw.len() - payload.len()) as u64;
                payload.to_vec()
            } else {
                raw
            };
            let size = bounds.as_ref().map_or(size, |b| b.end);
            let len = artifact::message_size(header[..16].try_into()?, pos, size)?;
            let have = header.len() as u64;
            ensure!(len > have, "invalid GRIB length in bulletin");
            if current == n {
                reserve(left, len - have)?;
                let (body, size, tag) = self
                    .read_window(url, pos + have, pos + len - 1, false)
                    .await?;
                transfer.accept(size, tag, body.len())?;
                header.extend_from_slice(&body);
                check(&header)?;
                return Ok(header);
            }
            pos += len;
            ensure!(
                size - pos >= 20,
                "no message {n}, object ends after message {current}"
            );
            current += 1;
        }
    }

    async fn grib_mirror(
        &self,
        src: &Source,
        selection: Selection<'_>,
        left: &mut u64,
        prior_reserved_bytes: u64,
    ) -> Result<Remote> {
        ensure!(
            src.format == Format::Grib
                || (src.format == Format::Wmo && src.index.is_some())
                || ((matches!(src.format, Format::ZipGrib | Format::Bzip2 | Format::Ndfd)
                    || (src.format == Format::Wmo && src.expected_run.is_some()))
                    && matches!(selection, Selection::Message(_))),
            "expected GRIB or a supported compressed GRIB source with --message, got {:?}",
            src.format
        );
        let mut transfer = Transfer::new(src, prior_reserved_bytes)?;
        let url = self.asset(src).await?;
        let mut data = match selection {
            Selection::Fields(pattern) => {
                let plan = self.index(src).await?.plan(pattern)?;
                ensure!(
                    plan.ranges.len() <= 128,
                    "more than 128 GRIB ranges, narrow the match"
                );
                transfer.matched_fields = Some(plan.matches);
                // For a trailing open range read its first header once. Retain
                // those bytes so an exact payload budget also works at EOF.
                let mut prefix = Vec::new();
                let total = if let Some(bytes) = plan.bytes {
                    bytes
                } else {
                    let start = plan.ranges.last().context("empty GRIB plan")?.start;
                    reserve(left, 16)?;
                    let (header, size, tag) = self
                        .read_window(
                            &url,
                            start,
                            start.checked_add(15).context("invalid last offset")?,
                            false,
                        )
                        .await?;
                    transfer.accept(size, tag, header.len())?;
                    artifact::message_size(header.as_slice().try_into()?, start, size)?;
                    prefix = header;
                    plan.bytes_for_object(size)?
                };
                reserve(left, total - prefix.len() as u64)?;
                let mut result = Vec::new();
                let mut removed = 0;
                let size = transfer.object_bytes;
                let url = &url;
                let mut parts = stream::iter(plan.ranges)
                    .map(|range| async move {
                        let (start, end) = match range.end {
                            Some(end) => (range.start, end),
                            None => (range.start + 16, size - 1),
                        };
                        let (bytes, size, tag) = self.read_window(url, start, end, false).await?;
                        Ok::<_, anyhow::Error>((range.end.is_none(), bytes, size, tag))
                    })
                    .buffered(4);
                while let Some((trailing, bytes, size, tag)) = parts.try_next().await? {
                    transfer.accept(size, tag, bytes.len())?;
                    let begin = result.len();
                    if begin == 0 && !trailing {
                        result = bytes;
                    } else {
                        if trailing {
                            result.append(&mut prefix);
                        }
                        result.extend_from_slice(&bytes);
                    }
                    // Don't let a malformed message spill over a gap between ranges.
                    if src.format == Format::Wmo {
                        let retained = artifact::unpack_bulletins(&mut result[begin..])?;
                        removed += result.len() - begin - retained;
                        result.truncate(begin + retained);
                    } else {
                        check(&result[begin..])?;
                    }
                }
                ensure!(
                    (result.len() + removed) as u64 == total,
                    "wrong GRIB selection size"
                );
                result
            }
            Selection::Message(n) if src.format == Format::Ndfd => {
                let (report, body) =
                    super::sparse::bulletin_message(self, src, left, prior_reserved_bytes, n)
                        .await?;
                transfer = report;
                check(&body)?;
                body
            }
            Selection::Message(n) if src.format == Format::ZipGrib => {
                let budget = *left;
                reserve(left, budget)?;
                let z = self.zip_payload(src, budget).await?;
                *left = budget - z.bytes;
                transfer.accept(z.object_bytes, z.validator, z.bytes as usize)?;
                transfer.requests = z.requests;
                transfer.message = Some(n);
                let mut start = 0;
                let mut end = 0;
                for _ in 0..n {
                    start = end;
                    let header = z
                        .data
                        .get(start..start + 16)
                        .context("message outside ZIP member")?;
                    end += artifact::message_size(
                        header.try_into()?,
                        start as u64,
                        z.data.len() as u64,
                    )? as usize;
                }
                z.data[start..end].to_vec()
            }
            Selection::Message(n) if src.format == Format::Bzip2 => {
                ensure!(
                    !src.single_message || n == 1,
                    "this product has one GRIB message"
                );
                transfer.message = Some(n);
                super::compressed::message(self, &url, n, &mut transfer, left).await?
            }
            Selection::Message(n) if src.generated => {
                ensure!(
                    src.single_message && n == 1,
                    "generated GRIB grids require message 1"
                );
                transfer.message = Some(n);
                let budget = *left;
                reserve(left, budget)?;
                let body = self
                    .bounded_body(&url, None, budget as usize, "generated GRIB response")
                    .await?;
                let size = body.len() as u64;
                *left = budget - size;
                transfer.accept(size, None, body.len())?;
                let header = body.get(..16).context("truncated generated GRIB header")?;
                ensure!(
                    artifact::message_size(header.try_into()?, 0, size)? == size,
                    "expected a single generated GRIB message"
                );
                check(&body)?;
                body
            }
            Selection::Message(n) if src.single_message => {
                ensure!(n == 1, "this product has one GRIB message");
                transfer.message = Some(n);
                let initial = (*left).min(128 * 1024);
                ensure!(initial >= 20, "GRIB transfer limit too small for a message");
                reserve(left, initial)?;
                let (mut bytes, size, tag) = self.read_window(&url, 0, initial - 1, true).await?;
                transfer.accept(size, tag, bytes.len())?;
                *left += initial - bytes.len() as u64;
                let header = bytes.get(..16).context("truncated single-message file")?;
                ensure!(
                    artifact::message_size(header.try_into()?, 0, size)? == size,
                    "expected one GRIB message"
                );
                if size > initial {
                    reserve(left, size - initial)?;
                    let (rest, total, tag) =
                        self.read_window(&url, initial, size - 1, false).await?;
                    transfer.accept(total, tag, rest.len())?;
                    bytes.extend(rest);
                }
                check(&bytes)?;
                bytes
            }
            Selection::Message(n) => {
                self.read_message(
                    &url,
                    n,
                    &mut transfer,
                    left,
                    src.format == Format::Wmo,
                    None,
                )
                .await?
            }
        };
        if let Some(expected) = src.expected_run {
            artifact::check_run(&data, expected)?;
        }
        if src.name == "msc" && src.url.contains("/model_cansips/") {
            super::seasonal::prepare(&mut data);
        }
        let file = GribFile::from_bytes(data)?;
        ensure!(file.message_count() > 0, "no decodable GRIB fields");
        Ok(Remote { transfer, file })
    }
}

#[tokio::test]
#[ignore = "live NOAA timing and parity check for complex packing"]
async fn time_complex_cells() -> Result<()> {
    use super::{cell_value, complex, locate, projected1};
    use std::{hint::black_box, time::Instant};
    let client = Client::new(2)?;
    for (model, lat, lon) in [
        ("gfs", 40.7, -74.),
        ("hrrr", 32.78, -96.8),
        ("nam", 35.2, -97.4),
        ("gefs", 14.6, 120.98),
    ] {
        let q = crate::Query::new(model, "2025-01-01T00:00:00Z".parse()?, 3);
        let remote = client
            .grib(
                &q.resolve()?,
                Selection::Fields(":TMP:2 m above ground:"),
                4_194_304,
            )
            .await?;
        let msg = remote.file.messages().next().context("no field")?;
        let (nx, ny) = msg.grid_shape();
        let mut times = [Vec::new(), Vec::new()];
        for round in 0..32 {
            let mut result = [None, None];
            for mode in [round % 2, 1 - round % 2] {
                let start = Instant::now();
                let input = black_box(&msg);
                let (x, y, _, _) = locate(input, lat, lon)?;
                if mode == 0 {
                    result[mode] = cell_value(&projected1::values(input)?, nx, x, y)?;
                } else {
                    ensure!(
                        complex::local(input, [(x, y)], |_, v| result[mode] = v)?,
                        "unsupported complex field"
                    );
                }
                black_box(result[mode]);
                if round > 0 {
                    times[mode].push(start.elapsed().as_secs_f64() * 1e6);
                }
            }
            ensure!(
                result[0].is_some() && result[0] == result[1],
                "{model} point results disagree"
            );
        }
        let [full, grouped] = times.map(|mut samples| {
            samples.sort_by(f64::total_cmp);
            samples[15]
        });
        println!(
            "{model} {nx}x{ny}, full {full:.2} us, grouped {grouped:.2} us, {:.2}x",
            full / grouped
        );
    }
    Ok(())
}

#[tokio::test]
#[ignore = "live CHMI timing check, set OXINWP_ALADIN_RUN to a published RFC 3339 cycle"]
async fn time_packed_cell() -> Result<()> {
    use super::{cell_value, locate, packed::Values, projected1};
    use std::{hint::black_box, time::Instant};
    let q = crate::Query::new("aladin", std::env::var("OXINWP_ALADIN_RUN")?.parse()?, 0)
        .product("pressure");
    let remote = Client::new(1)?
        .grib(&q.resolve()?, Selection::Message(1), 4_194_304)
        .await?;
    let msg = remote.file.messages().next().context("no field")?;
    ensure!(
        matches!(Values::new(&msg)?, Values::Simple { .. }),
        "requires dense simple packing"
    );
    let (nx, ny) = projected1::shape(&msg);
    let mut micros = [vec![], vec![]];
    for round in 0..32 {
        let mut result = [None, None];
        for mode in [round % 2, 1 - round % 2] {
            let start = Instant::now();
            let input = black_box(&msg);
            let (x, y, _, _) = locate(input, 50.08, 14.43)?;
            let (width, _) = projected1::shape(input);
            result[mode] = black_box(if mode == 0 {
                cell_value(&projected1::values(input)?, width, x, y)?
            } else {
                Values::new(input)?.cell(width, x, y)?
            });
            if round != 0 {
                micros[mode].push(start.elapsed().as_secs_f64() * 1e6);
            }
        }
        ensure!(
            result[0].is_some() && result[0] == result[1],
            "point results disagree"
        );
    }
    let [full, direct] = micros.map(|mut t| {
        t.sort_by(f64::total_cmp);
        t[15]
    });
    println!(
        "{nx}x{ny}, full {full:.2} us, direct {direct:.2} us, {:.1}x",
        full / direct
    );
    Ok(())
}
