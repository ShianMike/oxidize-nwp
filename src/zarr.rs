//! Sparse Zarr v2 and selected Icechunk-backed Zarr v3 stores over HTTP. WeatherBench paths are
//! relative to the public datasets bucket. Also accepts direct store URLs.
mod arco;
pub use arco::{Coverage, arco_stores};
mod blosc;
mod hrrr;
mod ice;
pub use ice::{SeasonalRun, SeasonalRuns, seasonal_stores};
mod read;
mod select;

use crate::{Client, Location, validate_locations};
use anyhow::{Context, Result, bail, ensure};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

pub use select::{Point, Selection};

#[derive(Debug, Default, Serialize)]
pub struct Transfer {
    /// Includes consolidated metadata and coordinate payloads.
    pub bytes: u64,
    pub requests: usize,
    pub chunks: usize,
    /// Total encoded size of touched field chunks, excluding coordinates.
    pub field_object_bytes: u64,
    pub field_bytes: u64,
    /// Immutable snapshot backing this read for a versioned seasonal store.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<String>,
}
#[derive(Debug, Serialize)]
pub struct Report<T = Point> {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub coverage: Option<Coverage>,
    pub transfer: Transfer,
    pub arrays: BTreeMap<String, Array>,
    pub points: Vec<T>,
}

/// Samples at one input site, in the order of the selected dimensions.
#[derive(Debug, Serialize)]
pub struct Series {
    pub site: Location,
    pub samples: Vec<Point>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Array {
    pub shape: Vec<usize>,
    pub chunks: Vec<usize>,
    pub dtype: String,
    pub order: String,
    pub compressor: Value,
    pub filters: Value,
    pub fill_value: Value,
    pub zarr_format: u8,
    #[serde(default)]
    pub dimension_separator: Option<String>,
    #[serde(skip_deserializing)]
    pub dimensions: Vec<String>,
    #[serde(skip_deserializing)]
    pub units: Option<String>,
    #[serde(skip_deserializing)]
    pub attributes: Value,
}

fn safe(name: &str) -> bool {
    !name.is_empty()
        && !matches!(name, "." | "..")
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c))
}

fn base_url(store: &str) -> Result<String> {
    let store = store.trim_end_matches('/');
    if store.starts_with("https://") || store.starts_with("http://") {
        let url = reqwest::Url::parse(store)?;
        ensure!(
            url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none(),
            "supply a store URL without credentials, query or fragment"
        );
        Ok(store.into())
    } else {
        ensure!(store.split('/').all(safe), "invalid dataset path");
        Ok(format!(
            "https://storage.googleapis.com/weatherbench2/datasets/{store}"
        ))
    }
}

fn parse(data: &Value) -> Result<BTreeMap<String, Array>> {
    ensure!(
        data["zarr_consolidated_format"] == 1,
        "expected consolidated v2 metadata"
    );
    let meta = data["metadata"]
        .as_object()
        .context("missing Zarr metadata")?;
    let mut arrays = BTreeMap::new();
    for (key, v) in meta {
        let Some(name) = key.strip_suffix("/.zarray") else {
            continue;
        };
        if !name.split('/').all(safe) {
            continue;
        }
        let mut array: Array =
            serde_json::from_value(v.clone()).with_context(|| format!("array {name}"))?;
        let attrs = meta
            .get(&format!("{name}/.zattrs"))
            .cloned()
            .unwrap_or_default();
        array.dimensions =
            serde_json::from_value(attrs["_ARRAY_DIMENSIONS"].clone()).unwrap_or_default();
        array.units = attrs["units"].as_str().map(String::from);
        array.attributes = attrs;
        arrays.insert(name.into(), array);
    }
    ensure!(!arrays.is_empty(), "no arrays in store");
    Ok(arrays)
}

