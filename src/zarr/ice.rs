//! Sparse, read-only access to Planette seasonal and subseasonal stores.
//! Resolve main once per request. All subsequent reads use immutable IDs.
//! No path or external URL from a manifest is ever used as a network target.
mod stream;
mod table;
#[cfg(test)]
mod tests;
use super::{Array, Client, Location, Point, Report, Selection, read::Reader};
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use std::collections::BTreeMap;
use table::Table;

const SEAS: &str = "https://planette-c3s-seasonal-forecasts.s3.us-east-2.amazonaws.com/seas5_ic";
const IFS: &str = "https://planette-ifs-46-day.s3.us-east-2.amazonaws.com";
const SINGLE: &str = "/single/1platx1plon/";
const PRESSURE: &str = "/pressure/1platx1plon/";
const ATM: &str = "/single/1p5latx1p5lon/";
const PL: &str = "/pressure/1p5latx1p5lon/";
const STORES: &[(&str, &str, &str, &str)] = &[
    ("seas5", SEAS, "forecast", SINGLE),
    ("seas5-pl", SEAS, "forecast", PRESSURE),
    ("seas5-hindcast", SEAS, "hindcast", SINGLE),
    ("seas5-hindcast-pl", SEAS, "hindcast", PRESSURE),
    ("ifs-46", IFS, "forecasts", ATM),
    ("ifs-46-pl", IFS, "forecasts", PL),
    ("ifs-46-reforecast", IFS, "reforecasts", ATM),
    ("ifs-46-reforecast-pl", IFS, "reforecasts", PL),
    ("ifs-46-reforecast-ocean", IFS, "reforecasts", SINGLE),
];

/// Named Planette SEAS5 and IFS 46-day Icechunk stores.
pub fn seasonal_stores() -> impl ExactSizeIterator<Item = &'static str> {
    STORES.iter().map(|s| s.0)
}

pub(super) struct Store {
    base: String,
    group: &'static str,
}

type Id = [u8; 12];
type NodeId = [u8; 8];

fn key(id: Id) -> String {
    const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    let num =
        (u128::from_be_bytes(std::array::from_fn(|i| if i < 4 { 0 } else { id[i - 4] }))) << 4;
    (0..20)
        .rev()
        .map(|i| LETTERS[((num >> (i * 5)) & 31) as usize] as char)
        .collect()
}

async fn metadata(reader: &mut Reader<'_>, file: &str, kind: u8) -> Result<Vec<u8>> {
    let b = reader.whole(file, 8 << 20).await?;
    decode(&b, kind)
}
fn decode(b: &[u8], kind: u8) -> Result<Vec<u8>> {
    ensure!(
        b.len() > 39 && b.starts_with("ICE🧊CHUNK".as_bytes()) && b[36..39] == [2, kind, 1],
        "unsupported Icechunk header"
    );
    stream::unpack(&b[39..], 32 << 20)
}
fn main_branch(data: &[u8]) -> Result<Id> {
    let repo = Table::root(data)?;
    ensure!(
        repo.number::<1>(0)? == [2] && repo.child(5)?.number::<1>(0)?[0] <= 1,
        "unknown or offline Icechunk repository"
    );
    let branches = repo.list(2)?;
    ensure!(branches.len <= 4096, "too many branches");
    for branch in branches.iter() {
        let branch = branch?;
        if branch.bytes(0)? == b"main" {
            let i = u32::from_le_bytes(branch.number(1)?) as usize;
            return repo.list(4)?.get(i)?.id(0);
        }
    }
    bail!("no main branch in Icechunk repository")
}

