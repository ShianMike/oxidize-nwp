//! Sparse lookups in the public DWD native ICON latitude-band indexes.
//! The LATBAND1 header and its offsets are little endian. A point record
//! stores a unit vector and its original zero-based model column number.
use super::{ROOT, Transfer};
use crate::{Client, geo::wrap};
use anyhow::{Context, Result, ensure};
use futures_util::{StreamExt, TryStreamExt, stream};
use std::{
    collections::HashMap,
    ops::Range,
    sync::{Arc, Mutex},
};
use tokio::sync::OnceCell;

#[derive(Debug, Clone)]
pub(super) struct Hit {
    pub column: usize,
    pub latitude: f64,
    pub longitude: f64,
    pub transfer: Transfer,
}

type Key = (usize, u64, u64);
#[derive(Default, Debug)]
pub(crate) struct Cache(Mutex<HashMap<Key, Arc<OnceCell<Hit>>>>);

impl Cache {
    // Deduplicate in-flight lookups on the same immutable mesh. A failed
    // attempt never poisons the point for a later request with a larger cap.
    pub(super) async fn locate(
        &self,
        client: &Client,
        size: usize,
        lat: f64,
        lon: f64,
        budget: u64,
    ) -> Result<Hit> {
        let mesh = Mesh::known(size)?;
        let lon = wrap(lon);
        let key = (size, lat.to_bits(), lon.to_bits());
        let slot = {
            let mut cache = self
                .0
                .lock()
                .map_err(|_| anyhow::anyhow!("unavailable ICON cache"))?;
            if cache.len() >= 64 && !cache.contains_key(&key) {
                cache.clear();
            }
            cache.entry(key).or_default().clone()
        };
        let mut fresh = false;
        let mut hit = slot
            .get_or_try_init(|| {
                fresh = true;
                let url = format!(
                    "{ROOT}/data/dwd_icon_{}_native/static/grid.bin",
                    mesh.domain
                );
                async move { lookup(client, &url, mesh, lat, lon, budget).await }
            })
            .await?
            .clone();
        if !fresh {
            hit.transfer.bytes = 0;
            hit.transfer.requests = 0;
        }
        Ok(hit)
    }
}

#[derive(Clone, Copy)]
struct Mesh {
    domain: &'static str,
    points: usize,
    number: u32,
    uuid: u128,
}

impl Mesh {
    // D2 deterministic, rapid-update and ensemble fields use the same
    // horizontal mesh. AICON uses the deterministic global mesh.
    fn known(points: usize) -> Result<Self> {
        let (domain, number, uuid) = match points {
            542040 => ("d2", 47, 0xc6b12daa91ad64045b26c1b6452a2a20),
            768608 => ("eu", 62, 0x832c1507fbc73eb384139890094d2c60),
            342428 => ("eu_eps", 63, 0xf0e39c8238525790474a63af800a2dc0),
            2949120 => ("global", 26, 0xa27b8de618c411e4820ab5b098c6a5c0),
            1310720 => ("global_eps", 39, 0x49c340e2248d11e58105c12d5e3b00a4),
            _ => anyhow::bail!("unknown ICON mesh of {points} cells, use --row 0 and --column"),
        };
        Ok(Self {
            domain,
            points,
            number,
            uuid,
        })
    }
}

fn word(b: &[u8], i: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(
        b.get(i..i + 4).context("short ICON index")?.try_into()?,
    ))
}

struct Layout {
    bands: u32,
    first: u32,
    stored: u32,
    buckets: u32,
    directory: u64,
    points: u64,
}

impl Layout {
    fn parse(b: &[u8], mesh: Mesh, size: u64) -> Result<Self> {
        ensure!(
            b.len() == 64 && b.starts_with(b"LATBAND1") && word(b, 8)? == 1,
            "unsupported ICON grid index"
        );
        ensure!(
            word(b, 12)? as usize == mesh.points
                && word(b, 32)? == mesh.number
                && b[40..56] == mesh.uuid.to_be_bytes(),
            "ICON grid identity mismatch"
        );
        let (bands, first, stored, buckets) =
            (word(b, 16)?, word(b, 20)?, word(b, 24)?, word(b, 28)?);
        ensure!(
            (1..=65536).contains(&bands)
                && first < bands
                && stored > 0
                && stored <= bands - first
                && (1..=16_777_216).contains(&buckets),
            "invalid ICON band counts"
        );
        let directory = 64 + u64::from(stored) * 16;
        let points = (directory + (u64::from(buckets) + 1) * 4).next_multiple_of(16);
        ensure!(
            size == points + mesh.points as u64 * 20,
            "inconsistent ICON grid size"
        );
        Ok(Self {
            bands,
            first,
            stored,
            buckets,
            directory,
            points,
        })
    }

