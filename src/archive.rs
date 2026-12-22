//! Read individual files in remote, uncompressed tar containers. The path in a
//! header is only a label. Callers always provide the local destination.
use crate::{Client, Format, Receipt, Source, artifact, client::redact, receipt_path};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use std::{io::Write, path::Path};
use tempfile::NamedTempFile;

#[derive(Debug, Serialize)]
pub struct Entry {
    pub name: String,
    /// Header position, in bytes. Pass this to tar_extract.
    pub offset: u64,
    pub bytes: u64,
}

#[derive(Debug, Serialize)]
pub struct Page {
    pub files: Vec<Entry>,
    pub archive_bytes: u64,
    pub header_bytes: u64,
    pub next_offset: Option<u64>,
    pub validator: Option<String>,
}

fn octal(b: &[u8]) -> Result<u64> {
    Ok(u64::from_str_radix(
        std::str::from_utf8(b)?.trim_matches(['\0', ' ']),
        8,
    )?)
}
fn label(b: &[u8]) -> Result<&str> {
    let value = std::str::from_utf8(b.split(|&c| c == 0).next().unwrap_or_default())?;
    ensure!(
        !value.chars().any(char::is_control),
        "invalid archive label"
    );
    Ok(value)
}

pub(crate) fn header(h: &[u8]) -> Result<(String, u64, bool)> {
    ensure!(
        h.len() == 512 && &h[257..262] == b"ustar",
        "expected a ustar header"
    );
    let sum = h[..148]
        .iter()
        .chain(&h[156..])
        .map(|&c| u64::from(c))
        .sum::<u64>()
        + 8 * 32;
    ensure!(octal(&h[148..156])? == sum, "invalid tar checksum");
    let mut name = label(&h[..100])?.to_string();
    if h[262] == 0 {
        let prefix = label(&h[345..500])?;
        if !prefix.is_empty() {
            name = format!("{prefix}/{name}");
        }
    }
    ensure!(
        !name.is_empty()
            && !name.starts_with('/')
            && !name.contains(['\\', ':'])
            && !name.split('/').any(|s| s == ".."),
        "unsafe tar path"
    );
    ensure!(
        matches!(h[156], 0 | b'0' | b'5'),
        "unsupported archive entry type"
    );
    Ok((name, octal(&h[124..136])?, h[156] != b'5'))
}

impl Client {
    /// Inspect at most 64 headers without reading the file contents between them.
    pub async fn tar_list(&self, src: &Source, offset: u64, limit: usize) -> Result<Page> {
        ensure!(src.format == Format::Tar, "choose a tar archive");
        ensure!(
            offset.is_multiple_of(512) && (1..=64).contains(&limit),
            "expected an aligned offset and 1..64 headers"
        );
        let mut page = Page {
            files: Vec::new(),
            archive_bytes: 0,
            header_bytes: 0,
            next_offset: Some(offset),
            validator: None,
        };
        let mut pos = offset;
        for i in 0..limit {
            let end = pos.checked_add(511).context("tar offset overflow")?;
            let (h, total, tag) = self.read_window(&src.url, pos, end, false).await?;
            if i == 0 {
                ensure!(
                    total.is_multiple_of(512) && tag.is_some(),
                    "expected a block-aligned archive with an HTTP validator"
                );
                page.archive_bytes = total;
                page.validator = tag;
            } else {
                ensure!(
                    total == page.archive_bytes && tag == page.validator,
                    "archive changed while listing"
                );
            }
            page.header_bytes += 512;
            if h.iter().all(|c| *c == 0) {
                page.next_offset = None;
                break;
            }
            let (name, bytes, regular) = header(&h)?;
            if regular && bytes > 0 {
                page.files.push(Entry {
                    name,
                    bytes,
                    offset: pos,
                });
            }
            pos = pos
                .checked_add(512)
                .and_then(|start| start.checked_add(bytes.div_ceil(512) * 512))
                .context("tar size overflow")?;
            ensure!(pos <= total.saturating_sub(512), "truncated archive");
            page.next_offset = Some(pos);
        }
        Ok(page)
    }

    /// Extract one compressed file intact. Limit applies to its stored payload.
    pub async fn tar_extract(
        &self,
        src: &Source,
        offset: u64,
        path: impl AsRef<Path>,
        max_bytes: u64,
    ) -> Result<Receipt> {
        let path = path.as_ref();
        ensure!(
            !path.try_exists()? && !receipt_path(path).try_exists()?,
            "output already exists"
        );
        let page = self.tar_list(src, offset, 1).await?;
        let entry = page
            .files
            .first()
            .context("offset does not identify a nonempty regular file")?;
        ensure!(
            entry.bytes <= max_bytes,
            "archive member exceeds --max-bytes"
        );
        let reservation = self.reservation(entry.bytes)?;
        let start = offset + 512;
        let end = start + entry.bytes;
        let mut pos = start;
        let mut file = NamedTempFile::new_in(artifact::parent(path))?;
        let mut hash = blake3::Hasher::new();
        while pos < end {
            let next = end.min(pos.saturating_add(4 * 1024 * 1024));
            let (data, total, tag) = self.read_window(&src.url, pos, next - 1, false).await?;
            ensure!(
                total == page.archive_bytes && tag == page.validator,
                "archive changed during extraction"
            );
            file.write_all(&data)?;
            hash.update(&data);
            pos = next;
        }
        file.flush()?;
        if entry.name.ends_with(".gz") {
            artifact::validate(file.path(), Format::Gzip)?;
        }
        if entry.name.ends_with(".bz2") {
            artifact::validate(file.path(), Format::Bzip2)?;
        }
        let mut source = src.clone();
        source.url = redact(&source.url)?;
        source.index = None;
        source.stac = None;
        let receipt = Receipt {
            source,
            source_id: format!("{}-tar-{offset}", src.id()),
            pattern: Some(entry.name.clone()),
            plan: None,
            bytes: entry.bytes,
            remote_bytes: Some(page.archive_bytes),
            etag: page.validator,
            blake3: hash.finalize().to_hex().to_string(),
            retrieved_at: chrono::Utc::now(),
        };
        artifact::publish(file, path, &receipt, false)?;
        reservation.commit(entry.bytes);
        Ok(receipt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn block(name: &str, kind: u8) -> [u8; 512] {
        let mut b = [0; 512];
        b[..name.len()].copy_from_slice(name.as_bytes());
        b[257..262].copy_from_slice(b"ustar");
        b[124..135].copy_from_slice(b"00000000011");
        b[156] = kind;
        b[148..156].fill(32);
        let sum = b.iter().map(|c| usize::from(*c)).sum::<usize>();
        b[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        b
    }
    #[test]
    fn validate_members_before_skipping_payloads() {
        let mut b = block("./run/one.grib2.gz", b'0');
        assert_eq!(header(&b).unwrap(), ("./run/one.grib2.gz".into(), 9, true));
        b[0] += 1;
        assert!(header(&b).is_err());
        assert!(header(&block("link", b'2')).is_err());
        assert!(header(&block("../escape", b'0')).is_err());
        assert!(header(&block("C:\\test", b'0')).is_err());
    }
}
