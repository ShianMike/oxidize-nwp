//! NOAA ARL packed meteorological grids. Each time has a fixed-size
//! index record followed by one packed record per level and variable.
//! See <https://www.ready.noaa.gov/hysplitusersguide/S141.htm>.
use anyhow::{Context, Result, ensure};
use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use std::io::Read;

#[cfg(feature = "grid")]
mod projection;
#[cfg(feature = "grid")]
pub(crate) use projection::covers;
#[cfg(feature = "grid")]
mod reader;
#[cfg(feature = "grid")]
pub use reader::*;

const LABEL: usize = 50;
const FIXED: usize = 108;
pub(crate) const HEADER: usize = LABEL + FIXED;

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Grid {
    pub width: usize,
    pub height: usize,
    /// ARL projection parameters in file order, including the one-based
    /// synchronization point. Grid spacing is in km for projected grids.
    pub projection: [f64; 12],
}

#[derive(Debug, Serialize)]
pub struct Variable {
    pub name: String,
    /// One-based data record within this time, excluding the index.
    pub record: usize,
    /// Zero means no stored checksum.
    pub checksum: u8,
}

#[derive(Debug, Serialize)]
pub struct Level {
    pub index: usize,
    /// Raw ARL vertical coordinate. Level index zero is the surface.
    pub coordinate: f64,
    pub fields: Vec<Variable>,
}

#[derive(Debug, Serialize)]
pub struct Index {
    pub model: String,
    pub grid_code: String,
    pub valid_time: DateTime<Utc>,
    pub forecast_hour: u16,
    pub grid: Grid,
    /// 1 pressure sigma, 2 pressure (hPa), 3 terrain sigma, 4 hybrid.
    pub vertical_type: u8,
    pub levels: Vec<Level>,
    pub record_bytes: u64,
    pub slot_bytes: u64,
}

fn integer(s: &str) -> Result<u16> {
    let v = s.trim();
    ensure!(v.bytes().all(|x| x.is_ascii_digit()), "invalid ARL integer");
    v.parse().context("missing or invalid ARL integer")
}
fn number(s: &str) -> Result<f64> {
    let x = s.trim().parse::<f64>().context("invalid ARL number")?;
    ensure!(x.is_finite(), "nonfinite ARL number");
    Ok(x)
}
fn stamp(s: &str, minute: u32) -> Result<DateTime<Utc>> {
    // NCEP/NCAR files in this catalog start in 1948. Years are two digits.
    let yy = i32::from(integer(&s[0..2])?);
    let year = if yy < 48 { 2000 + yy } else { 1900 + yy };
    NaiveDate::from_ymd_opt(year, integer(&s[2..4])?.into(), integer(&s[4..6])?.into())
        .context("invalid ARL date")?
        .and_hms_opt(integer(&s[6..8])?.into(), minute, 0)
        .context("invalid ARL time")
        .map(|v| v.and_utc())
}
fn ascii(data: &[u8]) -> Result<&str> {
    ensure!(
        data.iter().all(|b| b.is_ascii_graphic() || *b == b' '),
        "invalid ARL text"
    );
    Ok(std::str::from_utf8(data)?)
}

