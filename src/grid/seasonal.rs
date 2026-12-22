//! Some Canadian seasonal probability fields leave the seven end-of-interval
//! octets zero in GRIB2 template 4.9. Recover them from the explicit month
//! offset and duration in the decoding buffer. Source files stay unchanged.
use chrono::{Datelike, Months, NaiveDate};

pub(super) fn issue(section: &[u8]) -> Option<NaiveDate> {
    if section.len() != 21
        || section[4..9] != [1, 0, 54, 0, 0]
        || section[15..19] != [1, 0, 0, 0]
        || section[20] != 4
    {
        return None;
    }
    let year = u16::from_be_bytes(section[12..14].try_into().ok()?);
    NaiveDate::from_ymd_opt(year.into(), section[14].into(), 1)
}

pub(super) fn restore(issue: NaiveDate, product: &mut [u8]) -> bool {
    if product.len() != 71
        || product[4..9] != [4, 0, 0, 0, 9]
        || product[17] != 3
        || product[47..54] != [0; 7]
        || product[54] != 1
        || product[61] != 3
    {
        return false;
    }
    let lead = u32::from_be_bytes(product[18..22].try_into().unwrap());
    let duration = u32::from_be_bytes(product[62..66].try_into().unwrap());
    if lead > 11 || !matches!(duration, 1 | 3) || lead + duration > 12 {
        return false;
    }
    let Some(end) = issue.checked_add_months(Months::new(lead + duration)) else {
        return false;
    };
    let Ok(year) = u16::try_from(end.year()) else {
        return false;
    };
    product[47..49].copy_from_slice(&year.to_be_bytes());
    product[49] = end.month() as u8;
    product[50] = 1;
    true
}

pub(super) fn prepare(data: &mut [u8]) -> bool {
    if data.len() < 37
        || !data.starts_with(b"GRIB")
        || data[7] != 2
        || u64::from_be_bytes(data[8..16].try_into().unwrap()) != data.len() as u64
    {
        return false;
    }
    let Some(date) = issue(&data[16..37]) else {
        return false;
    };
    let mut rest = &mut data[37..];
    while rest.len() >= 5 {
        let len = u32::from_be_bytes(rest[..4].try_into().unwrap()) as usize;
        if len < 5 || len > rest.len() {
            return false;
        }
        match rest[4] {
            2 | 3 => rest = &mut rest[len..],
            4 => return restore(date, &mut rest[..len]),
            _ => return false,
        }
    }
    false
}

#[test]
fn only_derive_unambiguous_calendar_endpoints() {
    let mut id = [0u8; 21];
    id[4..9].copy_from_slice(&[1, 0, 54, 0, 0]);
    id[12..16].copy_from_slice(&[7, 234, 12, 1]);
    id[20] = 4;
    let date = issue(&id).unwrap();
    let mut p = [0u8; 71];
    p[4] = 4;
    p[8] = 9;
    p[17] = 3;
    p[21] = 1;
    p[54] = 1;
    p[61] = 3;
    p[65] = 3;
    assert!(restore(date, &mut p));
    assert_eq!(p[47..54], [7, 235, 4, 1, 0, 0, 0]);
    assert!(!restore(date, &mut p));
    p[47..54].fill(0);
    p[65] = 0;
    assert!(!restore(date, &mut p));
    id[6] = 7;
    assert!(issue(&id).is_none());
}
