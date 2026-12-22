//! DWD's fixed-width, Latin-1 station directory uses degrees and minutes.
use crate::{Client, location::coordinates};
use anyhow::{Context, Result, ensure};
use serde::Serialize;

const DIRECTORY: &str = "https://www.dwd.de/DE/leistungen/met_verfahren_mosmix/mosmix_stationskatalog.cfg?view=nasPublication&nn=16102";

#[derive(Clone, Debug, Default, Serialize)]
pub struct Station {
    pub id: String,
    pub name: Option<String>,
    pub icao: Option<String>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub elevation_m: Option<f64>,
    pub distance_km: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct Stations {
    pub url: &'static str,
    pub bytes: usize,
    pub matches: usize,
    pub stations: Vec<Station>,
}

fn degrees(raw: &[u8]) -> Result<f64> {
    let text = std::str::from_utf8(raw)?.trim();
    let (d, m) = text.split_once('.').context("expected degrees.minutes")?;
    let minutes = m.parse::<u8>()?;
    // The provider occasionally uses .60 to denote the next degree.
    ensure!(m.len() == 2 && minutes <= 60, "invalid station minutes");
    let d = d.parse::<i16>()?.unsigned_abs();
    Ok((f64::from(d) + f64::from(minutes) / 60.) * if text.starts_with('-') { -1. } else { 1. })
}

fn parse(raw: &[u8]) -> Result<Vec<Station>> {
    let mut lines = raw.split(|b| *b == b'\n');
    ensure!(
        lines
            .next()
            .is_some_and(|s| s.starts_with(b"ID    ICAO NAME"))
            && lines.next().is_some_and(|s| s.starts_with(b"----- ---- ")),
        "unexpected DWD station header"
    );
    let mut records = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for line in lines {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.is_empty() {
            continue;
        }
        ensure!(line.len() == 52, "unexpected DWD station record width");
        let id = std::str::from_utf8(&line[..5])?.trim();
        let code = std::str::from_utf8(&line[6..10])?;
        ensure!(
            super::code(id, 4) && seen.insert(id) && (code == "----" || super::code(code, 4)),
            "invalid or duplicate DWD station code"
        );
        let (lat, lon) = (degrees(&line[32..38])?, degrees(&line[39..46])?);
        coordinates(lat, lon)?;
        let name: String = line[11..31].iter().copied().map(char::from).collect();
        records.push(Station {
            id: id.into(),
            name: Some(name.trim().into()),
            icao: (code != "----").then(|| code.into()),
            latitude: Some(lat),
            longitude: Some(lon),
            elevation_m: Some(
                std::str::from_utf8(&line[47..])?
                    .trim()
                    .parse::<i32>()?
                    .into(),
            ),
            distance_km: None,
        });
    }
    ensure!(!records.is_empty(), "empty DWD station directory");
    Ok(records)
}

pub(super) fn km((y, x): (f64, f64), lat: f64, lon: f64) -> f64 {
    let h = ((lat - y).to_radians() / 2.).sin().powi(2)
        + lat.to_radians().cos()
            * y.to_radians().cos()
            * ((lon - x).to_radians() / 2.).sin().powi(2);
    12742.0176 * h.clamp(0., 1.).sqrt().asin()
}

fn search(
    data: &[Station],
    term: &str,
    near: Option<(f64, f64)>,
    limit: usize,
    bytes: usize,
) -> Stations {
    let term = term.trim().to_uppercase();
    let mut hits: Vec<_> = data
        .iter()
        .filter(|s| {
            term.is_empty()
                || s.id.contains(&term)
                || s.icao.as_ref().is_some_and(|c| c.contains(&term))
                || s.name
                    .as_ref()
                    .is_some_and(|n| n.to_uppercase().contains(&term))
        })
        .map(|s| {
            (
                s,
                near.map(|p| km(p, s.latitude.unwrap(), s.longitude.unwrap()))
                    .unwrap_or_default(),
            )
        })
        .collect();
    let matches = hits.len();
    let cmp =
        |a: &(&Station, f64), b: &(&Station, f64)| a.1.total_cmp(&b.1).then(a.0.id.cmp(&b.0.id));
    if hits.len() > limit {
        hits.select_nth_unstable_by(limit, cmp);
        hits.truncate(limit);
    }
    hits.sort_unstable_by(cmp);
    let stations = hits
        .into_iter()
        .map(|(s, d)| Station {
            distance_km: near.map(|_| d),
            ..s.clone()
        })
        .collect();
    Stations {
        url: DIRECTORY,
        bytes,
        matches,
        stations,
    }
}

impl Client {
    pub(super) async fn station_directory(&self, max_bytes: usize) -> Result<(&[Station], usize)> {
        let mut bytes = 0;
        let records = self
            .mos_stations
            .get_or_try_init(|| async {
                let raw = self
                    .bounded_body(
                        DIRECTORY,
                        None,
                        max_bytes.min(1024 * 1024),
                        "DWD station catalog",
                    )
                    .await?;
                bytes = raw.len();
                parse(&raw)
            })
            .await?;
        Ok((records, bytes))
    }

    /// Look up DWD station IDs, ICAO codes and names, optionally by great-circle distance.
    /// The directory is shared by all clones of this client after the first successful lookup.
    pub async fn stations(
        &self,
        term: &str,
        near: Option<(f64, f64)>,
        limit: usize,
        max_bytes: usize,
    ) -> Result<Stations> {
        self.find_stations(term, near, limit, max_bytes, false)
            .await
    }

    /// Search the separate road-weather or general DWD station directory.
    pub async fn find_stations(
        &self,
        term: &str,
        near: Option<(f64, f64)>,
        limit: usize,
        max_bytes: usize,
        road: bool,
    ) -> Result<Stations> {
        ensure!(
            (1..=20000).contains(&limit) && max_bytes > 0,
            "expected 1..20000 stations and a positive transfer limit"
        );
        if let Some((y, x)) = near {
            coordinates(y, x)?;
        }
        if road {
            let mut bytes = 0;
            let records = self
                .road_stations
                .get_or_try_init(|| async {
                    let raw = self
                        .bounded_body(
                            super::road::DIRECTORY,
                            None,
                            max_bytes.min(524288),
                            "road station catalog",
                        )
                        .await?;
                    bytes = raw.len();
                    super::road::directory(&raw)
                })
                .await?;
            let mut result = search(records, term, near, limit, bytes);
            result.url = super::road::DIRECTORY;
            return Ok(result);
        }
        let (records, bytes) = self.station_directory(max_bytes).await?;
        Ok(search(records, term, near, limit, bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn station_directory_degrees_and_nearest() {
        let raw=b"ID    ICAO NAME                 LAT    LON     ELEV\r\n----- ---- -------------------- -----  ------- -----\r\n72530 KORD CHICAGO               41.59  -87.54   203\r\n98429 ---- NINOY AQUINO/INTL.    14.31  121.00    14\r\n";
        let data = parse(raw).unwrap();
        let s = search(&data, "", Some((14.52, 121.)), 1, 0);
        assert_eq!(s.matches, 2);
        assert_eq!(s.stations[0].id, "98429");
        assert!(s.stations[0].distance_km.unwrap() < 0.4);
        let s = search(&data, "kord", None, 1, 0);
        assert_eq!(s.stations[0].longitude, Some(-87.9));
        assert_eq!(degrees(b" -0.30").unwrap(), -0.5);
        assert_eq!(degrees(b"41.60").unwrap(), 42.);
        assert!(km((0., 179.99), 0., -179.99) < 2.3);
        assert!(parse(&raw[..raw.len() - 8]).is_err());
    }
}
