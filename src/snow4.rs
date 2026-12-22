//! DWD SNOW4 1 km Open Data cutout. Scan the ASCII rows once for all sites.
//! The provider uses south-to-north row order. A value of -99.9 is missing.
use crate::{Client, Location, Query, lambert::Lambert, validate_locations};
use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use std::io::{BufReader, Read};

const NX: usize = 671;
const NY: usize = 910;
const LINE: usize = NX * 7 + 1;

#[derive(Debug, Serialize)]
pub struct Site {
    pub id: String,
    pub latitude: f64,
    pub longitude: f64,
    pub column: usize,
    pub row: usize,
    pub values: Vec<Option<f32>>,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub product: String,
    pub run: DateTime<Utc>,
    pub valid: Vec<DateTime<Utc>>,
    pub unit: &'static str,
    pub sites: Vec<Site>,
    pub bytes: usize,
    pub url: String,
}

fn locate(lat: f64, lon: f64) -> Result<(usize, usize, f64, f64)> {
    // DWD's SNOW4 grid uses 6370.04 km, with the 51 N, 9 E origin
    // at zero-based (229,441) inside columns 221..891 and rows 109..1018.
    let projection = Lambert::polar(6_370_040., 60., 10., 0)?;
    let (x0, y0) = projection.xy(51., 9.);
    let (x, y) = projection.xy(lat, lon);
    let col = ((x - x0) / 1000. + 229.).round();
    let row = ((y - y0) / 1000. + 441.).round();
    ensure!(
        (0.0..NX as f64).contains(&col) && (0.0..NY as f64).contains(&row),
        "point outside the SNOW4 grid"
    );
    let (lat, lon) = projection.ll(x0 + (col - 229.) * 1000., y0 + (row - 441.) * 1000.);
    Ok((col as usize, row as usize, lat, lon))
}

pub(crate) fn contains(lat: f64, lon: f64) -> bool {
    locate(lat, lon).is_ok()
}

fn sites(locations: &[Location]) -> Result<Vec<Site>> {
    ensure!(locations.len() <= 50_000, "too many SNOW4 sites");
    validate_locations(locations)?;
    locations
        .iter()
        .map(|p| {
            let (column, row, latitude, longitude) =
                locate(p.latitude, p.longitude).with_context(|| format!("site {:?}", p.id))?;
            Ok(Site {
                id: p.id.clone(),
                column,
                row,
                latitude,
                longitude,
                values: Vec::new(),
            })
        })
        .collect()
}

fn fields(input: &mut dyn Read, valid: &[DateTime<Utc>], sites: &mut [Site]) -> Result<()> {
    let mut reader = BufReader::new(input);
    let mut rows = vec![vec![]; NY];
    for (i, s) in sites.iter().enumerate() {
        rows[s.row].push(i);
    }
    let mut line = [0u8; LINE];
    for time in valid {
        if valid.len() > 1 {
            let mut header = [0u8; 11];
            reader.read_exact(&mut header)?;
            ensure!(
                header == format!("  {}\n", time.format("%y%m%d%H")).as_bytes(),
                "wrong SNOW4 hourly timestamp"
            );
        }
        for group in &rows {
            reader.read_exact(&mut line)?;
            ensure!(line[LINE - 1] == b'\n', "invalid SNOW4 row width");
            for &i in group {
                let start = sites[i].column * 7;
                let value = std::str::from_utf8(&line[start..start + 7])?
                    .trim()
                    .parse::<f32>()?;
                ensure!(value.is_finite(), "invalid SNOW4 value");
                sites[i].values.push((value != -99.9).then_some(value));
            }
        }
    }
    ensure!(reader.read(&mut [0])? == 0, "trailing SNOW4 data");
    Ok(())
}

impl Client {
    /// Read the selected run at all sites from one ZIP, without writing any grids to disk.
    pub async fn snow4(
        &self,
        q: &Query,
        locations: &[Location],
        max_bytes: usize,
    ) -> Result<Report> {
        let q = q.normalized()?;
        ensure!(q.model == "snow4", "expected a SNOW4 query");
        let mut sites = sites(locations)?;
        let end = q.valid_time()?;
        let daily = q.product.starts_with('g');
        let valid = if daily {
            vec![end]
        } else {
            (0..6)
                .rev()
                .map(|i| {
                    end.checked_sub_signed(Duration::hours(i))
                        .context("SNOW4 time out of range")
                })
                .collect::<Result<Vec<_>>>()?
        };
        let unit = if q.product == "gdn" || q.product.starts_with("obdn") {
            "cm"
        } else {
            "mm"
        };
        let url = q.resolve()?.remove(0).url;
        let data = self
            .bounded_body(&url, None, max_bytes.min(8 * 1024 * 1024), "SNOW4 grid")
            .await?;
        tokio::task::spawn_blocking(move || {
            let name = url
                .rsplit('/')
                .next()
                .and_then(|x| x.strip_suffix(".zip"))
                .context("invalid SNOW4 archive name")?;
            crate::single_zip::decode_with_name(&data, b".asc", 32 * 1024 * 1024, |member, r| {
                ensure!(member == name.as_bytes(), "unexpected SNOW4 member name");
                fields(r, &valid, &mut sites)
            })?;
            Ok(Report {
                product: q.product,
                run: q.run,
                valid,
                unit,
                sites,
                bytes: data.len(),
                url,
            })
        })
        .await?
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn official_grid_coordinates() {
        for (y, x, i, j, lat, lon) in [
            (51., 9., 229, 441, 51., 9.),
            (52.52, 13.4, 542, 624, 52.5191, 13.4053),
            (48.13, 11.57, 427, 104, 48.1304, 11.5694),
        ] {
            let (col, row, cy, cx) = locate(y, x).unwrap();
            assert_eq!((col, row), (i, j));
            assert!((cy - lat).abs() < 0.00006 && (cx - lon).abs() < 0.00006);
        }
        assert!(!contains(0., 0.));
    }
    #[test]
    fn fixed_width_cells_missing_and_truncation() {
        let mut records = sites(&[Location {
            id: "origin".into(),
            latitude: 51.,
            longitude: 9.,
        }])
        .unwrap();
        let date = "2026-12-20T06:00:00Z".parse().unwrap();
        let mut bytes = format!("{}\n", "  -99.9".repeat(NX))
            .repeat(NY)
            .into_bytes();
        fields(&mut bytes.as_slice(), &[date], &mut records).unwrap();
        assert_eq!(records[0].values, [None]);
        let k = 441 * LINE + 229 * 7;
        bytes[k..k + 7].copy_from_slice(b"   14.5");
        fields(&mut bytes.as_slice(), &[date], &mut records).unwrap();
        assert_eq!(records[0].values[1], Some(14.5));
        assert!(fields(&mut &bytes[..7], &[date], &mut records).is_err());
        assert!(fields(&mut bytes.as_slice(), &[date, date], &mut records).is_err());
    }
}
