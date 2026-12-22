//! Local validation and provenance for downloaded artifacts.
use crate::{Format, Plan, Source};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{BufReader, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Receipt {
    pub source: Source,
    pub source_id: String,
    pub pattern: Option<String>,
    pub plan: Option<Plan>,
    pub bytes: u64,
    pub remote_bytes: Option<u64>,
    pub etag: Option<String>,
    pub blake3: String,
    pub retrieved_at: chrono::DateTime<chrono::Utc>,
}

pub fn receipt_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".oxinwp.json");
    name.into()
}

pub(crate) fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

pub(crate) fn publish(
    file: NamedTempFile,
    path: &Path,
    receipt: &Receipt,
    overwrite: bool,
) -> Result<()> {
    let mut meta = NamedTempFile::new_in(parent(path))?;
    serde_json::to_writer_pretty(&mut meta, receipt)?;
    meta.flush()?;
    let sidecar = receipt_path(path);
    if overwrite {
        file.persist(path)?;
        meta.persist(sidecar)?;
    } else {
        file.persist_noclobber(path)?;
        meta.persist_noclobber(sidecar)?;
    }
    Ok(())
}

/// Read every byte and compare it with the original local receipt.
pub fn verify(path: impl AsRef<Path>) -> Result<Receipt> {
    let path = path.as_ref();
    let receipt: Receipt = serde_json::from_reader(
        File::open(receipt_path(path)).context("missing .oxinwp.json receipt")?,
    )?;
    ensure!(
        path.metadata()?.len() == receipt.bytes,
        "size differs from receipt"
    );
    ensure!(
        hash(path)? == receipt.blake3,
        "checksum differs from receipt"
    );
    Ok(receipt)
}

pub(crate) fn hash(path: &Path) -> Result<String> {
    Ok(blake3::Hasher::new()
        .update_reader(File::open(path)?)?
        .finalize()
        .to_hex()
        .to_string())
}

/// Check framing without unpacking field values. Each GRIB message must end
/// exactly at its advertised length, including messages inside a merged range.
pub fn validate(path: impl AsRef<Path>, format: Format) -> Result<()> {
    let mut f = BufReader::new(File::open(path)?);
    let size = f.get_ref().metadata()?.len();
    ensure!(size > 0, "empty file");
    if format == Format::SnowZip {
        return snow_zip(f, size, 64 * 1024 * 1024, &mut std::io::sink()).map(|_| ());
    }
    if format == Format::Other {
        return Ok(());
    }
    if format == Format::Ndfd {
        return crate::ndfd::extract(f, size, std::io::sink());
    }
    if format == Format::Arl {
        return crate::arl::validate(&mut f, size);
    }
    if format == Format::Tar {
        let mut first = [0; 512];
        f.read_exact(&mut first)?;
        ensure!(
            size.is_multiple_of(512) && matches_format(&first, format),
            "invalid tar header or length"
        );
        return Ok(());
    }
    let mut header = [0; 16];
    if format != Format::Grib {
        f.read_exact(&mut header[..8])?;
        ensure!(
            matches_format(&header, format),
            "unexpected {format:?} signature"
        );
        return Ok(());
    }
    validate_grib(&mut f, size)
}

pub(crate) fn message_size(header: &[u8; 16], pos: u64, size: u64) -> Result<u64> {
    ensure!(
        header.starts_with(b"GRIB"),
        "missing GRIB signature at byte {pos}"
    );
    let len = match header[7] {
        1 => u32::from_be_bytes([0, header[4], header[5], header[6]]) as u64,
        2 => u64::from_be_bytes(header[8..].try_into().unwrap()),
        v => bail!("unknown GRIB edition {v} at byte {pos}"),
    };
    let remaining = size
        .checked_sub(pos)
        .context("GRIB offset beyond end of object")?;
    ensure!(
        len >= 20 && len <= remaining,
        "invalid GRIB length {len} at byte {pos} ({remaining} bytes remain)"
    );
    Ok(len)
}

pub(crate) fn validate_grib(f: &mut (impl Read + Seek), size: u64) -> Result<()> {
    let mut header = [0; 16];
    let mut pos = 0u64;
    while pos < size {
        f.read_exact(&mut header)
            .with_context(|| format!("incomplete GRIB header at byte {pos}"))?;
        pos += message_size(&header, pos, size)?;
        f.seek(SeekFrom::Start(pos - 4))?;
        let mut trailer = [0; 4];
        f.read_exact(&mut trailer)?;
        ensure!(
            &trailer == b"7777",
            "missing GRIB terminator before byte {pos}"
        );
    }
    Ok(())
}

