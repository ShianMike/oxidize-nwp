//! Time-indexed objects in the rolling and annual OM stores. Each value is
//! identified by valid time. A rolling file may span several forecast runs.
use super::{
    Cell, ROOT, Transfer, reader::read_values, storage::Object, validate_id, variable::Variable,
};
use crate::Client;
use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Datelike, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Serialize)]
pub struct Archive {
    pub collection: String,
    pub variables: Vec<String>,
    pub metadata: Option<ArchiveMetadata>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ArchiveMetadata {
    pub temporal_resolution_seconds: i64,
    pub chunk_time_length: Option<i64>,
    pub crs_wkt: Option<String>,
    #[serde(with = "chrono::serde::ts_seconds")]
    pub data_end_time: DateTime<Utc>,
    #[serde(with = "chrono::serde::ts_seconds_option", default)]
    pub last_run_initialisation_time: Option<DateTime<Utc>>,
}

/// The endpoints are inclusive, in UTC, and must be on native time steps.
#[derive(Clone, Copy, Debug)]
pub struct Period {
    pub start: DateTime<Utc>,
    pub end: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct History {
    pub collection: String,
    pub variable: String,
    pub times: Vec<DateTime<Utc>>,
    pub values: Vec<Option<f32>>,
    pub segments: Vec<Segment>,
}

#[derive(Debug, Serialize)]
pub struct Segment {
    pub first: DateTime<Utc>,
    pub last: DateTime<Utc>,
    pub row: usize,
    pub column: usize,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub units: Option<String>,
    pub transfer: Transfer,
}

#[derive(Clone, Copy)]
enum Axis {
    Fixed(i64),
    Monday,
    Month,
}

// Chunk numbers count steps since 1970. EC46 labels a week by its Monday,
// four days after the epoch weekday. SEAS5 stores consecutive calendar months.
// The 31-day field in its manifest is a cadence tag, unsuitable for date math.
impl Axis {
    fn new(id: &str, dt: i64) -> Result<Self> {
        match (id, dt) {
            ("ecmwf_ec46_weekly", 604800) => Ok(Self::Monday),
            ("ecmwf_seas5_monthly", 2678400) => Ok(Self::Month),
            (_, 1..=86400) => Ok(Self::Fixed(dt)),
            _ => anyhow::bail!("unknown archive cadence {dt} for {id}"),
        }
    }

    fn index(self, t: DateTime<Utc>) -> i64 {
        match self {
            Self::Fixed(dt) => t.timestamp().div_euclid(dt),
            Self::Monday => (t.timestamp() - 4 * 86400).div_euclid(604800),
            Self::Month => i64::from(t.year() - 1970) * 12 + i64::from(t.month0()),
        }
    }

    fn time(self, i: i64) -> Result<DateTime<Utc>> {
        match self {
            Self::Fixed(dt) => DateTime::from_timestamp(i * dt, 0),
            Self::Monday => DateTime::from_timestamp(i * 604800 + 4 * 86400, 0),
            Self::Month => Utc
                .with_ymd_and_hms(
                    i32::try_from(1970 + i.div_euclid(12))?,
                    i.rem_euclid(12) as u32 + 1,
                    1,
                    0,
                    0,
                    0,
                )
                .single(),
        }
        .context("time outside the archive date range")
    }