struct Node {
    id: NodeId,
    manifest: Option<Id>,
    array: Array,
}
type Nodes = BTreeMap<String, Node>;
impl Node {
    fn parse(t: Table<'_>) -> Result<Self> {
        let b = t.bytes(2)?;
        ensure!(b.len() <= 65536, "oversized Zarr metadata");
        let mut meta: Value = serde_json::from_slice(b)?;
        let c = &meta["codecs"];
        let dtype = match meta["data_type"].as_str() {
            Some("float32") => "<f4",
            Some("float64") => "<f8",
            Some("int32") => "<i4",
            Some("int64") => "<i8",
            Some("uint8") => "|u1",
            _ => bail!("unsupported seasonal data type"),
        };
        ensure!(
            meta["node_type"] == "array"
                && meta["zarr_format"] == 3
                && meta["chunk_grid"]["name"] == "regular"
                && c.as_array().is_some_and(|v| v.len() == 2)
                && c[0]["name"] == "bytes"
                && (dtype == "|u1" || c[0]["configuration"]["endian"] == "little")
                && c[1]["name"] == "zstd"
                && c[1]["configuration"]["checksum"] == false
                && meta["storage_transformers"]
                    .as_array()
                    .is_some_and(Vec::is_empty),
            "unsupported seasonal Zarr layout"
        );
        let array = Array {
            zarr_format: 3,
            order: "C".into(),
            dimension_separator: Some("/".into()),
            dtype: dtype.into(),
            compressor: c[1].clone(),
            filters: Value::Null,
            dimensions: serde_json::from_value(meta["dimension_names"].take())?,
            shape: serde_json::from_value(meta["shape"].take())?,
            chunks: serde_json::from_value(
                meta["chunk_grid"]["configuration"]["chunk_shape"].take(),
            )?,
            units: meta["attributes"]["units"].as_str().map(str::to_string),
            attributes: meta["attributes"].take(),
            fill_value: meta["fill_value"].take(),
        };
        let dims = array.dimensions.len();
        ensure!(
            (1..=6).contains(&dims)
                && array.shape.len() == dims
                && array.chunks.len() == dims
                && array.shape.iter().all(|x| (1..=1_000_000).contains(x))
                && array.chunks.iter().all(|x| (1..=1_000_000).contains(x))
                && array
                    .dimensions
                    .iter()
                    .enumerate()
                    .all(|(i, d)| super::safe(d) && !array.dimensions[..i].contains(d)),
            "invalid seasonal array dimensions"
        );
        let manifests = t.child(4)?.list(2)?;
        ensure!(manifests.len <= 1, "unsupported split Icechunk manifest");
        Ok(Self {
            id: t.id(0)?,
            manifest: if manifests.len == 1 {
                Some(manifests.get(0)?.id(0)?)
            } else {
                None
            },
            array,
        })
    }
}

fn nodes(data: &[u8], id: Id, group: &str) -> Result<Nodes> {
    let root = Table::root(data)?;
    ensure!(root.id::<12>(0)? == id, "wrong Icechunk snapshot");
    let files = root.list(2)?;
    ensure!(files.len <= 2048, "too many snapshot nodes");
    let mut out = Nodes::new();
    for item in files.iter() {
        let item = item?;
        if item.number::<1>(3)? != [1] {
            continue;
        }
        let path = std::str::from_utf8(item.bytes(1)?)?;
        let Some(name) = path.strip_prefix(group) else {
            continue;
        };
        ensure!(
            name.len() <= 160 && super::safe(name.strip_prefix("status/").unwrap_or(name)),
            "invalid seasonal name"
        );
        ensure!(
            out.insert(
                name.to_string(),
                Node::parse(item).with_context(|| format!("array {name}"))?
            )
            .is_none(),
            "duplicate seasonal array"
        );
    }
    ensure!(!out.is_empty(), "no arrays in seasonal group");
    Ok(out)
}

enum Chunk<'a> {
    Inline(&'a [u8]),
    Native(Id, usize, usize),
}
struct Manifest<'a>(table::List<'a>);
impl<'a> Manifest<'a> {
    fn open(data: &'a [u8], node: &Node) -> Result<Self> {
        let root = Table::root(data)?;
        ensure!(
            Some(root.id(0)?) == node.manifest,
            "wrong Icechunk manifest"
        );
        let arrays = root.list(1)?;
        ensure!(arrays.len <= 2048, "too many arrays in manifest");
        for array in arrays.iter() {
            let array = array?;
            if array.id::<8>(0)? == node.id {
                return Ok(Self(array.list(1)?));
            }
        }
        bail!("missing array in Icechunk manifest")
    }

    // ChunkRef.index is lexicographically sorted by the provider. Search in
    // place, without expanding every entry into a key or retaining its bytes.
    fn find(&self, index: &[u32]) -> Result<Option<Chunk<'a>>> {
        use std::cmp::Ordering;
        let (mut lo, mut hi) = (0, self.0.len);
        while lo < hi {
            let mid = (lo + hi) / 2;
            let t = self.0.get(mid)?;
            let coords = t.indices(0)?;
            ensure!(coords.len() == index.len(), "wrong chunk rank");
            match coords.as_slice().cmp(index) {
                Ordering::Less => lo = mid + 1,
                Ordering::Greater => hi = mid,
                Ordering::Equal => {
                    ensure!(
                        !t.has(5)? && !t.has(8)? && t.has(1)? != t.has(4)?,
                        "external or ambiguous Icechunk reference"
                    );
                    if t.has(1)? {
                        return Ok(Some(Chunk::Inline(t.bytes(1)?)));
                    }
                    let offset = usize::try_from(u64::from_le_bytes(t.number(2)?))?;
                    let length = usize::try_from(u64::from_le_bytes(t.number(3)?))?;
                    ensure!(
                        (1..=256 << 20).contains(&length) && offset.checked_add(length).is_some(),
                        "invalid chunk extent"
                    );
                    return Ok(Some(Chunk::Native(t.id(4)?, offset, length)));
                }
            }
        }
        Ok(None)
    }
}