// Archived Eta and some RUC grids put a heading between GRIB1 messages.
// Text inventories point past the heading. Adjacent ranges therefore
// include the next heading, even when the matching field ends there.
fn us_heading(buf: &[u8]) -> bool {
    buf.len() >= 21
        && buf[..4].iter().all(u8::is_ascii_uppercase)
        && buf[4..6].iter().all(u8::is_ascii_digit)
        && matches!(&buf[6..12], b" KWBG " | b" KWBE " | b" KWBD ")
        && buf[12..18].iter().all(u8::is_ascii_digit)
        && &buf[18..21] == b"\r\r\n"
}

/// Remove only verified inter-message headers from a complete indexed range.
/// A malformed length cannot consume bytes from the next HTTP range.
#[cfg(feature = "grid")]
pub(crate) fn unpack_bulletins(buf: &mut [u8]) -> Result<usize> {
    let (mut read, mut write) = (0, 0);
    while read < buf.len() {
        let header = buf[read..]
            .first_chunk::<16>()
            .context("truncated bulletin")?;
        let len = message_size(header, read as u64, buf.len() as u64)? as usize;
        let end = read + len;
        ensure!(buf[end - 4..end] == *b"7777", "invalid bulletin terminator");
        buf.copy_within(read..end, write);
        write += len;
        read = end;
        if read < buf.len() {
            ensure!(us_heading(&buf[read..]), "unexpected inter-message header");
            read += 21;
        }
    }
    ensure!(write > 0, "empty GRIB range");
    Ok(write)
}

#[cfg(all(test, feature = "grid"))]
#[test]
fn indexed_bulletin_headers_stay_outside_grib_messages() {
    let heading = b"YTWD98 KWBG 010000\r\r\n";
    let mut msg = *b"GRIB\0\0\x14\x01abcdefgh7777";
    let whole = [heading.as_slice(), &msg].concat();
    assert_eq!(bulletin_payload(&whole).unwrap(), &msg);
    for tail in [heading.as_slice(), &[]] {
        let mut buf = [msg.as_slice(), heading, &msg, tail].concat();
        let n = unpack_bulletins(&mut buf).unwrap();
        assert_eq!(&buf[..n], [msg.as_slice(), &msg].concat());
    }
    let mut bad = [msg.as_slice(), heading].concat();
    bad[28] = b'Z';
    assert!(unpack_bulletins(&mut bad).is_err());
    assert!(unpack_bulletins(&mut msg[..19]).is_err());
    msg[19] = b'0';
    assert!(unpack_bulletins(&mut msg).is_err());
}

/// A Cyprus WRF bulletin has a ten-byte transport header and a fixed
/// abbreviated heading. Paired vector components share one heading.
pub(crate) fn bulletin_payload(buf: &[u8]) -> Result<&[u8]> {
    if us_heading(buf) && buf[21..].starts_with(b"GRIB") {
        return Ok(&buf[21..]);
    }
    if buf.starts_with(b"GRIB") {
        return Ok(buf);
    }
    ensure!(
        buf.len() >= 38
            && buf[..8].iter().all(u8::is_ascii_digit)
            && &buf[8..25] == b"01\r\r\nYXXX00 WRFD "
            && buf[25..31].iter().all(u8::is_ascii_digit)
            && buf[31..].starts_with(b"\r\r\nGRIB"),
        "unexpected WMO header"
    );
    Ok(&buf[34..])
}

/// Verify time fields from the product definition section (GRIB1) or
/// identification section (GRIB2) without unpacking any grid values.
pub(crate) fn check_run(buf: &[u8], expected: chrono::DateTime<chrono::Utc>) -> Result<()> {
    use chrono::{TimeZone, Utc};
    let b = bulletin_payload(buf)?;
    ensure!(b.len() >= 36, "truncated GRIB time header");
    let (year, stamp, seconds) = match b[7] {
        1 => {
            ensure!(
                b[32] > 0
                    && (1..=100).contains(&b[20])
                    && u32::from_be_bytes([0, b[8], b[9], b[10]]) >= 28,
                "invalid GRIB1 time header"
            );
            (
                (i32::from(b[32]) - 1) * 100 + i32::from(b[20]),
                &b[21..25],
                0,
            )
        }
        2 => {
            ensure!(
                b[20] == 1 && u32::from_be_bytes(b[16..20].try_into()?) >= 21,
                "invalid GRIB2 time header"
            );
            (
                i32::from(u16::from_be_bytes([b[28], b[29]])),
                &b[30..34],
                b[34],
            )
        }
        _ => bail!("unknown GRIB edition"),
    };
    let actual = Utc
        .with_ymd_and_hms(
            year,
            stamp[0].into(),
            stamp[1].into(),
            stamp[2].into(),
            stamp[3].into(),
            seconds.into(),
        )
        .single()
        .context("invalid GRIB reference time")?;
    ensure!(
        actual == expected,
        "requested {expected}, rolling object contains {actual}"
    );
    Ok(())
}