    fn times(self, period: Period) -> Result<Vec<DateTime<Utc>>> {
        ensure!(period.end >= period.start, "end before start");
        for t in [period.start, period.end] {
            let aligned = self.time(self.index(t))?;
            ensure!(
                t == aligned,
                "time {t} is off the archive grid, preceding step is {aligned}"
            );
        }
        let start = self.index(period.start);
        let end = self.index(period.end);
        ensure!(
            end - start < 65536,
            "history selection exceeds 65536 time steps"
        );
        (start..=end).map(|i| self.time(i)).collect()
    }
}

impl Archive {
    /// Final valid time implied by the provider's end marker. An individual
    /// variable may still have missing values or end earlier.
    pub fn last_time(&self) -> Result<DateTime<Utc>> {
        let meta = self
            .metadata
            .as_ref()
            .context("static collection has no forecast archive")?;
        let axis = Axis::new(&self.collection, meta.temporal_resolution_seconds)?;
        let end = meta.data_end_time;
        let i = axis.index(end);
        // The end marker for a monthly array can be a day into the next month.
        let exclusive = matches!(axis, Axis::Month) || axis.time(i)? == end;
        axis.time(i - i64::from(exclusive))
    }
}

struct Part {
    key: String,
    offset: usize,
    steps: usize,
    take: usize,
}

fn plan(
    keys: &HashSet<String>,
    axis: Axis,
    length: i64,
    first: DateTime<Utc>,
    remaining: usize,
) -> Result<Part> {
    ensure!(
        (1..=1_048_576).contains(&length),
        "invalid archive chunk length"
    );
    let year = first.year();
    let annual = format!("year_{year}.om");
    let index = axis.index(first);
    let (key, offset, steps) = if keys.contains(&annual) {
        let Axis::Fixed(dt) = axis else {
            anyhow::bail!("unexpected calendar layout in {annual}");
        };
        let jan = |y| {
            Utc.with_ymd_and_hms(y, 1, 1, 0, 0, 0)
                .single()
                .context("year outside supported range")
        };
        let jan1 = jan(year)?.timestamp();
        let duration = jan(year + 1)?.timestamp() - jan1;
        ensure!(
            duration % dt == 0 && jan1.rem_euclid(dt) == 0,
            "unsupported annual time step"
        );
        (annual, index - jan1 / dt, duration / dt)
    } else {
        let n = index.div_euclid(length);
        let key = format!("chunk_{n}.om");
        ensure!(
            keys.contains(&key),
            "no published object for {first} (expected {key} or {annual})"
        );
        (key, index.rem_euclid(length), length)
    };
    ensure!((0..steps).contains(&offset), "invalid archive offset");
    let offset = offset as usize;
    let take = remaining.min(steps as usize - offset);
    Ok(Part {
        key,
        offset,
        steps: steps as usize,
        take,
    })
}

impl Client {
    /// Resolve archive variables independently of the model run and spatial catalogs.
    pub async fn om_archive(&self, model: &str) -> Result<Archive> {
        validate_id(model)?;
        let prefix = format!("data/{model}/");
        let mut variables = self.om_folders(&prefix).await?;
        ensure!(!variables.is_empty(), "unknown or empty archive {model}");
        variables.retain(|s| s != "static");
        let metadata = if variables.is_empty() {
            None
        } else {
            let url = format!("{ROOT}/{prefix}static/meta.json");
            Some(serde_json::from_str(&self.text(&url).await?)?)
        };
        Ok(Archive {
            collection: model.into(),
            variables,
            metadata,
        })
    }