    fn band_span(&self, lat: f64, angle: f64) -> Result<Range<u64>> {
        let row =
            |y: f64| (((y + 90.) * self.bands as f64 / 180.).floor() as u32).min(self.bands - 1);
        let start = row(lat - angle).max(self.first);
        let end = (row(lat + angle) + 1).min(self.first + self.stored);
        ensure!(end > start, "point outside native ICON grid");
        let offset = |i| 64 + 16 * u64::from(i - self.first);
        Ok(offset(start)..offset(end))
    }

    // A spherical cap can cross the longitude discontinuity or enclose
    // a pole. Cyclic column distances handle both without splitting a box.
    fn buckets(&self, rows: &[u8], lat: f64, lon: f64, angle: f64) -> Result<Vec<Range<u64>>> {
        let half = if lat.abs() + angle >= 90. {
            180.
        } else {
            (angle.to_radians().sin() / lat.to_radians().cos())
                .min(1.)
                .asin()
                .to_degrees()
        };
        let mut spans = Vec::new();
        let (rows, tail) = rows.as_chunks::<16>();
        ensure!(tail.is_empty(), "truncated ICON band");
        for b in rows {
            let (width, origin, len, at) = (word(b, 0)?, word(b, 4)?, word(b, 8)?, word(b, 12)?);
            ensure!(
                (1..=131072).contains(&width)
                    && origin < width
                    && len <= width
                    && at <= self.buckets
                    && len <= self.buckets - at,
                "invalid ICON band"
            );
            let dx = 360. / f64::from(width);
            for i in 0..len {
                let center = dx * (f64::from((origin + i) % width) + 0.5) - 180.;
                if wrap(center - lon).abs() <= half + dx / 2. {
                    let pos = self.directory + 4 * u64::from(at + i);
                    push_range(&mut spans, pos..pos + 8)?;
                }
            }
        }
        ensure!(!spans.is_empty(), "point outside native ICON grid");
        Ok(spans)
    }
}

fn push_range(spans: &mut Vec<Range<u64>>, range: Range<u64>) -> Result<()> {
    if let Some(last) = spans.last_mut() {
        ensure!(range.start >= last.start, "unordered ICON index");
        if range.start <= last.end {
            last.end = last.end.max(range.end);
            return Ok(());
        }
    }
    ensure!(spans.len() < 32, "fragmented ICON index");
    spans.push(range);
    Ok(())
}

async fn pages(
    client: &Client,
    usage: &mut Transfer,
    spans: Vec<Range<u64>>,
    budget: u64,
) -> Result<Vec<Vec<u8>>> {
    for r in &spans {
        ensure!(
            !r.is_empty() && r.end <= usage.object_bytes,
            "invalid ICON grid range"
        );
        usage.bytes += r.end - r.start;
        usage.requests += 1;
    }
    ensure!(usage.bytes <= budget, "ICON lookup exceeds transfer limit");
    let info = &*usage;
    stream::iter(spans)
        .map(|r| async move {
            let (data, size, tag) = client
                .read_window(&info.url, r.start, r.end - 1, false)
                .await?;
            ensure!(
                size == info.object_bytes && tag == info.validator,
                "ICON index changed during lookup"
            );
            Ok(data)
        })
        .buffered(4)
        .try_collect()
        .await
}