impl Array {
    fn layout(&self) -> Result<(usize, usize)> {
        let n = self.shape.len();
        ensure!(
            self.zarr_format == 2
                && (1..=12).contains(&n)
                && self.dimensions.len() == n
                && self.chunks.len() == n
                && self.shape.iter().chain(&self.chunks).all(|&x| x > 0)
                && self.dimensions.iter().all(|s| safe(s))
                && self
                    .dimensions
                    .iter()
                    .enumerate()
                    .all(|(i, s)| !self.dimensions[..i].contains(s)),
            "expected a named, nonempty v2 array"
        );
        ensure!(
            self.order == "C"
                && matches!(
                    self.dimension_separator.as_deref(),
                    None | Some(".") | Some("/")
                )
                && (self.filters.is_null() || self.filters.as_array().is_some_and(Vec::is_empty)),
            "unsupported array order, separator or filters"
        );
        if !self.compressor.is_null() {
            ensure!(
                self.compressor["id"] == "blosc"
                    && matches!(self.compressor["cname"].as_str(), Some("lz4" | "lz4hc")),
                "expected uncompressed or Blosc LZ4 chunks"
            );
        }
        let width = match self.dtype.as_str() {
            "<f2" | ">f2" => 2,
            "<f4" | "<i4" | ">f4" | ">i4" => 4,
            "<f8" | "<i8" | ">f8" | ">i8" => 8,
            _ => bail!("unsupported dtype {}", self.dtype),
        };
        let size = self
            .chunks
            .iter()
            .try_fold(width, |n: usize, &x| n.checked_mul(x))
            .context("chunk size overflow")?;
        ensure!(size <= i32::MAX as usize, "chunk too large");
        Ok((width, size))
    }

    fn value(&self, b: &[u8]) -> Result<Option<f64>> {
        let x = match self.dtype.as_str() {
            "<f2" => half::f16::from_le_bytes(b.try_into()?).to_f64(),
            ">f2" => half::f16::from_be_bytes(b.try_into()?).to_f64(),
            "<f4" => f32::from_le_bytes(b.try_into()?) as f64,
            ">f4" => f32::from_be_bytes(b.try_into()?) as f64,
            "<f8" => f64::from_le_bytes(b.try_into()?),
            ">f8" => f64::from_be_bytes(b.try_into()?),
            "<i4" => i32::from_le_bytes(b.try_into()?) as f64,
            ">i4" => i32::from_be_bytes(b.try_into()?) as f64,
            "<i8" => i64::from_le_bytes(b.try_into()?) as f64,
            ">i8" => i64::from_be_bytes(b.try_into()?) as f64,
            _ => bail!("invalid data type"),
        };
        if !x.is_finite()
            || [
                &self.fill_value,
                &self.attributes["_FillValue"],
                &self.attributes["missing_value"],
            ]
            .iter()
            .filter_map(|v| v.as_f64())
            .any(|f| {
                x == f
                    || self.dtype.ends_with("f4") && x == f as f32 as f64
                    || self.dtype.ends_with("f2") && x == half::f16::from_f64(f).to_f64()
            })
        {
            return Ok(None);
        }
        let x = x * self.attributes["scale_factor"].as_f64().unwrap_or(1.)
            + self.attributes["add_offset"].as_f64().unwrap_or(0.);
        Ok(x.is_finite().then_some(x))
    }
}

impl Client {
    /// List child prefixes. Returned paths can be passed directly to zarr().
    pub async fn weatherbench(&self, folder: &str) -> Result<Vec<String>> {
        let folder = folder.trim_end_matches('/');
        ensure!(
            folder.is_empty() || folder.split('/').all(safe),
            "invalid dataset folder"
        );
        let prefix = if folder.is_empty() {
            "datasets/".into()
        } else {
            format!("datasets/{folder}/")
        };
        let mut results = Vec::new();
        let mut token = None;
        for _ in 0..32 {
            let page = self
                .discover("weatherbench", &prefix, token.as_deref())
                .await?;
            results.extend(
                page.entries
                    .into_iter()
                    .filter(|e| e.directory)
                    .filter_map(|e| {
                        e.path
                            .strip_prefix("datasets/")
                            .map(|s| s.trim_end_matches('/').to_string())
                    }),
            );
            if page.continuation.is_none() {
                return Ok(results);
            }
            ensure!(token != page.continuation, "catalog pagination repeated");
            token = page.continuation;
        }
        bail!("too many pages, supply a narrower prefix")
    }