    /// Read a location across one or more archive objects without creating
    /// files. The data cap is shared by all segments, excluding catalog lookups.
    pub async fn om_history(
        &self,
        archive: &Archive,
        variable: &str,
        cell: Cell,
        period: Period,
        max_bytes: u64,
    ) -> Result<History> {
        validate_id(&archive.collection)?;
        validate_id(variable)?;
        ensure!(
            archive.variables.iter().any(|s| s == variable),
            "unknown archive variable {variable}"
        );
        let meta = archive
            .metadata
            .as_ref()
            .context("static collection has no forecast archive")?;
        let dt = meta.temporal_resolution_seconds;
        let axis = Axis::new(&archive.collection, dt)?;
        let times = axis.times(period)?;
        let last = archive.last_time()?;
        ensure!(
            period.end <= last,
            "requested period exceeds the last reported step {last}"
        );
        let count = times.len();
        // The legacy Australian manifests omit this property. Both layouts
        // use 12-day files. Every object shape is verified before reading.
        let length = match (meta.chunk_time_length, archive.collection.as_str(), dt) {
            (Some(n), _, _) => n,
            (None, "bom_access_global", 3600) => 288,
            (None, "bom_access_global_ensemble", 10800) => 96,
            _ => anyhow::bail!("archive does not specify a chunk length"),
        };
        let prefix = format!("data/{}/{variable}/", archive.collection);
        let mut token = None;
        let mut keys = HashSet::new();
        loop {
            let page = self.discover("om", &prefix, token.as_deref()).await?;
            for item in page.entries {
                if let Some(key) = item
                    .path
                    .strip_prefix(&prefix)
                    .filter(|s| s.ends_with(".om"))
                {
                    keys.insert(key.to_owned());
                }
            }
            if page.continuation.is_none() {
                break;
            }
            ensure!(
                token != page.continuation && keys.len() <= 100_000,
                "invalid archive pagination"
            );
            token = page.continuation;
        }
        let mut parts = vec![];
        let mut i = 0;
        while i < count {
            let part = plan(&keys, axis, length, times[i], count - i)?;
            i += part.take;
            parts.push(part);
            ensure!(
                parts.len() <= 128,
                "more than 128 archive objects, narrow the date range"
            );
        }
        let mut budget = max_bytes;
        let mut segments = vec![];
        let mut values = Vec::with_capacity(count);
        for part in parts {
            let url = format!("{ROOT}/{prefix}{}", part.key);
            let mut file = Object::remote(self, &url, budget).await?;
            let root = Variable::root(&mut file).await?;
            let array = root.array.as_ref().context("expected a rolling OM array")?;
            let [ny, nx, nt] = array.shape[..] else {
                anyhow::bail!("unsupported archive shape {:?}", array.shape)
            };
            ensure!(
                nt == part.steps,
                "archive time axis has {nt} entries, expected {}",
                part.steps
            );
            let attributes = root.children(&mut file).await?;
            let attr = |name| {
                attributes
                    .iter()
                    .find(|a| a.name == name)
                    .and_then(|a| a.text.as_ref())
            };
            let units = attr("unit").cloned();
            let (row, column, latitude, longitude) = match cell {
                Cell::Index { row, column } => (row, column, None, None),
                Cell::Point { lat, lon } => {
                    let grid = attr("crs_wkt").or(meta.crs_wkt.as_ref()).context(
                        "archive has no geographic metadata, specify --row and --column",
                    )?;
                    let (r, c, y, x) = file.locate(grid, ny, nx, lat, lon).await?;
                    (r, c, Some(y), Some(x))
                }
            };
            let first = times[values.len()];
            let data = read_values(
                &mut file,
                array,
                vec![row, column],
                part.offset,
                part.offset + part.take - 1,
                false,
            )
            .await?;
            values.extend(data);
            let transfer = file.usage.context("expected remote transfer")?;
            budget = budget
                .checked_sub(transfer.total_bytes())
                .context("archive transfer exceeded limit")?;
            segments.push(Segment {
                first,
                last: times[values.len() - 1],
                row,
                column,
                latitude,
                longitude,
                units,
                transfer,
            });
        }
        Ok(History {
            collection: archive.collection.clone(),
            variable: variable.into(),
            times,
            values,
            segments,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn annual_leap_day_and_chunk_boundaries() {
        let keys = ["year_2020.om", "chunk_1387.om"]
            .map(String::from)
            .into_iter()
            .collect();
        let part = plan(
            &keys,
            Axis::Fixed(3600),
            504,
            "2020-12-31T22:00:00Z".parse().unwrap(),
            10,
        )
        .unwrap();
        assert_eq!((part.offset, part.steps, part.take), (8782, 8784, 2));
        let part = plan(
            &keys,
            Axis::Fixed(21600),
            60,
            "2026-12-18T06:00:00Z".parse().unwrap(),
            100,
        )
        .unwrap();
        assert_eq!((part.offset, part.take), (1, 59));
        assert!(
            plan(
                &keys,
                Axis::Fixed(3600),
                504,
                "2022-05-01T00:00:00Z".parse().unwrap(),
                1
            )
            .is_err()
        );
    }
    #[test]
    fn rejects_ambiguous_or_misaligned_archive_requests() {
        let start = "2026-12-18T00:00:00Z".parse().unwrap();
        let end = "2026-12-18T01:00:00Z".parse().unwrap();
        assert_eq!(
            Axis::Fixed(900).times(Period { start, end }).unwrap().len(),
            5
        );
        assert!(Axis::Fixed(10800).times(Period { start, end }).is_err());
        assert!(
            Axis::Fixed(3600)
                .times(Period {
                    start: end,
                    end: start
                })
                .is_err()
        );
        assert!(Axis::new("other", 2678400).is_err());
        assert!(Axis::Month.times(Period { start, end }).is_err());
        assert!(Axis::Monday.times(Period { start, end: start }).is_err());
    }

    #[test]
    fn seasonal_files_use_their_calendar_dates() {
        for (collection, dt, start, end, marker, key, offset, count) in [
            (
                "ecmwf_ec46_weekly",
                604800,
                "2026-12-21",
                "2027-01-25",
                "2027-02-01",
                "chunk_14.om",
                172,
                6,
            ),
            (
                "ecmwf_seas5_monthly",
                2678400,
                "2026-12-01",
                "2027-06-01",
                "2027-07-02",
                "chunk_3.om",
                83,
                7,
            ),
        ] {
            let date = |d| format!("{d}T00:00:00Z").parse::<DateTime<Utc>>().unwrap();
            let start = date(start);
            let end = date(end);
            let axis = Axis::new(collection, dt).unwrap();
            let a = Archive {
                collection: collection.into(),
                variables: vec![],
                metadata: Some(ArchiveMetadata {
                    temporal_resolution_seconds: dt,
                    data_end_time: date(marker),
                    chunk_time_length: Some(200),
                    crs_wkt: None,
                    last_run_initialisation_time: None,
                }),
            };
            assert_eq!(a.last_time().unwrap(), end);
            let times = axis.times(Period { start, end }).unwrap();
            assert_eq!(times.len(), count);
            assert_eq!(times.last(), Some(&end));
            let part = plan(&HashSet::from([key.into()]), axis, 200, start, count).unwrap();
            assert_eq!((part.offset, part.take), (offset, count));
        }
        let feb = "2024-02-01T00:00:00Z".parse().unwrap();
        let march = "2024-03-01T00:00:00Z".parse().unwrap();
        assert_eq!(
            Axis::Month
                .times(Period {
                    start: feb,
                    end: march
                })
                .unwrap(),
            [feb, march]
        );
    }
}