async fn lookup(
    client: &Client,
    url: &str,
    mesh: Mesh,
    lat: f64,
    lon: f64,
    budget: u64,
) -> Result<Hit> {
    ensure!(
        (-90.0..=90.).contains(&lat) && (-180.0..=180.).contains(&lon),
        "invalid coordinates"
    );
    ensure!(budget >= 64, "ICON lookup exceeds transfer limit");
    let (header, size, validator) = client.read_window(url, 0, 63, false).await?;
    ensure!(validator.is_some(), "missing validator for ICON index");
    let layout = Layout::parse(&header, mesh, size)?;
    let mut usage = Transfer {
        url: url.to_owned(),
        object_bytes: size,
        bytes: 64,
        requests: 1,
        validator,
        grid: None,
    };
    // One index band is wider than the nominal model spacing. Allow a
    // small guard for the Float32 directions when selecting buckets.
    let radius = 180. / f64::from(layout.bands);
    let window = radius + 0.00002;
    let bands = layout.band_span(lat, window)?;
    let rows = pages(client, &mut usage, vec![bands], budget).await?;
    let spans = layout.buckets(&rows[0], lat, lon, window)?;
    let directory = pages(client, &mut usage, spans, budget).await?;
    let mut spans = Vec::new();
    for table in directory {
        let mut prev = word(&table, 0)?;
        let (offsets, tail) = table[4..].as_chunks::<4>();
        ensure!(tail.is_empty(), "truncated ICON directory");
        for chunk in offsets {
            let end = word(chunk, 0)?;
            ensure!(
                prev <= end && end as usize <= mesh.points,
                "invalid ICON bucket offsets"
            );
            if prev < end {
                let pos = |i| layout.points + 16 * u64::from(i);
                push_range(&mut spans, pos(prev)..pos(end))?;
            }
            prev = end;
        }
    }
    let blocks = pages(client, &mut usage, spans, budget).await?;
    let (column, latitude, longitude) = nearest(&blocks, lat, lon, radius, mesh.points)?;
    Ok(Hit {
        column,
        latitude,
        longitude,
        transfer: usage,
    })
}

