//! Forecast soundings from the Iowa State archive. Each time block has its
//! own station metadata and a declared parameter layout. Keep native units.
use crate::Client;
use anyhow::{Context, Result, bail, ensure};
use chrono::{DateTime, Duration, NaiveDateTime, Timelike, Utc};
use serde::Serialize;
use std::collections::BTreeMap;
mod buz;

pub(crate) const ROOT: &str = "https://mtarchive.geol.iastate.edu/";
pub const MAX_FILE: usize = 8 * 1024 * 1024;
pub const MODELS: &[&str] = &["gfs", "hrrr", "nam", "nam4km", "rap", "rrfs", "ruc", "sref"];

/// The archive uses separate station files for each model initialization.
pub fn url(model: &str, run: DateTime<Utc>, station: &str) -> Result<String> {
    ensure!(
        MODELS.contains(&model),
        "unknown BUFKIT model, choose {}",
        MODELS.join(", ")
    );
    ensure!(
        (1..=12).contains(&station.len())
            && station
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'#' | b'-' | b'_')),
        "invalid BUFKIT station"
    );
    let scheduled = match model {
        "gfs" | "nam" | "nam4km" => run.hour().is_multiple_of(6),
        "sref" => run.hour() % 6 == 3,
        _ => true,
    };
    ensure!(
        scheduled && run.minute() == 0 && run.second() == 0 && run.nanosecond() == 0,
        "invalid {model} BUFKIT cycle"
    );
    let prefix = if model == "gfs" { "gfs3" } else { model };
    let ext = if model == "sref" { "buz" } else { "buf" };
    let name = station.to_ascii_lowercase().replace('#', "%23");
    Ok(format!(
        "{ROOT}{}/bufkit/{}/{model}/{prefix}_{name}.{ext}",
        run.format("%Y/%m/%d"),
        run.format("%H")
    ))
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Selection<'a> {
    pub hour: u16,
    /// Zero-based position in this file, a complete member label, or "mean".
    pub member: Option<&'a str>,
}

#[derive(Debug, Serialize)]
pub struct Member {
    pub index: usize,
    pub label: String,
    pub hours: Vec<u16>,
    pub fields: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Sounding {
    pub station: String,
    pub station_number: String,
    pub latitude: f64,
    pub longitude: f64,
    pub elevation_m: Option<f64>,
    pub member_index: usize,
    pub member: String,
    pub run: DateTime<Utc>,
    pub hour: u16,
    pub valid_time: DateTime<Utc>,
    pub parameters: BTreeMap<String, Option<f64>>,
    /// Field codes in the same order as the values of each level.
    pub fields: Vec<String>,
    /// Native BUFKIT units, with -9999 mapped to None.
    pub levels: Vec<Vec<Option<f64>>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Data {
    Inventory(Vec<Member>),
    Sounding(Box<Sounding>),
}

#[derive(Debug, Serialize)]
pub struct Transfer {
    pub url: String,
    pub object_bytes: u64,
    pub bytes: u64,
    pub requests: u64,
    pub validator: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub transfer: Transfer,
    #[serde(flatten)]
    pub data: Data,
}

fn numeric(token: &str) -> Result<Option<f64>> {
    let v = token.parse::<f64>().context("invalid BUFKIT value")?;
    ensure!(v.is_finite(), "nonfinite BUFKIT value");
    Ok((v != -9999.).then_some(v))
}

fn get<'a>(s: &'a str, key: &str) -> Result<&'a str> {
    let (_, v) = s
        .split_once(key)
        .with_context(|| format!("missing BUFKIT {key}"))?;
    v.trim_start()
        .strip_prefix('=')
        .and_then(|t| t.split_ascii_whitespace().next())
        .with_context(|| format!("missing BUFKIT value for {key}"))
}