impl Node {
    async fn manifest(&self, reader: &mut Reader<'_>) -> Result<Vec<u8>> {
        let id = self.manifest.context("array has no published data")?;
        metadata(reader, &format!("manifests/{}", key(id)), 2).await
    }
    async fn axis(
        &self,
        client: &Client,
        base: &str,
        limit: usize,
    ) -> Result<(Vec<f64>, super::Transfer)> {
        let a = &self.array;
        ensure!(a.shape.len() == 1, "expected one dimensional coordinate");
        let width = match a.dtype.as_str() {
            "<f8" | "<i8" => 8,
            "<i4" => 4,
            _ => bail!("bad seasonal axis type"),
        };
        let mut reader = Reader::new(client, base.to_string(), limit as u64);
        let data = self.manifest(&mut reader).await?;
        let manifest = Manifest::open(&data, self)?;
        let mut axis = Vec::new();
        let (n, chunk) = (a.shape[0], a.chunks[0]);
        ensure!(
            n <= 65536 && chunk <= 65536 && n.div_ceil(chunk) <= 65536,
            "oversized seasonal axis"
        );
        for i in 0..n.div_ceil(chunk) {
            let len = chunk.min(n - axis.len());
            let body;
            let bytes = match manifest.find(&[i as u32])? {
                // Zarr v3 permits an omitted zero chunk. In these stores
                // the first one-element time chunk can be the epoch itself.
                None if a.fill_value.as_f64() == Some(0.) => {
                    axis.resize(axis.len() + len, 0.);
                    continue;
                }
                None => bail!("missing seasonal coordinate chunk"),
                Some(Chunk::Inline(b)) => b,
                Some(Chunk::Native(id, start, size)) => {
                    ensure!(size <= 1 << 20, "oversized coordinate chunk");
                    ensure!(
                        reader.transfer.requests < 64,
                        "too many coordinate requests"
                    );
                    body = reader
                        .range(
                            &format!("{base}/chunks/{}", key(id)),
                            start..start + size,
                            false,
                        )
                        .await?
                        .0;
                    &body
                }
            };
            let raw = stream::unpack(bytes, chunk * width)?;
            ensure!(raw.len() == chunk * width, "bad seasonal coordinate length");
            for v in raw.chunks_exact(width).take(len) {
                let x = match a.dtype.as_str() {
                    "<f8" => f64::from_le_bytes(v.try_into()?),
                    "<i8" => i64::from_le_bytes(v.try_into()?) as f64,
                    _ => i32::from_le_bytes(v.try_into()?) as f64,
                };
                ensure!(x.is_finite(), "missing seasonal coordinate");
                axis.push(x)
            }
        }
        ensure!(
            axis.windows(2).all(|v| v[0] < v[1]) || axis.windows(2).all(|v| v[0] > v[1]),
            "expected strictly monotonic seasonal coordinates"
        );
        Ok((axis, reader.transfer))
    }
}

struct Prepared<'a> {
    node: &'a Node,
    flags: &'a Node,
    coords: BTreeMap<String, Array>,
    axes: BTreeMap<String, Vec<f64>>,
}

impl Manifest<'_> {
    fn status(&self, i: usize) -> Result<u8> {
        match self.find(&[i as u32])? {
            Some(Chunk::Inline(b)) => {
                let code = stream::unpack(b, 1)?;
                code.first().copied().context("empty initialization status")
            }
            Some(Chunk::Native(..)) => bail!("unsupported external status"),
            None => Ok(255),
        }
    }
}
impl Store {
    pub fn resolve(name: &str) -> Option<Self> {
        let &(_, bucket, dir, group) = STORES.iter().find(|s| s.0 == name)?;
        Some(Self {
            base: format!("{bucket}/{dir}"),
            group,
        })
    }
    async fn open(&self, r: &mut Reader<'_>) -> Result<Nodes> {
        let id = main_branch(&metadata(r, "repo", 6).await?)?;
        let snapshot = key(id);
        let data = metadata(r, &format!("snapshots/{snapshot}"), 1).await?;
        let nodes = nodes(&data, id, self.group)?;
        r.transfer.snapshot = Some(snapshot);
        Ok(nodes)
    }