pub(crate) fn matches_format(buf: &[u8], format: Format) -> bool {
    match format {
        Format::FortranGrib => buf.get(4..8) == Some(b"GRIB"),
        Format::Om => buf.starts_with(b"OM") && matches!(buf.get(2), Some(1..=3)),
        Format::Dap => buf.starts_with(b"Dataset "),
        Format::Navy => buf.starts_with(b"HTTP/1.1 200") || buf.starts_with(b"GRIB"),
        Format::Wmo => bulletin_payload(buf).is_ok() || buf.get(7..11) == Some(b"KNWC"),
        Format::Grib => buf.starts_with(b"GRIB"),
        Format::Netcdf => buf.starts_with(b"CDF") || buf.starts_with(b"\x89HDF\r\n\x1a\n"),
        Format::Gzip | Format::GzipNetcdf => buf.starts_with(b"\x1f\x8b"),
        Format::SnowZip | Format::ZipNetcdf | Format::ZipGrib => buf.starts_with(b"PK\x03\x04"),
        Format::Bzip2 => buf.starts_with(b"BZh"),
        Format::Arl => crate::arl::signature(buf),
        Format::Ndfd => crate::ndfd::signature(buf),
        Format::Tar => crate::archive::header(buf).is_ok(),
        // Raw GrADS float grids lack a universal signature.
        Format::Grads => {
            buf.len() >= 8
                && !buf[..5].eq_ignore_ascii_case(b"<html")
                && !buf[..5].eq_ignore_ascii_case(b"<!doc")
        }
        Format::Other => !buf.is_empty(),
    }
}

// Storm tide files have little-endian Fortran record markers on both sides
// of each GRIB2 message. Check both markers and the inner length.
fn fortran_records(temp: NamedTempFile) -> Result<NamedTempFile> {
    let mut input = BufReader::new(temp.reopen()?);
    let mut out = NamedTempFile::new_in(parent(temp.path()))?;
    let mut remaining = temp.as_file().metadata()?.len();
    while remaining > 0 {
        let mut marker = [0; 4];
        input.read_exact(&mut marker)?;
        let len = u64::from(u32::from_le_bytes(marker));
        ensure!(len >= 20 && len + 8 <= remaining, "invalid record marker");
        let mut head = [0; 16];
        input.read_exact(&mut head)?;
        ensure!(
            head.starts_with(b"GRIB")
                && head[7] == 2
                && u64::from_be_bytes(head[8..].try_into().unwrap()) == len,
            "record does not match GRIB2 length"
        );
        out.write_all(&head)?;
        ensure!(
            std::io::copy(&mut input.by_ref().take(len - 16), &mut out)? == len - 16,
            "truncated record"
        );
        let mut end = [0; 4];
        input.read_exact(&mut end)?;
        ensure!(marker == end, "mismatched record markers");
        remaining -= len + 8;
    }
    out.flush()?;
    validate(out.path(), Format::Grib)?;
    Ok(out)
}

// FNMOC bundles embed chunk headers, and NCEI GRIB1 archives have
// bulletin headers. Skip by GRIB length instead of searching packed data.
pub(crate) fn normalize(temp: NamedTempFile, format: Format) -> Result<NamedTempFile> {
    if format == Format::Ndfd {
        let mut out = NamedTempFile::new_in(parent(temp.path()))?;
        crate::ndfd::extract(
            BufReader::new(temp.reopen()?),
            temp.as_file().metadata()?.len(),
            &mut out,
        )?;
        out.flush()?;
        validate(out.path(), Format::Grib)?;
        return Ok(out);
    }
    if format == Format::FortranGrib {
        return fortran_records(temp);
    }
    if !matches!(format, Format::Wmo | Format::Navy) {
        validate(temp.path(), format)?;
        return Ok(temp);
    }
    let mut input = BufReader::new(temp.reopen()?);
    let mut out = NamedTempFile::new_in(parent(temp.path()))?;
    let mut prefix = Vec::new();
    loop {
        let mut byte = [0u8];
        if input.read(&mut byte)? == 0 {
            break;
        }
        prefix.push(byte[0]);
        ensure!(prefix.len() <= 4096, "invalid GRIB bundle header");
        if !prefix.ends_with(b"GRIB") {
            continue;
        }
        prefix.clear();
        let mut h = [0u8; 16];
        h[..4].copy_from_slice(b"GRIB");
        input.read_exact(&mut h[4..])?;
        let n = match h[7] {
            1 => u32::from_be_bytes([0, h[4], h[5], h[6]]) as u64,
            2 => u64::from_be_bytes(h[8..].try_into().unwrap()),
            _ => bail!("unknown GRIB edition in bundle"),
        };
        ensure!(n >= 20, "invalid GRIB length");
        out.write_all(&h)?;
        ensure!(
            std::io::copy(&mut input.by_ref().take(n - 16), &mut out)? == n - 16,
            "truncated GRIB bundle"
        );
    }
    ensure!(
        prefix.iter().all(|b| matches!(b, 0 | b'\r' | b'\n' | b'0'))
            || (format == Format::Wmo && (prefix.ends_with(b"\r\r\n") || prefix == b"0000000001")),
        "unexpected bundle trailer"
    );
    out.flush()?;
    validate(out.path(), Format::Grib)?;
    Ok(out)
}