fn parse_block(block: &str, member: &Member, hour: u16) -> Result<Sounding> {
    let first = member.fields.first().context("missing BUFKIT columns")?;
    let mut lines = block.lines().map(str::trim).filter(|s| !s.is_empty());
    let info = lines.next().context("missing station data")?;
    let location = lines.next().context("missing station location")?;
    let id = get(info, "STID")?;
    let station = if id == "STNM" {
        String::new()
    } else {
        id.to_owned()
    };
    let station_number = get(info, "STNM")?.to_owned();
    let valid_time = NaiveDateTime::parse_from_str(get(info, "TIME")?, "%y%m%d/%H%M")?.and_utc();
    let run = valid_time
        .checked_sub_signed(Duration::hours(hour.into()))
        .context("invalid sounding lead")?;
    let latitude = numeric(get(location, "SLAT")?)?.context("missing latitude")?;
    let longitude = numeric(get(location, "SLON")?)?.context("missing longitude")?;
    ensure!(
        (-90.0..=90.0).contains(&latitude) && (-180.0..=360.0).contains(&longitude),
        "invalid station coordinates"
    );
    let elevation_m = numeric(get(location, "SELV")?)?;
    let mut params = BTreeMap::new();
    let mut data = false;
    let mut field = 0;
    let mut levels = Vec::new();
    let mut row = Vec::new();
    for line in lines {
        if line.starts_with("STIM") {
            continue;
        }
        if line.starts_with("STN ") || line.starts_with("STN\t") {
            break;
        }
        if !data && line.split_ascii_whitespace().next() == Some(first.as_str()) {
            data = true;
        }
        let mut tokens = line.split_ascii_whitespace();
        if !data {
            while let Some(name) = tokens.next() {
                ensure!(
                    tokens.next() == Some("=") && params.len() < 256,
                    "invalid station parameter"
                );
                let v = numeric(tokens.next().context("missing station parameter")?)?;
                ensure!(
                    params.insert(name.to_string(), v).is_none(),
                    "duplicate station parameter"
                );
            }
            continue;
        }
        for token in tokens {
            if field < member.fields.len() {
                ensure!(
                    member.fields[field] == token,
                    "BUFKIT column header differs from SNPARM"
                );
                field += 1;
            } else {
                row.push(numeric(token)?);
                if row.len() == member.fields.len() {
                    ensure!(levels.len() < 2048, "too many BUFKIT levels");
                    levels.push(std::mem::take(&mut row));
                }
            }
        }
    }
    ensure!(
        row.is_empty() && !levels.is_empty(),
        "incomplete or empty pressure profile"
    );
    Ok(Sounding {
        station,
        station_number,
        latitude,
        longitude,
        elevation_m,
        member_index: member.index,
        member: member.label.clone(),
        run,
        hour,
        valid_time,
        parameters: params,
        fields: member.fields.clone(),
        levels,
    })
}

fn matches_member(value: Option<&str>, member: &Member) -> bool {
    let mean = member.label.eq_ignore_ascii_case("SREF ENS MEAN");
    match value {
        Some(v) if v.eq_ignore_ascii_case("mean") => mean,
        Some(v) => v.parse::<usize>().map_or_else(
            |_| member.label.eq_ignore_ascii_case(v),
            |n| n == member.index,
        ),
        None => mean || member.label == "deterministic",
    }
}

/// Parse a complete station file. Without a selection only the member,
/// lead and column inventory is built.
pub fn parse(bytes: &[u8], selection: Option<Selection<'_>>) -> Result<Data> {
    let mut selected = None;
    let members = scan(bytes, selection.map(|q| q.member), |block, member, hour| {
        if selection.is_some_and(|q| q.hour == hour) {
            selected = Some(parse_block(block, member, hour)?);
            return Ok(true);
        }
        Ok(false)
    })?;
    if let Some(p) = selected {
        return Ok(Data::Sounding(Box::new(p)));
    }
    if let Some(q) = selection {
        bail!(
            "no BUFKIT profile for hour {} and requested member, check --inventory",
            q.hour
        );
    }
    Ok(Data::Inventory(members))
}