    async fn prepare<'a>(
        &self,
        client: &Client,
        r: &mut Reader<'_>,
        nodes: &'a Nodes,
        field: &str,
    ) -> Result<Prepared<'a>> {
        let node = nodes
            .get(field)
            .context("unknown seasonal field, omit --field to list arrays")?;
        let a = &node.array;
        let dims = [
            "number",
            "init_time",
            "lead",
            "pressure_level",
            "lat",
            "lon",
        ];
        let surface = ["number", "init_time", "lead", "lat", "lon"];
        ensure!(
            a.dtype == "<f4"
                && a.fill_value == "NaN"
                && (a.dimensions == dims || a.dimensions == surface),
            "expected a seasonal forecast field"
        );
        let mut coords = BTreeMap::new();
        for (d, &n) in a.dimensions.iter().zip(&a.shape) {
            let axis = &nodes.get(d).context("missing seasonal coordinate")?.array;
            ensure!(
                axis.shape == [n] && axis.dimensions == [d.as_str()],
                "invalid seasonal axis {d}"
            );
            coords.insert(d.clone(), axis.clone());
        }
        let flags = nodes
            .get(&format!("status/{}", field))
            .context("missing seasonal status")?;
        ensure!(
            flags.array.shape == coords["init_time"].shape,
            "mismatched status dates"
        );
        ensure!(
            flags.array.dtype == "|u1"
                && flags.array.dimensions == ["init_time"]
                && flags.array.chunks == [1]
                && flags.array.fill_value == 255
                && flags.array.attributes["flag_values"][0] == 0
                && flags.array.attributes["flag_meanings"]
                    .as_str()
                    .is_some_and(|s| s.starts_with("valid_data ")),
            "unsupported seasonal status flags"
        );

        let status_time = &nodes
            .get("status/init_time")
            .context("missing status dates")?
            .array;
        ensure!(
            status_time.dimensions == ["init_time"]
                && status_time.shape == coords["init_time"].shape
                && super::select::epoch(status_time)?
                    == super::select::epoch(&coords["init_time"])?
                && coords["lead"].units.as_deref() == Some("days"),
            "invalid seasonal time units"
        );
        let mut dims = a.dimensions.clone();
        dims.push("status/init_time".into());
        let mut axes = self.axes(client, r, nodes, &dims).await?;
        ensure!(
            axes["init_time"] == axes["status/init_time"],
            "misaligned seasonal status"
        );
        axes.remove("status/init_time");
        Ok(Prepared {
            node,
            flags,
            coords,
            axes,
        })
    }
    pub async fn read(
        &self,
        client: &Client,
        q: Option<&Selection>,
        sites: &[Location],
        max: u64,
    ) -> Result<Report> {
        let mut r = Reader::new(client, self.base.clone(), max);
        let nodes = self.open(&mut r).await?;
        let points = if let Some(q) = q {
            ensure!(
                q.run.is_some() || q.indices.contains_key("init_time"),
                "select a run or init_time index"
            );
            let Prepared {
                node,
                flags,
                coords,
                axes,
            } = self.prepare(client, &mut r, &nodes, &q.field).await?;
            let mut out = q
                .points_with_axes(&mut r, &coords, &node.array, sites, Some(axes))
                .await?;
            flags.check_status(&mut r, &out).await?;
            r.transfer.field_bytes = 0;
            let values = node.sample(&mut r, &out).await?;
            for (point, value) in out.iter_mut().zip(values) {
                point.value = value;
            }
            out
        } else {
            Vec::new()
        };
        let arrays = nodes
            .into_iter()
            .filter(|(k, _)| !k.contains('/') && q.is_none_or(|q| &q.field == k))
            .map(|(k, v)| (k, v.array))
            .collect();
        Ok(Report {
            coverage: None,
            transfer: r.transfer,
            arrays,
            points,
        })
    }
    async fn axes(
        &self,
        client: &Client,
        r: &mut Reader<'_>,
        nodes: &Nodes,
        dims: &[String],
    ) -> Result<BTreeMap<String, Vec<f64>>> {
        use futures_util::{StreamExt, stream};
        let mut result = BTreeMap::new();
        // Reserve bounded shares before concurrent reads. Each axis lives
        // in an independent manifest, normally a few hundred bytes.
        let limit = (r.remaining / dims.len()).min(1 << 20);
        let mut pending = Vec::with_capacity(dims.len());
        for d in dims {
            pending.push(nodes[d].axis(client, &self.base, limit));
        }
        let mut tasks = stream::iter(pending).buffered(4);
        for d in dims {
            let (v, t) = tasks
                .next()
                .await
                .context("missing axis")?
                .with_context(|| format!("reading {d}"))?;
            r.remaining -= t.bytes as usize;
            r.transfer.bytes += t.bytes;
            r.transfer.requests += t.requests;
            result.insert(d.clone(), v);
        }
        Ok(result)
    }
}