struct Header {
    grid_code: String,
    grid: Grid,
    time: DateTime<Utc>,
    forecast_hour: u16,
    model: String,
    count: usize,
    vertical_type: u8,
    length: usize,
}
impl Header {
    fn parse(data: &[u8]) -> Result<Self> {
        let s = ascii(data.get(..HEADER).context("truncated ARL header")?)?;
        ensure!(
            &s[14..18] == "INDX" && integer(&s[10..12])? == 0,
            "expected ARL index"
        );
        let forecast_hour = integer(&s[54..57])?;
        ensure!(
            integer(&s[8..10])? == forecast_hour.min(99),
            "inconsistent ARL forecast hour"
        );
        let time = stamp(s, integer(&s[57..59])?.into())?;
        let model = s[50..54].trim().to_string();
        ensure!(!model.is_empty(), "missing ARL model");
        let mut projection = [0.; 12];
        for (i, v) in projection.iter_mut().enumerate() {
            let k = 59 + 7 * i;
            *v = number(&s[k..k + 7])?;
        }
        let grid_id = &s.as_bytes()[12..14];
        let mut dims = [
            usize::from(integer(&s[143..146])?),
            usize::from(integer(&s[146..149])?),
        ];
        // Large grids use @, A, B, ... for the thousands digits.
        if grid_id.iter().all(|c| (b'@'..=b'Z').contains(c)) {
            for (n, &code) in dims.iter_mut().zip(grid_id) {
                *n += 1000 * usize::from(code - b'@');
            }
        } else {
            integer(&s[12..14])?;
        }
        let [width, height] = dims;
        let cells = width.checked_mul(height).context("ARL size overflow")?;
        let count = usize::from(integer(&s[149..152])?);
        let vertical_type = u8::try_from(integer(&s[152..154])?)?;
        let length = usize::from(integer(&s[154..158])?);
        ensure!(
            width > 0
                && height > 0
                && count > 0
                && (1..=4).contains(&vertical_type)
                && length >= FIXED + count * 8
                && length <= cells
                && (length - FIXED).is_multiple_of(8),
            "invalid or unsupported ARL dimensions or multi-record index"
        );
        Ok(Self {
            grid_code: s[12..14].to_string(),
            grid: Grid {
                width,
                height,
                projection,
            },
            time,
            forecast_hour,
            model,
            count,
            vertical_type,
            length,
        })
    }

    fn index(self, tail: &[u8]) -> Result<Index> {
        let mut entries = ascii(tail)?.as_bytes().as_chunks::<8>().0.iter();
        ensure!(
            tail.len() == self.length - FIXED,
            "invalid ARL directory length"
        );
        let mut levels = Vec::with_capacity(self.count);
        let mut record = 0;
        for index in 0..self.count {
            let text = ascii(entries.next().context("incomplete ARL level directory")?)?;
            let coordinate = number(&text[..6])?;
            let n = usize::from(integer(&text[6..])?);
            let mut fields = Vec::with_capacity(n);
            for _ in 0..n {
                let raw = ascii(entries.next().context("incomplete ARL field directory")?)?;
                let name = raw[..4].trim().to_string();
                ensure!(
                    !name.is_empty() && !fields.iter().any(|v: &Variable| v.name == name),
                    "invalid or duplicate ARL field"
                );
                record += 1;
                fields.push(Variable {
                    name,
                    record,
                    checksum: integer(&raw[4..7])?.try_into()?,
                });
            }
            levels.push(Level {
                index,
                coordinate,
                fields,
            });
        }
        ensure!(
            entries.next().is_none() && record > 0,
            "inconsistent ARL field count"
        );
        let record_bytes = (LABEL + self.grid.width * self.grid.height) as u64;
        Ok(Index {
            model: self.model,
            grid_code: self.grid_code,
            valid_time: self.time,
            forecast_hour: self.forecast_hour,
            grid: self.grid,
            vertical_type: self.vertical_type,
            levels,
            record_bytes,
            slot_bytes: record_bytes * (1 + record as u64),
        })
    }
}

pub(crate) fn signature(data: &[u8]) -> bool {
    Header::parse(data).is_ok()
}

/// Decode one directory from a buffer starting at an INDX label.
pub fn parse(data: &[u8]) -> Result<Index> {
    let header = Header::parse(data)?;
    let tail = data
        .get(HEADER..LABEL + header.length)
        .context("truncated ARL directory")?;
    header.index(tail)
}

pub(crate) fn validate(reader: &mut impl Read, bytes: u64) -> Result<()> {
    let mut first = [0; HEADER];
    reader.read_exact(&mut first)?;
    let header = Header::parse(&first)?;
    let mut tail = vec![0; header.length - FIXED];
    reader.read_exact(&mut tail)?;
    let index = header.index(&tail)?;
    ensure!(
        bytes >= index.slot_bytes && bytes.is_multiple_of(index.slot_bytes),
        "incomplete ARL time slots"
    );
    Ok(())
}