/// One member's station profiles in ascending forecast hour.
#[derive(Debug, Serialize)]
pub struct Series {
    pub transfer: Transfer,
    pub soundings: Vec<Sounding>,
}

/// A user-supplied local BUFKIT text or BUZ archive. Never accesses the network.
pub struct StationFile {
    bytes: Vec<u8>,
    transfer: Transfer,
}
impl StationFile {
    pub fn open(path: impl AsRef<std::path::Path>, max_bytes: u64) -> Result<Self> {
        use std::io::Read;
        ensure!(
            (1..=MAX_FILE as u64).contains(&max_bytes),
            "BUFKIT limit must be 1..={MAX_FILE} bytes"
        );
        let path = std::path::absolute(path)?;
        ensure!(path.is_file(), "expected a local station file");
        let mut bytes = Vec::new();
        std::fs::File::open(&path)?
            .take(max_bytes + 1)
            .read_to_end(&mut bytes)?;
        let size = bytes.len() as u64;
        ensure!(size <= max_bytes, "station file exceeds {max_bytes} bytes");
        let url = reqwest::Url::from_file_path(&path)
            .map_err(|_| anyhow::anyhow!("invalid station path"))?;
        Ok(Self {
            bytes,
            transfer: Transfer {
                url: url.into(),
                object_bytes: size,
                bytes: size,
                requests: 0,
                validator: None,
            },
        })
    }
    pub fn read(self, selection: Option<Selection<'_>>) -> Result<Report> {
        Ok(Report {
            transfer: self.transfer,
            data: parse(&self.bytes, selection)?,
        })
    }
    pub fn series(self, member: Option<&str>, hours: &[u16]) -> Result<Series> {
        Ok(Series {
            transfer: self.transfer,
            soundings: parse_series(&self.bytes, member, hours)?,
        })
    }
}

/// Scan one decoded file once. Empty hours selects every available lead.
/// Reject duplicate and missing hours instead of silently shortening a series.
pub fn parse_series(bytes: &[u8], member: Option<&str>, hours: &[u16]) -> Result<Vec<Sounding>> {
    ensure!(hours.len() <= 2048, "too many hours");
    let mut remaining = hours
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<_>>();
    ensure!(remaining.len() == hours.len(), "duplicate requested hour");
    let mut rows = Vec::new();
    scan(bytes, Some(member), |block, m, hour| {
        if !hours.is_empty() && !remaining.remove(&hour) {
            return Ok(false);
        }
        let row = parse_block(block, m, hour)?;
        if let Some(first) = rows.first() {
            let first: &Sounding = first;
            ensure!(
                row.run == first.run
                    && row.station == first.station
                    && row.station_number == first.station_number
                    && row.member_index == first.member_index
                    && row.latitude == first.latitude
                    && row.longitude == first.longitude
                    && row.elevation_m == first.elevation_m,
                "mixed BUFKIT profiles"
            );
        }
        rows.push(row);
        Ok(false)
    })?;
    ensure!(
        !rows.is_empty(),
        "no matching BUFKIT profiles, check --inventory"
    );
    ensure!(
        remaining.is_empty(),
        "unavailable BUFKIT forecast hours {remaining:?}"
    );
    rows.sort_unstable_by_key(|p| p.hour);
    Ok(rows)
}