impl Node {
    async fn check_status(&self, r: &mut Reader<'_>, points: &[Point]) -> Result<()> {
        let data = self.manifest(r).await?;
        let mf = Manifest::open(&data, self)?;
        let mut seen = std::collections::BTreeSet::new();
        for p in points {
            let i = p.indices["init_time"];
            if seen.insert(i) {
                let status = mf.status(i)?;
                ensure!(
                    status == 0,
                    "unavailable seasonal initialization {:?}, status {status}",
                    p.time
                );
            }
        }
        Ok(())
    }

    async fn sample(&self, r: &mut Reader<'_>, points: &[Point]) -> Result<Vec<Option<f64>>> {
        let a = &self.array;
        let size = a
            .chunks
            .iter()
            .try_fold(4usize, |x, v| x.checked_mul(*v))
            .context("chunk size overflow")?;
        ensure!(size <= 128 << 20, "seasonal chunk too large");
        let mut chunks = BTreeMap::<Vec<u32>, Vec<(usize, usize)>>::new();
        for (i, p) in points.iter().enumerate() {
            let mut index = Vec::new();
            let mut flat = 0;
            for (d, &n) in a.dimensions.iter().zip(&a.chunks) {
                let j = p.indices[d];
                index.push((j / n) as u32);
                flat = flat * n + j % n;
            }
            chunks.entry(index).or_default().push((flat * 4, i));
        }
        ensure!(chunks.len() <= 128, "over 128 seasonal chunks");
        let data = self.manifest(r).await?;
        let mf = Manifest::open(&data, self)?;
        let mut out = vec![None; points.len()];
        for (index, mut slots) in chunks {
            let Some(Chunk::Native(id, offset, len)) = mf.find(&index)? else {
                bail!("no published chunk at {index:?}, check the run, level, member and lead")
            };
            slots.sort_unstable();
            r.transfer.field_object_bytes += len as u64;
            r.transfer.chunks += 1;
            let url = format!("{}/chunks/{}", r.base, key(id));
            stream::sample(r, &url, offset..offset + len, size, a, &slots, &mut out).await?;
        }
        Ok(out)
    }
}

#[derive(Debug, serde::Serialize)]
pub struct SeasonalRun {
    pub time: chrono::DateTime<chrono::Utc>,
    /// Provider status. Zero is valid, 255 denotes an absent status record.
    pub status: u8,
}

#[derive(Debug, serde::Serialize)]
pub struct SeasonalRuns {
    pub transfer: super::Transfer,
    pub field: String,
    pub runs: Vec<SeasonalRun>,
    pub members: Vec<f64>,
    pub lead_hours: Vec<f64>,
    pub pressure_levels_hpa: Vec<f64>,
}

impl Client {
    /// List initialization dates, per-field status and exact forecast selectors
    /// from a single Icechunk snapshot. No field data is transferred.
    pub async fn seasonal_runs(
        &self,
        store: &str,
        field: &str,
        max_bytes: u64,
    ) -> Result<SeasonalRuns> {
        ensure!(
            (1..=128 * 1024 * 1024).contains(&max_bytes),
            "invalid seasonal byte limit"
        );
        let store =
            Store::resolve(store.trim_end_matches('/')).context("unknown seasonal store")?;
        let mut reader = Reader::new(self, store.base.clone(), max_bytes);
        let nodes = store.open(&mut reader).await?;
        let Prepared {
            flags,
            coords,
            mut axes,
            ..
        } = store.prepare(self, &mut reader, &nodes, field).await?;
        let (epoch, unit) = super::select::epoch(&coords["init_time"])?;
        let data = flags.manifest(&mut reader).await?;
        let mf = Manifest::open(&data, flags)?;
        let mut runs = Vec::new();
        for (i, t) in axes["init_time"].iter().enumerate() {
            runs.push(SeasonalRun {
                time: super::select::advance(epoch, t * unit)?,
                status: mf.status(i)?,
            });
        }
        Ok(SeasonalRuns {
            field: field.to_string(),
            runs,
            transfer: reader.transfer,
            members: axes.remove("number").unwrap_or_default(),
            lead_hours: axes["lead"].iter().map(|x| x * 24.).collect(),
            pressure_levels_hpa: axes.remove("pressure_level").unwrap_or_default(),
        })
    }
}
