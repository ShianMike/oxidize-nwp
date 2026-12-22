//! Length-delimited NWS digital forecast bulletins. The outer WMO heading
//! describes the file. Each enclosed bulletin has its own length and heading.
use crate::artifact;
use anyhow::{Context, Result, ensure};
use std::io::{Read, Write};
use std::ops::Range;

pub(crate) const PREFIX: usize = 96;
pub(crate) const NEXT: usize = 56;

fn heading(buf: &[u8]) -> Result<u64> {
    let h = buf.get(..40).context("short NWS heading")?;
    ensure!(
        &h[..4] == b"****"
            && h[4..14].iter().all(u8::is_ascii_digit)
            && &h[14..19] == b"****\n"
            && h[19..25].iter().all(u8::is_ascii_alphanumeric)
            && h[25] == b' '
            && h[26..30].iter().all(u8::is_ascii_uppercase)
            && h[30] == b' '
            && h[31..37].iter().all(u8::is_ascii_digit)
            && &h[37..] == b"\r\r\n",
        "invalid NWS heading"
    );
    let pair = |i: usize| (h[i] - b'0') * 10 + h[i + 1] - b'0';
    ensure!(
        (1..=31).contains(&pair(31)) && pair(33) < 24 && pair(35) < 60,
        "invalid NWS issue time"
    );
    Ok(std::str::from_utf8(&h[4..14])?.parse()?)
}

/// Return the physical GRIB range, excluding all WMO headers. Never search for
/// a magic sequence in payload bytes, which can contain arbitrary bit strings.
pub(crate) fn frame(buf: &[u8], offset: u64, total: u64) -> Result<Range<u64>> {
    let outer = heading(buf)?;
    if offset == 0 {
        ensure!(outer + 19 == total, "NWS file length mismatch");
    }
    let (skip, declared) = if offset == 0 && buf[40..].starts_with(b"****") {
        (80, heading(&buf[40..])?)
    } else {
        (40, outer)
    };
    let header: &[u8; 16] = buf
        .get(skip..skip + 16)
        .context("short NWS GRIB header")?
        .try_into()?;
    ensure!(header[7] == 2, "expected GRIB2 in NWS bulletin");
    let start = offset
        .checked_add(skip as u64)
        .context("NWS offset overflow")?;
    let size = artifact::message_size(header, start, total)?;
    ensure!(size + 21 == declared, "NWS bulletin length mismatch");
    let end = start + size;
    ensure!(
        end == total || total - end >= 60,
        "truncated next NWS bulletin"
    );
    Ok(start..end)
}

pub(crate) fn signature(buf: &[u8]) -> bool {
    heading(buf).is_ok_and(|n| frame(buf, 0, n + 19).is_ok())
}

pub(crate) fn extract(mut input: impl Read, total: u64, mut out: impl Write) -> Result<()> {
    ensure!(total >= 60, "short NWS file");
    let mut offset = 0;
    let mut header = [0u8; PREFIX];
    while offset < total {
        input.read_exact(&mut header[..NEXT])?;
        let n = if offset == 0 && header[40..].starts_with(b"****") {
            input.read_exact(&mut header[NEXT..])?;
            PREFIX
        } else {
            NEXT
        };
        let range = frame(&header[..n], offset, total)?;
        out.write_all(&header[n - 16..n])?;
        let count = range.end - range.start - 20;
        ensure!(
            std::io::copy(&mut input.by_ref().take(count), &mut out)? == count,
            "short NWS payload"
        );
        let mut end = [0; 4];
        input.read_exact(&mut end)?;
        ensure!(&end == b"7777", "invalid NWS GRIB trailer");
        out.write_all(&end)?;
        offset = range.end;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wrap(data: &[u8]) -> Vec<u8> {
        let mut h =
            format!("****{:010}****\nYETZ98 KWBN 010047\r\r\n", data.len() + 21).into_bytes();
        h.extend(data);
        h
    }
    #[test]
    fn nested_lengths_and_grib_trailers_are_checked() {
        let mut message = b"GRIB\0\0\0\x02".to_vec();
        message.extend(24u64.to_be_bytes());
        message.extend(b"GRIB7777");
        let items = [wrap(&message), wrap(&message)].concat();
        let payload = wrap(&items);
        let mut extracted = Vec::new();
        let size = payload.len() as u64;
        extract(&payload[..], size, &mut extracted).unwrap();
        assert_eq!(extracted, message.repeat(2));
        assert_eq!(frame(&payload, 0, size).unwrap(), 80..104);
        assert_eq!(frame(&payload[104..], 104, size).unwrap(), 144..168);
        for i in [0, 13, 19, 31, 53, 78, 80, 87, 95, 103, 104, 117, 143, 167] {
            let mut bad = payload.clone();
            bad[i] = 0xff;
            assert!(
                extract(&bad[..], size, std::io::sink()).is_err(),
                "byte {i}"
            );
        }
        for i in 0..payload.len() {
            assert!(extract(&payload[..i], size, std::io::sink()).is_err());
            assert!(!signature(&payload[..i.min(95)]));
        }
        let single = wrap(&message);
        extract(&single[..], single.len() as u64, std::io::sink()).unwrap();
        assert!(frame(&single, 0, size).is_err());
    }
}