// Outer None inventories every member. Inner None selects the default
// deterministic member or SREF ensemble mean. Stop early only for singletons.
fn scan(
    bytes: &[u8],
    filter: Option<Option<&str>>,
    mut visit: impl FnMut(&str, &Member, u16) -> Result<bool>,
) -> Result<Vec<Member>> {
    ensure!(bytes.len() <= MAX_FILE, "station file exceeds 8 MiB");
    let inflated;
    let input = if bytes.starts_with(b"PK") {
        inflated = buz::unpack(bytes)?;
        &inflated[..]
    } else {
        bytes
    };
    let text = std::str::from_utf8(input).context("expected BUFKIT text or a BUZ file")?;
    let mut members = Vec::new();
    let mut sections = text.match_indices("SNPARM").peekable();
    while let Some((start, _)) = sections.next() {
        ensure!(members.len() < 128, "too many BUFKIT members");
        let label = text[..start]
            .trim_end()
            .lines()
            .next_back()
            .unwrap_or_default()
            .trim();
        ensure!(
            label.len() <= 160 && label.is_ascii(),
            "invalid BUFKIT member label"
        );
        let section = &text[start..sections.peek().map_or(text.len(), |&(pos, _)| pos)];
        let mut fields = Vec::new();
        for name in section
            .lines()
            .next()
            .context("empty BUFKIT header")?
            .split_once('=')
            .context("invalid SNPARM")?
            .1
            .trim()
            .split(';')
        {
            let name = name.trim();
            ensure!(
                fields.len() < 64
                    && (1..=16).contains(&name.len())
                    && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    && !fields.iter().any(|col| col == name),
                "invalid BUFKIT column name"
            );
            fields.push(name.to_string());
        }
        ensure!(
            fields.iter().any(|n| n == "PRES"),
            "missing pressure column"
        );
        let mut member = Member {
            index: members.len(),
            label: if label.is_empty() {
                "deterministic"
            } else {
                label
            }
            .to_owned(),
            hours: Vec::new(),
            fields,
        };
        if let Some(requested) = filter
            && !matches_member(requested, &member)
        {
            members.push(member);
            continue;
        }
        let profiles = section
            .split_once("\nSTN ")
            .map_or(section, |(part, _)| part);
        let mut markers = profiles.match_indices("\nSTID").peekable();
        while let Some((pos, _)) = markers.next() {
            let block = &profiles[pos + 1..markers.peek().map_or(profiles.len(), |&(end, _)| end)];
            let hour = get(block, "STIM")?
                .parse::<u16>()
                .context("invalid BUFKIT hour")?;
            ensure!(
                member.hours.len() < 2048 && !member.hours.contains(&hour),
                "duplicate or excessive BUFKIT hours"
            );
            member.hours.push(hour);
            if visit(block, &member, hour)? {
                return Ok(members);
            }
        }
        ensure!(
            !member.hours.is_empty(),
            "BUFKIT member contains no profiles"
        );
        members.push(member);
    }
    ensure!(!members.is_empty(), "missing BUFKIT SNPARM header");
    Ok(members)
}

// Only a following profile or surface table proves a record is complete.
fn complete_block(bytes: &[u8], hour: u16) -> Option<std::ops::Range<usize>> {
    let text = std::str::from_utf8(bytes).ok()?;
    let mut next = text.match_indices("\nSTID").peekable();
    while let Some((pos, _)) = next.next() {
        let end = next
            .peek()
            .map(|&(p, _)| p)
            .or_else(|| text[pos..].find("\nSTN ").map(|n| pos + n))?;
        if get(&text[pos..end], "STIM").ok()?.parse::<u16>().ok()? == hour {
            return Some(pos..end);
        }
    }
    None
}

// The text rows have variable length. Estimate the target offset from
// the first complete profile, then require the exact lead inside the
// resulting window. A miss falls back to reading the gaps in order.
fn seek_window(
    prefix: &[u8],
    url: &str,
    hour: u16,
    total: u64,
    left: u64,
) -> Option<(usize, u64, u64)> {
    if hour < 5 || left < 4096 {
        return None;
    }
    let first = complete_block(prefix, 0)?;
    let n = if hour > 120 && url.contains("/gfs/") {
        120 + (hour - 120) / 3
    } else {
        hour
    };
    let stride = first.len() as u64;
    let offset = first.start as u64 + u64::from(n) * stride;
    let length = (stride * 3 + offset / 11).min(left).min(total);
    let center = offset + stride / 2;
    let start = center.saturating_sub(length / 2).min(total - length);
    (start > prefix.len() as u64 && length >= stride).then_some((
        first.start,
        start,
        start + length,
    ))
}

