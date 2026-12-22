//! A batch preview follows the same object grouping as a download. Only
//! provider metadata, short probes and any existing local files are read.
use crate::batch::{BatchFile, Request};
use anyhow::{Context, Result, bail, ensure};
use futures_util::{StreamExt, TryStreamExt, stream};
use oxidize_nwp::{Client, Download, Source, receipt_path};
use serde::Serialize;
use std::path::PathBuf;

#[derive(Debug, Serialize)]
pub(super) struct Estimate {
    pub hours: Vec<u16>,
    pub requests: Vec<Request>,
    pub source: String,
    pub path: PathBuf,
    pub cached: bool,
    pub new_bytes: Option<u64>,
}

#[derive(Debug, Serialize)]
pub(super) struct Preview {
    pub files: Vec<Estimate>,
    pub known_bytes: u64,
    pub unknown_sizes: usize,
    pub within_limits: Option<bool>,
}

async fn size(c: &Client, s: &Source, pattern: Option<&str>) -> Result<Option<u64>> {
    if let Some(pattern) = pattern {
        ensure!(s.index.is_some(), "source has no field index");
        let (_, inv) = c.inventory(std::slice::from_ref(s)).await?;
        let plan = inv.plan(pattern)?;
        let object = c.probe(s).await?;
        ensure!(object.ranges, "source ignored range request");
        return match object.bytes {
            Some(n) => Ok(Some(plan.bytes_for_object(n)?)),
            None => Ok(plan.bytes),
        };
    }
    Ok(c.probe(s).await?.bytes)
}

async fn estimate(c: &Client, file: &BatchFile, opts: &Download) -> Result<Estimate> {
    let entry = |source: String, cached, new_bytes| Estimate {
        hours: file.hours.clone(),
        requests: file.requests.clone(),
        path: file.path.clone(),
        source,
        cached,
        new_bytes,
    };
    if opts.offline || (!opts.overwrite && file.path.try_exists()?) {
        // Offline fetch only verifies the existing receipt and checksum.
        let offline = Download {
            offline: true,
            ..opts.clone()
        };
        let saved = c.fetch(&file.sources, &file.path, &offline).await?;
        return Ok(entry(saved.receipt.source.name, true, Some(0)));
    }
    ensure!(
        opts.overwrite || !receipt_path(&file.path).try_exists()?,
        "existing receipt at output path"
    );
    let mut errors = vec![];
    for s in &file.sources {
        match size(c, s, opts.pattern.as_deref()).await {
            Ok(bytes) => return Ok(entry(s.name.clone(), false, bytes)),
            Err(e) => errors.push(format!("{} - {e:#}", s.name)),
        }
    }
    bail!("cannot estimate {}\n{}", file.label(), errors.join("\n"))
}

fn summarize(files: Vec<Estimate>, per_file: Option<u64>, total: u64) -> Result<Preview> {
    let mut known_bytes = 0u64;
    let mut unknown_sizes = 0;
    let mut over = false;
    for row in &files {
        if let Some(n) = row.new_bytes {
            known_bytes = known_bytes.checked_add(n).context("batch size overflow")?;
            over |= per_file.is_some_and(|limit| n > limit);
        } else {
            unknown_sizes += 1;
        }
    }
    over |= total > 0 && known_bytes > total;
    let within_limits = if over {
        Some(false)
    } else if unknown_sizes != 0 {
        None
    } else {
        Some(true)
    };
    Ok(Preview {
        files,
        known_bytes,
        unknown_sizes,
        within_limits,
    })
}

pub(super) async fn batch(
    c: &Client,
    tasks: &[BatchFile],
    opts: &Download,
    total: u64,
    jobs: usize,
) -> Result<Preview> {
    let files = stream::iter(tasks)
        .map(|file| estimate(c, file, opts))
        .buffered(jobs)
        .try_collect()
        .await?;
    summarize(files, opts.max_bytes, total)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(size: Option<u64>) -> Estimate {
        Estimate {
            hours: vec![0],
            requests: vec![],
            path: "gfs".into(),
            source: "test".into(),
            cached: false,
            new_bytes: size,
        }
    }
    #[test]
    fn check_both_limits_and_report_unknown_sizes() {
        let result = |one, total| {
            summarize(vec![row(Some(6)), row(Some(4))], Some(one), total)
                .unwrap()
                .within_limits
        };
        assert_eq!(result(6, 10), Some(true));
        assert_eq!(result(6, 9), Some(false));
        assert_eq!(result(5, 0), Some(false));
        assert_eq!(
            summarize(vec![row(None)], None, 100).unwrap().within_limits,
            None
        );
        assert!(summarize(vec![row(Some(u64::MAX)), row(Some(1))], None, 0).is_err());
    }

    #[tokio::test]
    async fn missing_offline_preview_never_creates_parent() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("data").join("weather.grib");
        let files = [BatchFile {
            requests: vec![],
            hours: vec![0, 3],
            sources: vec![Source::new("local", "http://localhost/unused")],
            path: path.clone(),
        }];
        let opts = Download {
            offline: true,
            ..Default::default()
        };
        assert!(
            batch(&Client::new(1).unwrap(), &files, &opts, 100, 1)
                .await
                .is_err()
        );
        assert!(!path.parent().unwrap().exists());
    }
}