fn nearest(
    blocks: &[Vec<u8>],
    lat: f64,
    lon: f64,
    radius: f64,
    count: usize,
) -> Result<(usize, f64, f64)> {
    let (s, c) = lat.to_radians().sin_cos();
    let (u, v) = lon.to_radians().sin_cos();
    let mut best = None;
    let mut limit = (2. * (radius.to_radians() / 2.).sin()).powi(2);
    for block in blocks {
        let (points, tail) = block.as_chunks::<16>();
        ensure!(tail.is_empty(), "truncated ICON point");
        for p in points {
            let f = |i| -> Result<f64> { Ok(f32::from_bits(word(p, i)?) as f64) };
            let (x, y, z, id) = (f(0)?, f(4)?, f(8)?, word(p, 12)? as usize);
            let length = x.hypot(y).hypot(z);
            ensure!(
                id < count && (length - 1.).abs() < 0.00001,
                "invalid ICON point"
            );
            let d = (x / length - c * v).powi(2)
                + (y / length - c * u).powi(2)
                + (z / length - s).powi(2);
            if d < limit || (d == limit && best.is_none_or(|(old, _, _)| id < old)) {
                limit = d;
                best = Some((
                    id,
                    z.atan2(x.hypot(y)).to_degrees(),
                    wrap(y.atan2(x).to_degrees()),
                ));
            }
        }
    }
    best.context("point outside native ICON grid")
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiny_http::{Header, Response, Server};

    fn words(values: &[u32]) -> Vec<u8> {
        values.iter().flat_map(|n| n.to_le_bytes()).collect()
    }

    fn equator() -> (Mesh, Vec<u8>) {
        let mesh = Mesh {
            domain: "test",
            points: 3,
            number: 7,
            uuid: 33,
        };
        let mut bytes = b"LATBAND1".to_vec();
        bytes.extend(words(&[1, 3, 18, 9, 1, 4, 7, 0]));
        bytes.extend(mesh.uuid.to_be_bytes());
        bytes.resize(64, 0);
        bytes.extend(words(&[4, 0, 4, 0]));
        bytes.extend(words(&[0, 0, 1, 3, 3]));
        bytes.resize(112, 0);
        for (id, lon) in [(2, -4_f32), (1, 0.), (0, 6.)] {
            let (s, c) = lon.to_radians().sin_cos();
            bytes.extend(words(&[c.to_bits(), s.to_bits(), 0, id]));
        }
        bytes.resize(172, 0);
        (mesh, bytes)
    }

    #[test]
    fn requires_correct_mesh_and_consistent_bands() {
        let (mesh, mut b) = equator();
        let layout = Layout::parse(&b[..64], mesh, 172).unwrap();
        assert_eq!(layout.band_span(0., 10.).unwrap(), 64..80);
        assert!(layout.band_span(-40., 10.).is_err());
        assert!(Layout::parse(&b[..64], mesh, 171).is_err());
        assert!(Layout::parse(&b[..63], mesh, 172).is_err());
        b[40] ^= 1;
        assert!(Layout::parse(&b[..64], mesh, 172).is_err());
        b[40] ^= 1;
        b[24] = 10;
        assert!(Layout::parse(&b[..64], mesh, 172).is_err());
        assert!(Mesh::known(3).is_err());
    }

    #[test]
    fn includes_both_sides_of_dateline_and_polar_rows() {
        let (mesh, b) = equator();
        let layout = Layout::parse(&b[..64], mesh, 172).unwrap();
        let row = &b[64..80];
        assert_eq!(
            layout.buckets(row, 0., 179.99, 1.).unwrap(),
            vec![80..88, 92..100]
        );
        let polar = layout.buckets(row, -89.9, 8., 1.).unwrap();
        assert_eq!(polar.len(), 1);
        assert_eq!(polar[0], 80..100);
        assert!(layout.buckets(&words(&[4, 0, 4, 1]), 0., 0., 1.).is_err());
        assert!(layout.buckets(&row[..15], 0., 0., 1.).is_err());
    }

    #[test]
    fn respects_coverage_and_breaks_ties_by_original_column() {
        let mut points = words(&[1_f32.to_bits(), 0, 0, 2, 1_f32.to_bits(), 0, 0, 0]);
        let query = |bytes: &[u8], lon| nearest(&[bytes.to_vec()], 0., lon, 1., 3);
        assert_eq!(query(&points, 0.).unwrap().0, 0);
        assert!(query(&points, 5.).is_err());
        assert!(query(&points[..31], 0.).is_err());
        points[12] = 3;
        assert!(query(&points, 0.).is_err());
        assert!(query(&[0; 16], 0.).is_err());
    }

    #[tokio::test]
    async fn sparse_reads_obey_budget_and_pin_object() {
        let client = Client::new(2).unwrap().retries(0);
        for (budget, changed, count) in [(140, false, 4), (139, false, 3), (140, true, 2)] {
            let (mesh, data) = equator();
            let server = Server::http("127.0.0.1:0").unwrap();
            let url = format!("http://{}/grid.bin", server.server_addr());
            let handle = std::thread::spawn(move || {
                for (start, end) in [(0, 63), (64, 79), (84, 95), (112, 159)]
                    .into_iter()
                    .take(count)
                {
                    let r = server
                        .recv_timeout(std::time::Duration::from_secs(4))
                        .unwrap()
                        .unwrap();
                    let h = r.headers().iter().find(|h| h.field.equiv("Range")).unwrap();
                    assert_eq!(h.value.as_str(), format!("bytes={start}-{end}"));
                    let resp = Response::from_data(data[start..=end].to_vec())
                        .with_status_code(206)
                        .with_header(
                            Header::from_bytes("Content-Range", format!("bytes {start}-{end}/172"))
                                .unwrap(),
                        )
                        .with_header(
                            Header::from_bytes(
                                "ETag",
                                if changed && start != 0 {
                                    "second"
                                } else {
                                    "first"
                                },
                            )
                            .unwrap(),
                        );
                    r.respond(resp).unwrap();
                }
            });
            let result = lookup(&client, &url, mesh, 0., 0., budget).await;
            handle.join().unwrap();
            if changed || budget < 140 {
                assert!(result.unwrap_err().to_string().contains(if changed {
                    "changed"
                } else {
                    "limit"
                }));
            } else {
                let hit = result.unwrap();
                assert_eq!(
                    (hit.column, hit.transfer.requests, hit.transfer.bytes),
                    (1, 4, 140)
                );
            }
        }
    }
}