impl Sounding {
    fn check_identity(&self, run: DateTime<Utc>, station: &str) -> Result<()> {
        let p = self;
        ensure!(
            p.run == run,
            "unexpected BUFKIT run {}, requested {run}",
            p.run
        );
        ensure!(
            p.station.is_empty()
                || p.station.eq_ignore_ascii_case(station)
                || p.station_number == station,
            "unexpected BUFKIT station {}",
            p.station
        );

        Ok(())
    }
}

impl Client {
    /// Retrieve the station file once and extract a complete time series or a set of hours.
    pub async fn bufkit_series(
        &self,
        model: &str,
        run: DateTime<Utc>,
        station: &str,
        member: Option<&str>,
        hours: &[u16],
        max_bytes: u64,
    ) -> Result<Series> {
        ensure!(
            (1..=MAX_FILE as u64).contains(&max_bytes),
            "BUFKIT limit must be 1..={MAX_FILE} bytes"
        );
        let url = url(model, run, station)?;
        let (bytes, total, validator) = self.read_window(&url, 0, max_bytes - 1, true).await?;
        ensure!(
            bytes.len() as u64 == total,
            "station file exceeds {max_bytes} bytes"
        );
        let soundings = parse_series(&bytes, member, hours)?;
        for p in &soundings {
            p.check_identity(run, station)?;
        }
        Ok(Series {
            transfer: Transfer {
                url,
                object_bytes: total,
                bytes: total,
                requests: 1,
                validator,
            },
            soundings,
        })
    }

    /// Read a sounding or list the contents of one archived station file.
    /// The byte cap covers all HTTP data ranges for this station.
    pub async fn bufkit(
        &self,
        model: &str,
        run: DateTime<Utc>,
        station: &str,
        selection: Option<Selection<'_>>,
        max_bytes: u64,
    ) -> Result<Report> {
        let url = url(model, run, station)?;
        let report = self.bufkit_read(url, selection, max_bytes).await?;
        if let Data::Sounding(p) = &report.data {
            p.check_identity(run, station)?;
        }
        Ok(report)
    }

    async fn bufkit_read(
        &self,
        url: String,
        selection: Option<Selection<'_>>,
        max_bytes: u64,
    ) -> Result<Report> {
        ensure!(
            (1..=MAX_FILE as u64).contains(&max_bytes),
            "BUFKIT limit must be 1..={MAX_FILE} bytes"
        );
        let partial = selection.filter(|_| !url.ends_with(".buz"));
        let first = match partial {
            Some(q) if q.hour < 5 => (8192 + u64::from(q.hour) * 4096).min(max_bytes),
            Some(_) => 8192.min(max_bytes),
            None => max_bytes,
        };
        let (mut bytes, total, tag) = self.read_window(&url, 0, first - 1, true).await?;
        let mut transfer = Transfer {
            url,
            object_bytes: total,
            bytes: bytes.len() as u64,
            requests: 1,
            validator: tag,
        };
        let mut pending = None;
        let length = loop {
            let have = bytes.len() as u64;
            if have == total {
                break bytes.len();
            }
            if let Some(q) = partial
                && let Some(span) = complete_block(&bytes, q.hour)
            {
                break span.end;
            }
            if pending.as_ref().is_some_and(|(start, _)| *start == have) {
                let (_, chunk): (_, Vec<u8>) = pending.take().unwrap();
                bytes.extend(chunk);
                continue;
            }
            let left = max_bytes - transfer.bytes;
            ensure!(left > 0, "BUFKIT selection exceeds {max_bytes} bytes");
            ensure!(
                transfer.validator.is_some(),
                "missing validator for multi-range BUFKIT read"
            );
            let seek = partial
                .filter(|_| transfer.requests == 1)
                .and_then(|q| seek_window(&bytes, &transfer.url, q.hour, total, left));
            let (start, end) = match seek {
                Some((_, start, end)) => (start, end),
                None => (
                    have,
                    pending
                        .as_ref()
                        .map_or(total, |(start, _)| *start)
                        .min(have + left)
                        .min(have * 2),
                ),
            };
            let (chunk, size, version) = self
                .read_window(&transfer.url, start, end - 1, false)
                .await?;
            ensure!(
                size == total && transfer.validator == version,
                "BUFKIT file changed while reading"
            );
            transfer.requests += 1;
            transfer.bytes += chunk.len() as u64;
            if let (Some((header, ..)), Some(q)) = (seek, partial) {
                if let Some(span) = complete_block(&chunk, q.hour) {
                    bytes.truncate(header);
                    bytes.extend_from_slice(&chunk[span]);
                    break bytes.len();
                }
                pending = Some((start, chunk));
            } else {
                bytes.extend(chunk);
            }
        };
        let member = selection.and_then(|s| s.member).map(str::to_owned);
        let hour = selection.map(|s| s.hour);
        let data = tokio::task::spawn_blocking(move || {
            parse(
                &bytes[..length],
                hour.map(|hour| Selection {
                    hour,
                    member: member.as_deref(),
                }),
            )
        })
        .await??;
        Ok(Report { transfer, data })
    }
}