    /// Inspect consolidated metadata or read a subset. The limit covers all
    /// successfully returned bodies, including coordinates and block indexes.
    pub async fn zarr(
        &self,
        store: &str,
        query: Option<&Selection>,
        max_bytes: u64,
    ) -> Result<Report> {
        let site = query.map(|q| Location {
            id: "point".into(),
            latitude: q.latitude,
            longitude: q.longitude,
        });
        self.zarr_read(store, query, site.as_slice(), max_bytes)
            .await
    }

    /// Sample a field at several locations under a single transfer budget.
    /// The supplied sites replace the selection's scalar latitude and longitude.
    /// The result preserves input order, including sites sharing a grid cell.
    pub async fn zarr_points(
        &self,
        store: &str,
        query: &Selection,
        sites: &[Location],
        max_bytes: u64,
    ) -> Result<Report<Series>> {
        ensure!(sites.len() <= 1024, "over 1024 Zarr sites");
        validate_locations(sites)?;
        let report = self.zarr_read(store, Some(query), sites, max_bytes).await?;
        ensure!(
            !report.points.is_empty() && report.points.len().is_multiple_of(sites.len()),
            "unexpected number of Zarr samples"
        );
        let count = report.points.len() / sites.len();
        let mut samples = report.points.into_iter();
        Ok(Report {
            transfer: report.transfer,
            arrays: report.arrays,
            coverage: report.coverage,
            points: sites
                .iter()
                .map(|site| Series {
                    site: site.clone(),
                    samples: samples.by_ref().take(count).collect(),
                })
                .collect(),
        })
    }

    async fn zarr_read(
        &self,
        store: &str,
        query: Option<&Selection>,
        sites: &[Location],
        max_bytes: u64,
    ) -> Result<Report> {
        ensure!(
            (1..=128 * 1024 * 1024).contains(&max_bytes),
            "Zarr limit must be 1 to 134217728 bytes"
        );
        if let [site] = sites {
            crate::location::coordinates(site.latitude, site.longitude)?;
        }
        if let Some(store) = ice::Store::resolve(store.trim_end_matches('/')) {
            return store.read(self, query, sites, max_bytes).await;
        }
        let hrrr = hrrr::Store::resolve(store, query)?;
        let arco = arco::url(store);
        let base = match (&hrrr, &arco) {
            (Some(h), _) => h.url.clone(),
            (_, Some(url)) => url.clone(),
            _ => base_url(store)?,
        };
        let mut reader = read::Reader::new(self, base, max_bytes);
        let data: Value =
            serde_json::from_slice(&reader.whole(".zmetadata", 8 * 1024 * 1024).await?)?;
        let coverage = arco
            .map(|_| serde_json::from_value::<Coverage>(data["metadata"][".zattrs"].clone()))
            .transpose()?;
        let mut arrays = parse(&data)?;
        drop(data);
        let mut points = Vec::new();
        if let Some(q) = query {
            let array = arrays
                .get(&q.field)
                .context("unknown field, omit --field to list arrays")?;
            let (width, size) = array.layout()?;
            points = if let Some(h) = hrrr {
                h.points(q, &mut reader, &arrays, array, sites).await?
            } else if let Some(window) = &coverage {
                arco::points(q, &mut reader, &arrays, array, window, sites).await?
            } else {
                q.points(&mut reader, &arrays, array, sites).await?
            };
            // Auxiliary times are metadata. Only the requested field contributes
            // to the comparison with complete encoded field chunks.
            reader.transfer.chunks = 0;
            reader.transfer.field_bytes = 0;
            reader.transfer.field_object_bytes = 0;
            reader
                .sample(array, &q.field, &mut points, width, size)
                .await?;
            arrays.retain(|name, _| *name == q.field);
        }
        Ok(Report {
            coverage,
            transfer: reader.transfer,
            arrays,
            points,
        })
    }
}
