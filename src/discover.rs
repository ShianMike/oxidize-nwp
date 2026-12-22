//! Read live directories. A provider can publish a new model or product before
//! it has a built-in query template. Discovered file URLs work with direct fetch.
use crate::Client;
use anyhow::{Context, Result, bail, ensure};
use chrono::{DateTime, Duration, DurationRound, NaiveDateTime, Utc};
use regex::Regex;
use reqwest::Url;
use serde::{Deserialize, Serialize};
mod thredds;

#[derive(Debug, Serialize)]
pub struct Entry {
    pub path: String,
    pub directory: bool,
    pub bytes: Option<u64>,
    pub url: String,
}
#[derive(Debug, Serialize)]
pub struct Listing {
    pub entries: Vec<Entry>,
    pub continuation: Option<String>,
}

/// An archived Level II volume. The timestamp is the scan start in UTC.
#[derive(Debug, Serialize)]
pub struct Volume {
    pub time: DateTime<Utc>,
    pub object: Entry,
}

fn scan_time(path: &str, station: &str) -> Option<DateTime<Utc>> {
    let stem = path.rsplit('/').next()?.strip_prefix(station)?;
    let name = stem.strip_suffix(".gz").unwrap_or(stem);
    let stamp = match name.split_at_checked(15)? {
        (stamp, "") => stamp,
        (stamp, other)
            if other.len() == 4
                && other.starts_with("_V")
                && other[2..].bytes().all(|b| b.is_ascii_digit()) =>
        {
            stamp
        }
        _ => return None,
    };
    Some(
        NaiveDateTime::parse_from_str(stamp, "%Y%m%d_%H%M%S")
            .ok()?
            .and_utc(),
    )
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Page {
    #[serde(default)]
    contents: Vec<Object>,
    #[serde(default)]
    common_prefixes: Vec<Folder>,
    next_continuation_token: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Object {
    key: String,
    size: u64,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Folder {
    prefix: String,
}

fn page(xml: &str, host: &str) -> Result<Listing> {
    let p: Page = quick_xml::de::from_str(xml)?;
    let mut entries = Vec::new();
    let mut add = |path: String, bytes: Option<u64>| -> Result<()> {
        let mut url = Url::parse(host)?;
        ensure!(
            !path.split('/').any(|s| s == ".." || s == "."),
            "unsafe object path"
        );
        url.set_path(&format!("{}{path}", url.path()));
        entries.push(Entry {
            path,
            directory: bytes.is_none(),
            bytes,
            url: url.to_string(),
        });
        Ok(())
    };
    for f in p.common_prefixes {
        add(f.prefix, None)?;
    }
    for item in p.contents {
        if !item.key.ends_with('/') {
            add(item.key, Some(item.size))?;
        }
    }
    Ok(Listing {
        entries,
        continuation: p.next_continuation_token,
    })
}

fn directory(body: &str, base: &str, prefix: &str) -> Result<Listing> {
    let root = Url::parse(base)?;
    let url = root.join(prefix)?;
    let links = Regex::new(r#"(?i)href=["']([^"']+)["']"#)?;
    let mut entries = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for cap in links.captures_iter(body) {
        let href = &cap[1];
        if href.starts_with(['?', '#']) {
            continue;
        }
        let Ok(child) = url.join(href) else { continue };
        if child.origin() != url.origin()
            || !child.path().starts_with(url.path())
            || child.path() == url.path()
            || href == "favicon.ico"
            || !seen.insert(child.as_str().to_owned())
        {
            continue;
        }
        let Some(path) = child.path().strip_prefix(root.path()) else {
            continue;
        };
        entries.push(Entry {
            path: path.into(),
            directory: path.ends_with('/'),
            bytes: None,
            url: child.to_string(),
        });
    }
    Ok(Listing {
        entries,
        continuation: None,
    })
}

impl Client {
    /// Resolve the most recent observed Level II scan at or before a UTC time.
    /// Look back at most three hours, crossing hour and date boundaries.
    pub async fn nexrad(&self, station: &str, at: DateTime<Utc>, within: u16) -> Result<Volume> {
        ensure!(
            station.len() == 4 && station.bytes().all(|b| b.is_ascii_alphanumeric()),
            "expected a four-character radar station such as KTLX"
        );
        ensure!(within <= 180, "maximum NEXRAD search is 180 minutes");
        let station = station.to_ascii_uppercase();
        let start = at
            .checked_sub_signed(Duration::minutes(i64::from(within)))
            .context("time out of range")?;
        let mut hour = at.duration_trunc(Duration::hours(1))?;
        loop {
            let prefix = format!(
                "{}/{station}/{station}{}",
                hour.format("%Y/%m/%d"),
                hour.format("%Y%m%d_%H")
            );
            let page = self.discover("nexrad", &prefix, None).await?;
            ensure!(
                page.continuation.is_none(),
                "incomplete hourly radar listing"
            );
            if let Some(volume) = page
                .entries
                .into_iter()
                .filter_map(|object| {
                    let time = scan_time(&object.path, &station)?;
                    (object.bytes? > 0 && (start..=at).contains(&time))
                        .then_some(Volume { time, object })
                })
                .max_by_key(|v| v.time)
            {
                return Ok(volume);
            }
            if hour <= start {
                break;
            }
            hour = hour
                .checked_sub_signed(Duration::hours(1))
                .context("time out of range")?;
        }
        bail!("no {station} Level II scan from {start} through {at}")
    }

    /// List one level of a public catalog. Use the continuation token for the
    /// next page in large object stores. S3 prefixes are literal and case sensitive.
    pub async fn discover(
        &self,
        provider: &str,
        prefix: &str,
        token: Option<&str>,
    ) -> Result<Listing> {
        if let Some(root) = thredds::root(provider) {
            ensure!(token.is_none(), "no pagination in this catalog");
            let url = thredds::endpoint(root, prefix)?;
            return thredds::parse(&self.text(url.as_str()).await?, &url);
        }
        let directory_root = match provider {
            "cpc" => Some(crate::catalog::cpc::ROOT),
            "godae" => Some(crate::catalog::godae::ROOT),
            "ready" => Some(crate::catalog::arl::READY),
            "mtarchive" => Some(crate::bufkit::ROOT),
            "hungaromet" => Some(crate::catalog::pannonian::HU),
            "arso" => Some(crate::catalog::pannonian::SI),
            "nomads" => Some("https://nomads.ncep.noaa.gov/pub/data/nccf/com/"),
            "msc" => Some("https://dd.weather.gc.ca/"),
            "cptec" => Some("https://dataserver.cptec.inpe.br/dataserver_modelos/"),
            "dwd" => Some("https://opendata.dwd.de/weather/nwp/v1/m/"),
            "dwd-rea" => Some(crate::catalog::reanalysis::ROOT),
            "italy" => Some(crate::catalog::italy::ROOT),
            "gmao" => Some(crate::catalog::nasa::ROOT),
            "chmi" => Some(crate::catalog::central::CHMI),
            "metie" => Some(crate::catalog::ireland::ROOT),
            "psl" => Some(crate::catalog::psl::ROOT),
            "jma" => Some("https://database.rish.kyoto-u.ac.jp/arch/jmadata/data/gpv/original/"),
            _ => None,
        };
        if let Some(base) = directory_root {
            ensure!(token.is_none(), "no pagination in this directory");
            ensure!(
                !prefix.starts_with('/')
                    && !prefix.contains("..")
                    && !prefix.contains(['?', '#', '\\']),
                "use a relative directory"
            );
            let mut p = prefix.to_string();
            if !p.is_empty() && !p.ends_with('/') {
                p.push('/');
            }
            let url = Url::parse(base)?.join(&p)?;
            ensure!(url.as_str().starts_with(base), "invalid directory path");
            if provider == "godae" && p.matches('/').count() == 2 {
                // A single current run has thousands of files. Read the
                // compact filename list instead of the HTML representation.
                let body = self.text(url.join("index.asc")?.as_str()).await?;
                let entries = body
                    .lines()
                    .filter_map(|line| {
                        let key = line.split_ascii_whitespace().last()?;
                        if !key.starts_with("US058G")
                            || !key
                                .bytes()
                                .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
                        {
                            return None;
                        }
                        Some(Entry {
                            path: format!("{p}{key}"),
                            url: format!("{url}{key}"),
                            directory: false,
                            bytes: None,
                        })
                    })
                    .collect::<Vec<_>>();
                ensure!(!entries.is_empty(), "no NAVGEM field names in index.asc");
                return Ok(Listing {
                    entries,
                    continuation: None,
                });
            }
            if provider == "hungaromet" {
                // Some directory captions use a legacy encoding. The grid links are ASCII.
                let body = self
                    .bounded_body(url.as_str(), None, 4 * 1024 * 1024, "HungaroMet directory")
                    .await?;
                return directory(&String::from_utf8_lossy(&body), base, &p);
            }
            return directory(&self.text(url.as_str()).await?, base, &p);
        }
        let host = match provider {
            "bom" => crate::catalog::australia::ROOT.into(),
            "smn" => crate::catalog::argentina::ROOT.into(),
            "eagle" => crate::catalog::eagle::ROOT.into(),
            "nosofs" => crate::catalog::ofs::AWS.into(),
            "dmi" => crate::catalog::denmark::ROOT.into(),
            "hirlam" => crate::catalog::central::FMI_SFC.into(),
            "hirlam-pl" => crate::catalog::central::FMI_PL.into(),
            "silam" => crate::catalog::central::SILAM.into(),
            "arl" => crate::catalog::arl::BUCKET.into(),
            "aiwp" => "https://noaa-oar-mlwp-data.s3.amazonaws.com/".into(),
            "ncei-store" => crate::catalog::archives::STORE.into(),
            "ndfd" => "https://noaa-ndfd-pds.s3.amazonaws.com/".into(),
            "om" => "https://openmeteo.s3.amazonaws.com/".into(),
            "wis2" => crate::catalog::wis::ROOT.into(),
            "weatherbench" => "https://storage.googleapis.com/weatherbench2/".into(),
            "ecmwf" => "https://ecmwf-forecasts.s3.eu-central-1.amazonaws.com/".into(),
            "nexrad" => "https://unidata-nexrad-level2.s3.amazonaws.com/".into(),
            "mrms" => "https://noaa-mrms-pds.s3.amazonaws.com/".into(),
            "rrfs-retro" => "https://noaa-rrfs-pds.s3.amazonaws.com/".into(),
            "rrfs" | "refs" => "https://noaa-rrfs-ops-pds.s3.amazonaws.com/".into(),
            "hafs" => "https://noaa-nws-hafs-pds.s3.amazonaws.com/".into(),
            "gfs" => "https://noaa-gfs-bdp-pds.s3.amazonaws.com/".into(),
            "cfs" => "https://noaa-cfs-pds.s3.amazonaws.com/".into(),
            "nam" => "https://noaa-nam-pds.s3.amazonaws.com/".into(),
            "hrrrzarr" => "https://hrrrzarr.s3.amazonaws.com/".into(),
            "hrrr" => "https://noaa-hrrr-bdp-pds.s3.amazonaws.com/".into(),
            "gefs" => "https://noaa-gefs-pds.s3.amazonaws.com/".into(),
            "ukmo" => {
                "https://met-office-atmospheric-model-data.s3.eu-west-2.amazonaws.com/".into()
            }
            "mf" => "https://meteofrance-pnt.s3.rbx.io.cloud.ovh.net/".into(),
            v if v.starts_with("s3://") => {
                let name = v.strip_prefix("s3://").context("missing bucket")?;
                ensure!(
                    (3..=63).contains(&name.len())
                        && name
                            .bytes()
                            .all(|v| v.is_ascii_lowercase() || v.is_ascii_digit() || v == b'-'),
                    "invalid bucket name"
                );
                format!("https://{name}.s3.amazonaws.com/")
            }
            _ => bail!(
                "unknown directory, try hungaromet, arso, nomads, mtarchive, cpc, godae, gdex, arl, ready, msc, cptec, dmi, dwd, dwd-rea, italy, jma, gmao, psl, ecmwf, mf, ukmo, chmi, metie, hirlam, hirlam-pl, silam, galicia, socib, metno, nci, nssl, ncei, ncei-store, cfs, nam, hrrrzarr, bom, smn, eagle, nosofs, aiwp, ndfd, om, weatherbench, wis2, gfs, gefs, hrrr, rrfs, rrfs-retro, hafs, nexrad, mrms or s3://BUCKET"
            ),
        };
        let mut url = Url::parse(&host)?;
        url.query_pairs_mut()
            .append_pair("list-type", "2")
            .append_pair("delimiter", "/")
            .append_pair("prefix", prefix);
        if let Some(token) = token {
            url.query_pairs_mut()
                .append_pair("continuation-token", token);
        }
        page(&self.text(url.as_str()).await?, &host)
    }

    // Include daily subdirectories for outlooks issued only once per month.
    pub(crate) async fn ndfd_files(&self, prefix: &str) -> Result<Listing> {
        let host = "https://noaa-ndfd-pds.s3.amazonaws.com/";
        let mut url = Url::parse(host)?;
        url.query_pairs_mut()
            .append_pair("list-type", "2")
            .append_pair("prefix", prefix);
        page(&self.text(url.as_str()).await?, host)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn level_two_scan_names() {
        for suffix in [".gz", "_V03.gz", "_V06"] {
            let time = scan_time(&format!("KTLX20250101_235907{suffix}"), "KTLX").unwrap();
            assert_eq!(time.to_rfc3339(), "2025-01-01T23:59:07+00:00");
        }
        for name in [
            "KTLX20250101_235907_V06_MDM",
            "KOUN20250101_235907_V06",
            "KTLX20250101_257907_V06",
        ] {
            assert!(scan_time(name, "KTLX").is_none());
        }
    }
    #[test]
    fn object_listing_and_escape() {
        let xml = r#"<ListBucketResult><Contents><Key>a/b&amp;c</Key><Size>12</Size></Contents><CommonPrefixes><Prefix>a/sub/</Prefix></CommonPrefixes><NextContinuationToken>xy==</NextContinuationToken></ListBucketResult>"#;
        let l = page(xml, "https://example.org/").unwrap();
        assert_eq!(l.entries.len(), 2);
        assert!(l.entries[0].directory);
        assert_eq!(l.entries[1].path, "a/b&c");
        assert_eq!(l.continuation.as_deref(), Some("xy=="));
        let gcs = page(xml, "https://example.org/bucket/").unwrap();
        assert_eq!(gcs.entries[0].url, "https://example.org/bucket/a/sub/");
    }
    #[test]
    fn directory_ignores_parent_and_offsite() {
        let html = r#"<a href="../">parent</a><a href="https://example.com/">other</a><a href="hi/">hi</a>"#;
        let l = directory(html, "https://example.org/", "dir/").unwrap();
        assert_eq!(l.entries.len(), 1);
        assert_eq!(l.entries[0].path, "dir/hi/");
    }
}