#[cfg(feature = "grid")]
impl Sounding {
    /// Convert BUFKIT winds (knots from true north) to east/north m/s.
    /// Estimate specific humidity from dewpoint using the same saturation
    /// convention as the pressure-column diagnostics.
    pub fn profile(&self) -> Result<crate::grid::Profile> {
        use crate::grid::{PressureLevel, Profile};
        let mut levels = Vec::with_capacity(self.levels.len());
        for row in &self.levels {
            let get = |key: &str| {
                self.fields
                    .iter()
                    .position(|k| k == key)
                    .and_then(|i| row.get(i).copied().flatten())
            };
            let p = get("PRES")
                .filter(|x| *x > 0.)
                .context("missing BUFKIT pressure")?;
            let speed = get("SKNT").filter(|v| *v >= 0.).map(|k| k * 1852. / 3600.);
            let wind = if speed == Some(0.) {
                Some((0., 0.))
            } else {
                speed
                    .zip(get("DRCT").filter(|a| (0.0..=360.).contains(a)))
                    .map(|(s, d)| {
                        let (sin, cos) = d.to_radians().sin_cos();
                        (-s * sin, -s * cos)
                    })
            };
            let q = get("DWPC")
                .filter(|d| (-150.0..=100.).contains(d))
                .and_then(|td| {
                    let vapor = 6.112 * (17.67 * td / (td + 243.5)).exp();
                    (vapor < p).then_some(1000. * 0.622 * vapor / (p - 0.378 * vapor))
                });
            levels.push(PressureLevel {
                pressure_hpa: p,
                height_gpm: get("HGHT"),
                temperature_c: get("TMPC"),
                specific_humidity_g_kg: q,
                u_ms: wind.map(|v| v.0),
                v_ms: wind.map(|v| v.1),
                wind_speed_ms: speed,
                ..Default::default()
            });
        }
        Ok(Profile {
            latitude: self.latitude,
            longitude: self.longitude,
            reference_time: self.run.to_rfc3339(),
            valid_time: self.valid_time.to_rfc3339(),
            perturbation_number: None,
            levels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiny_http::{Header, Response, Server};

    fn fixture(extra: usize) -> String {
        let mut text = String::from("SNPARM = PRES;TMPC\nSTNPRM = SHOW\n");
        for h in 0..100 {
            let time = chrono::NaiveDate::from_ymd_opt(2025, 1, 1)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap()
                + Duration::hours(h);
            let padding = " ".repeat(350 + if h > 0 { extra } else { 0 });
            text.push_str(&format!("\nSTID = KORD STNM = 725300 TIME = {}\nSLAT = 41 SLON = -87 SELV = 196\nSTIM = {h:03}\n{padding}\nSHOW = -1\nPRES TMPC\n990 {h:03}\n850 -1\n",time.format("%y%m%d/%H%M")));
        }
        text
    }

    #[test]
    fn series_orders_leads_and_rejects_partial_or_mixed_results() {
        let data = fixture(0);
        let bytes = data.as_bytes();
        let all = parse_series(bytes, None, &[]).unwrap();
        assert_eq!(all.len(), 100);
        let subset = parse_series(bytes, Some("0"), &[99, 0, 2]).unwrap();
        assert_eq!(
            subset.iter().map(|p| p.hour).collect::<Vec<_>>(),
            [0, 2, 99]
        );
        assert_eq!(subset[2].levels[0][1], Some(99.));
        assert!(parse_series(bytes, None, &[0, 0]).is_err());
        assert!(parse_series(bytes, None, &[0, 101]).is_err());
        assert!(parse_series(bytes, Some("1"), &[]).is_err());
        assert!(parse_series(data.replacen("KORD", "KDEN", 1).as_bytes(), None, &[]).is_err());
    }

    #[tokio::test]
    async fn bufkit_seek_validates_target_budget_and_object_identity() {
        // Larger profiles after hour zero make the seek miss. Each byte in
        // the buffered window must still be used only once during fallback.
        for (extra, change, limit) in [
            (0, false, 32768),
            (400, false, 120000),
            (0, true, 32768),
            (400, false, 16384),
        ] {
            let bytes = fixture(extra).into_bytes();
            let server = Server::http("127.0.0.1:0").unwrap();
            let url = format!("http://{}/station.buf", server.server_addr());
            let (done, stop) = std::sync::mpsc::channel();
            let worker = std::thread::spawn(move || {
                let mut touched = vec![false; bytes.len()];
                let mut requests = 0;
                while matches!(stop.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty)) {
                    let Some(req) = server
                        .recv_timeout(std::time::Duration::from_millis(30))
                        .unwrap()
                    else {
                        continue;
                    };
                    let range = req
                        .headers()
                        .iter()
                        .find(|h| h.field.equiv("Range"))
                        .unwrap()
                        .value
                        .as_str();
                    let (from, to) = range
                        .strip_prefix("bytes=")
                        .unwrap()
                        .split_once('-')
                        .unwrap();
                    let a = from.parse::<usize>().unwrap();
                    let b = to.parse::<usize>().unwrap().min(bytes.len() - 1);
                    assert!(!touched[a..=b].contains(&true));
                    touched[a..=b].fill(true);
                    requests += 1;
                    let etag = if change && requests > 1 { "b" } else { "a" };
                    let response = Response::from_data(bytes[a..=b].to_vec())
                        .with_status_code(206)
                        .with_header(
                            Header::from_bytes(
                                "Content-Range",
                                format!("bytes {a}-{b}/{}", bytes.len()),
                            )
                            .unwrap(),
                        )
                        .with_header(Header::from_bytes("ETag", etag).unwrap());
                    req.respond(response).unwrap();
                }
                (requests, touched.iter().filter(|&&v| v).count() as u64)
            });
            let result = Client::new(1)
                .unwrap()
                .retries(0)
                .bufkit_read(
                    url,
                    Some(Selection {
                        hour: 70,
                        member: None,
                    }),
                    limit,
                )
                .await;
            done.send(()).unwrap();
            let (requests, bytes) = worker.join().unwrap();
            assert!(bytes <= limit);
            if change || limit == 16384 {
                let reason = result.unwrap_err().to_string();
                assert!(
                    reason.contains(if change { "changed" } else { "exceeds" }),
                    "{reason}"
                );
                continue;
            }
            let report = result.unwrap();
            assert_eq!(report.transfer.bytes, bytes);
            assert_eq!(report.transfer.requests, requests);
            assert_eq!(requests == 2, extra == 0);
            let Data::Sounding(s) = report.data else {
                panic!()
            };
            assert_eq!(s.hour, 70);
            assert_eq!(s.levels[0][1], Some(70.));
        }
    }
}