fn snow_zip(f: impl Read, size: u64, limit: u64, dest: &mut impl std::io::Write) -> Result<u64> {
    const CAP: u64 = 8 * 1024 * 1024;
    ensure!(size <= CAP, "SNOW4 ZIP exceeds 8 MiB");
    let mut bytes = Vec::with_capacity(size as usize);
    f.take(size + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 == size, "SNOW4 ZIP size changed");
    crate::single_zip::decode(
        &bytes,
        b".asc",
        limit.min(64 * 1024 * 1024) as usize,
        |input| Ok(std::io::copy(input, dest)?),
    )
}

/// Expand gzip, bzip2 or a single SNOW4 ASCII grid archive without replacing an existing file.
pub fn unpack(input: &Path, output: &Path, limit: u64) -> Result<u64> {
    let mut f = File::open(input)?;
    let mut magic = [0; 3];
    f.read_exact(&mut magic)?;
    f.rewind()?;
    if magic == *b"PK\x03" {
        let mut tmp = NamedTempFile::new_in(parent(output))?;
        let n = snow_zip(&f, f.metadata()?.len(), limit, &mut tmp)?;
        tmp.persist_noclobber(output)?;
        return Ok(n);
    }
    let reader: Box<dyn Read> = if matches_format(&magic, Format::Gzip) {
        Box::new(flate2::read::MultiGzDecoder::new(f))
    } else if matches_format(&magic, Format::Bzip2) {
        Box::new(bzip2::read::MultiBzDecoder::new(f))
    } else {
        bail!("expected gzip, bzip2 or SNOW4 ZIP input")
    };
    let mut tmp = NamedTempFile::new_in(parent(output))?;
    let n = std::io::copy(&mut reader.take(limit.saturating_add(1)), &mut tmp)?;
    ensure!(n <= limit, "output exceeds {limit} bytes");
    tmp.persist_noclobber(output)?;
    Ok(n)
}

#[test]
fn rolling_grib_reference_checks_and_vector_bulletins() {
    let now = "2026-12-19T12:00:00Z".parse().unwrap();
    let old = "2025-12-19T12:00:00Z".parse().unwrap();
    let mut one = [0u8; 64];
    one[..11].copy_from_slice(b"GRIB\0\0@\x01\0\0\x1c");
    one[20..25].copy_from_slice(&[26, 12, 19, 12, 0]);
    one[32] = 21;
    one[60..].copy_from_slice(b"7777");
    let heading = b"0000015201\r\r\nYXXX00 WRFD 191200\r\r\n";
    let mut wrapped = heading.to_vec();
    wrapped.extend(one.repeat(2));
    wrapped.extend(b"0000000001");
    assert!(check_run(&wrapped, now).is_ok());
    assert!(check_run(&wrapped, old).is_err());
    assert!(check_run(&wrapped[..50], now).is_err());
    let mut file = NamedTempFile::new().unwrap();
    file.write_all(&wrapped).unwrap();
    let temp = normalize(file, Format::Wmo).unwrap();
    assert_eq!(std::fs::read(temp.path()).unwrap(), one.repeat(2));
    let mut two = [0u8; 72];
    two[..8].copy_from_slice(b"GRIB\0\0\0\x02");
    two[19..21].copy_from_slice(&[21, 1]);
    two[28..34].copy_from_slice(&[7, 234, 12, 19, 12, 0]);
    assert!(check_run(&two, now).is_ok());
    assert!(check_run(&two, old).is_err());
    two[30] = 13;
    assert!(check_run(&two, now).is_err());
}

#[test]
fn fortran_records_require_both_markers_and_the_grib_trailer() {
    let mut message = b"GRIB\0\0\0\x02".to_vec();
    message.extend_from_slice(&20u64.to_be_bytes());
    message.extend_from_slice(b"7777");
    for tail in [20u32, 21] {
        let mut temp = NamedTempFile::new().unwrap();
        for _ in 0..2 {
            temp.write_all(&20u32.to_le_bytes()).unwrap();
            temp.write_all(&message).unwrap();
            temp.write_all(&tail.to_le_bytes()).unwrap();
        }
        let result = normalize(temp, Format::FortranGrib);
        if tail == 20 {
            assert_eq!(
                std::fs::read(result.unwrap().path()).unwrap(),
                message.repeat(2)
            );
        } else {
            assert!(result.is_err());
        }
    }
}
