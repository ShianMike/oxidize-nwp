//! One stored or deflated member, never extracted as a filesystem path.
use anyhow::{Context, Result, ensure};
use flate2::{CrcReader, read::DeflateDecoder};
use std::io::Read;

fn word(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}
fn size(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

pub(crate) fn decode<T>(
    b: &[u8],
    suffix: &[u8],
    max_expanded: usize,
    parse: impl FnOnce(&mut dyn Read) -> Result<T>,
) -> Result<T> {
    decode_with_name(b, suffix, max_expanded, |_, r| parse(r))
}

pub(crate) fn decode_with_name<T>(
    b: &[u8],
    suffix: &[u8],
    max_expanded: usize,
    parse: impl FnOnce(&[u8], &mut dyn Read) -> Result<T>,
) -> Result<T> {
    ensure!(
        b.len() >= 52 && b.starts_with(b"PK\x03\x04"),
        "expected a ZIP archive"
    );
    let footer = &b[b.len() - 22..];
    ensure!(
        footer.starts_with(b"PK\x05\x06")
            && size(footer, 4) == 0
            && word(footer, 8) == 1
            && word(footer, 10) == 1
            && word(footer, 20) == 0,
        "expected one ZIP entry and no comment"
    );
    let offset = size(footer, 16) as usize;
    let c = b
        .get(offset..b.len() - 22)
        .context("invalid ZIP directory offset")?;
    ensure!(
        c.len() >= 46
            && c.len() == size(footer, 12) as usize
            && c.starts_with(b"PK\x01\x02")
            && size(c, 42) == 0
            && word(c, 34) == 0,
        "invalid ZIP directory"
    );
    decode_entry(&b[..offset], c, suffix, max_expanded, parse)
}

/// Find an exact member in a bounded suffix of an ordered classic ZIP.
/// Ranges include the local header and optional trailing data descriptor.
pub(crate) fn locate<'a>(
    tail: &'a [u8],
    total: u64,
    name: &str,
) -> Result<(std::ops::Range<u64>, &'a [u8])> {
    ensure!(
        tail.len() >= 22 && (tail.len() as u64..=u32::MAX as u64).contains(&total),
        "unsupported ZIP size"
    );
    let (prefix, footer) = tail.split_at(tail.len() - 22);
    let count = word(footer, 10);
    ensure!(
        footer.starts_with(b"PK\x05\x06")
            && size(footer, 4) == 0
            && word(footer, 8) == count
            && (1..=128).contains(&count)
            && word(footer, 20) == 0,
        "expected a single-volume ZIP with at most 128 members and no comment"
    );
    let dir = u64::from(size(footer, 16));
    let len = size(footer, 12) as usize;
    ensure!(
        dir + len as u64 + 22 == total && len <= prefix.len(),
        "invalid or oversized ZIP directory"
    );
    let mut rest = &prefix[prefix.len() - len..];
    let mut found = None;
    let mut previous = None;
    let mut end = dir;
    for _ in 0..count {
        ensure!(
            rest.len() >= 46 && rest.starts_with(b"PK\x01\x02") && word(rest, 34) == 0,
            "invalid ZIP directory entry"
        );
        let n = word(rest, 28) as usize;
        let len = 46 + n + word(rest, 30) as usize + word(rest, 32) as usize;
        let c = rest.get(..len).context("truncated ZIP directory entry")?;
        let start = u64::from(size(c, 42));
        ensure!(
            start < dir && previous.map_or(start == 0, |p| start > p),
            "invalid ZIP member order"
        );
        if found.is_some() && end == dir {
            end = start;
        }
        if &c[46..46 + n] == name.as_bytes() {
            ensure!(found.is_none(), "duplicate ZIP member {name}");
            found = Some((start, c));
        }
        previous = Some(start);
        rest = &rest[len..];
    }
    ensure!(rest.is_empty(), "trailing ZIP directory bytes");
    let (start, c) = found.with_context(|| format!("ZIP member {name} not found"))?;
    Ok((start..end, c))
}

pub(crate) fn decode_entry<T>(
    b: &[u8],
    c: &[u8],
    suffix: &[u8],
    max_expanded: usize,
    parse: impl FnOnce(&[u8], &mut dyn Read) -> Result<T>,
) -> Result<T> {
    ensure!(
        b.len() >= 30
            && b.starts_with(b"PK\x03\x04")
            && c.len() >= 46
            && c.starts_with(b"PK\x01\x02")
            && word(c, 34) == 0,
        "invalid ZIP headers"
    );
    let offset = b.len();
    let name_len = word(b, 26) as usize;
    let start = 30 + name_len + word(b, 28) as usize;
    let method = word(b, 8);
    let packed = size(c, 20) as usize;
    let expanded = size(c, 24) as usize;
    ensure!(
        start <= offset && packed <= offset - start && (1..=max_expanded).contains(&expanded),
        "invalid ZIP entry size"
    );
    let flags = word(b, 6);
    ensure!(
        flags & !0x80e == 0
            && flags == word(c, 8)
            && matches!(method, 0 | 8)
            && method == word(c, 10),
        "unsupported ZIP entry"
    );
    let end = start + packed;
    // Streaming writers put sizes and CRC after the data, optionally prefixed by a signature.
    if flags & 8 != 0 {
        let descriptor = &b[end..offset];
        let fields = if descriptor.len() == 16 {
            descriptor
                .strip_prefix(b"PK\x07\x08")
                .context("invalid ZIP descriptor")?
        } else {
            descriptor
        };
        ensure!(
            fields == &c[16..28] && (b[14..26] == [0; 12] || b[14..26] == c[16..28]),
            "inconsistent ZIP descriptor"
        );
    } else {
        ensure!(
            end == offset && b[14..26] == c[16..28],
            "inconsistent ZIP entry"
        );
    }
    ensure!(
        word(c, 28) as usize == name_len
            && c.len() == 46 + name_len + word(c, 30) as usize + word(c, 32) as usize,
        "inconsistent ZIP directory"
    );
    let name = &b[30..30 + name_len];
    ensure!(
        name.len() > suffix.len()
            && name.ends_with(suffix)
            && name == &c[46..46 + name_len]
            && !name.iter().any(|ch| matches!(ch, b'/' | b'\\' | b':' | 0)),
        "invalid ZIP entry name"
    );

    let mut data = &b[start..end];
    let mut decoder = DeflateDecoder::new(data);
    let input: &mut dyn Read = if method == 0 { &mut data } else { &mut decoder };
    let mut checked = CrcReader::new(input.take(expanded as u64 + 1));
    let out = parse(name, &mut checked)?;
    ensure!(
        checked.read(&mut [0])? == 0
            && checked.crc().amount() as usize == expanded
            && checked.crc().sum() == size(c, 16),
        "ZIP length or checksum mismatch"
    );
    ensure!(
        method == 0 || decoder.total_in() == packed as u64,
        "incomplete or trailing ZIP stream"
    );
    Ok(out)
}
