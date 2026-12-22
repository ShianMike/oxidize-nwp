use super::{
    FIXED, Grid, HEADER, Header, Index, LABEL, Variable, ascii, integer, number,
    projection::Projection, stamp,
};
use crate::{Client, Format, Location, Source, validate_locations};
use anyhow::{Context, Result, bail, ensure};
use chrono::{DateTime, Timelike, Utc};
use serde::Serialize;
use std::{collections::HashSet, path::Path};
use tokio::io::{AsyncReadExt, AsyncSeekExt};

#[derive(Debug, Default, Clone)]
pub struct Selection {
    /// Zero-based time record. Omit for the first time or use valid_time.
    pub slot: Option<u64>,
    pub valid_time: Option<DateTime<Utc>>,
    /// Pairs of native variable code and zero-based vertical index.
    pub fields: Vec<(String, usize)>,
    pub locations: Vec<Location>,
    /// Native zero-based column, row. Can be used without a known projection.
    pub cells: Vec<(usize, usize)>,
    /// Require a stored checksum and read each selected field completely.
    pub verify: bool,
}

/// Pair each requested field with each level, defaulting to the surface.
pub fn fields(codes: &[String], levels: &[usize]) -> Result<Vec<(String, usize)>> {
    ensure!(
        levels.is_empty() || !codes.is_empty(),
        "ARL levels require fields"
    );
    let levels = if levels.is_empty() { &[0][..] } else { levels };
    ensure!(
        codes.len().saturating_mul(levels.len()) <= 256,
        "too many ARL field and level combinations"
    );
    Ok(codes
        .iter()
        .flat_map(|name| levels.iter().map(move |z| (name.clone(), *z)))
        .collect())
}

impl Selection {
    /// A READY forecast uses the requested lead to select both the
    /// file segment and its exact valid time, even when the segment overlaps.
    pub fn select_forecast(&mut self, q: &crate::Query) -> Result<()> {
        if crate::model(&q.model)?.id.ends_with("-ready") {
            ensure!(
                self.slot.is_none() && self.valid_time.is_none(),
                "use the forecast lead for a READY forecast"
            );
            self.valid_time = Some(q.valid_time()?);
        }
        Ok(())
    }

    fn check(&self) -> Result<()> {
        ensure!(
            self.slot.is_none() || self.valid_time.is_none(),
            "choose either slot or exact time"
        );
        ensure!(
            self.locations.is_empty() || self.cells.is_empty(),
            "choose geographic sites or native grid cells"
        );
        let n = self.cells.len() + self.locations.len();
        ensure!(
            (n == 0) == self.fields.is_empty(),
            "supply fields together with locations or cells"
        );
        ensure!(
            !self.verify || n > 0,
            "select fields to check their checksums"
        );
        ensure!(
            n <= 4096 && self.fields.len() <= 256 && n * self.fields.len() <= 65536,
            "too many ARL sites or fields"
        );
        if !self.locations.is_empty() {
            validate_locations(&self.locations)?;
        }
        let mut seen = HashSet::new();
        for (code, z) in &self.fields {
            ensure!(
                (1..=4).contains(&code.len())
                    && code.bytes().all(|b| b.is_ascii_graphic())
                    && *z <= 99,
                "invalid ARL variable or level index"
            );
            ensure!(
                seen.insert((code.to_ascii_uppercase(), *z)),
                "duplicate ARL variable and level index"
            );
        }
        Ok(())
    }
}

#[derive(Debug, Serialize)]
pub struct Transfer {
    pub source: String,
    pub url: Option<String>,
    pub object_bytes: u64,
    pub bytes: u64,
    pub requests: u64,
    pub validator: Option<String>,
}
#[derive(Debug, Serialize)]
pub struct Point {
    pub id: String,
    pub column: usize,
    pub row: usize,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub value: f32,
}
#[derive(Debug, Serialize)]
pub struct Field {
    pub name: String,
    pub level_index: usize,
    pub coordinate: f64,
    /// The field label saturates at 99. Use the index for extended leads.
    pub label_hour: u16,
    pub precision: f64,
    pub checksum_verified: bool,
    pub points: Vec<Point>,
}
#[derive(Debug, Serialize)]
pub struct Report {
    pub index: Index,
    pub slot: u64,
    pub slots: u64,
    pub fields: Vec<Field>,
    pub transfer: Transfer,
}

enum Input<'a> {
    Remote(&'a Client, &'a Source),
    Local(tokio::fs::File),
}
struct Reader<'a> {
    input: Input<'a>,
    limit: u64,
    transfer: Transfer,
}
impl Reader<'_> {
    async fn span(&mut self, offset: u64, len: usize) -> Result<Vec<u8>> {
        let n = u64::try_from(len)?;
        let end = offset.checked_add(n).context("ARL offset overflow")?;
        let t = &mut self.transfer;
        ensure!(
            n > 0 && n <= self.limit - t.bytes,
            "ARL selection exceeds {} byte limit",
            self.limit
        );
        ensure!(
            t.object_bytes == 0 || end <= t.object_bytes,
            "ARL read outside file"
        );
        let data = match &mut self.input {
            Input::Local(file) => {
                let mut data = vec![0; len];
                file.seek(std::io::SeekFrom::Start(offset)).await?;
                file.read_exact(&mut data).await?;
                data
            }
            Input::Remote(client, src) => {
                let (data, total, tag) =
                    client.read_window(&src.url, offset, end - 1, false).await?;
                if t.requests == 0 {
                    ensure!(tag.is_some(), "missing validator for ARL range reads");
                    t.object_bytes = total;
                    t.validator = tag;
                } else {
                    ensure!(
                        t.object_bytes == total && t.validator == tag,
                        "ARL file changed between requests"
                    );
                }
                data
            }
        };
        ensure!(data.len() == len, "incomplete ARL range");
        t.bytes += n;
        t.requests += 1;
        Ok(data)
    }

    async fn header(&mut self, start: u64) -> Result<Header> {
        Header::parse(&self.span(start, HEADER).await?)
    }
    async fn directory(&mut self, start: u64, h: Header) -> Result<Index> {
        let data = self.span(start + HEADER as u64, h.length - FIXED).await?;
        h.index(&data)
    }

    // Interpolate the first estimate from actual timestamps. Missing slots,
    // changing forecast cadence and leap days require an exact label match.
    async fn locate(
        &mut self,
        first: &Index,
        slots: u64,
        at: DateTime<Utc>,
    ) -> Result<(u64, Header)> {
        let stride = first.slot_bytes;
        ensure!(
            slots > 1 && at > first.valid_time,
            "requested time outside ARL file"
        );
        let (mut lo, mut hi) = (0, slots - 1);
        let last = self.header(hi * stride).await?;
        if last.time == at {
            return Ok((hi, last));
        }
        ensure!(at < last.time, "requested time outside ARL file");
        let fraction = (at - first.valid_time).num_seconds() as f64
            / (last.time - first.valid_time).num_seconds() as f64;
        let mut guess = Some((fraction * hi as f64).round() as u64);
        while hi - lo > 1 {
            let mid = guess
                .take()
                .unwrap_or(lo + (hi - lo) / 2)
                .clamp(lo + 1, hi - 1);
            let header = self.header(mid * stride).await?;
            if header.time == at {
                return Ok((mid, header));
            }
            if header.time < at { lo = mid } else { hi = mid }
        }
        bail!("no ARL record at {at}")
    }

    async fn read(mut self, q: &Selection, header: Header) -> Result<Report> {
        let first = self.directory(0, header).await?;
        let total = self.transfer.object_bytes;
        ensure!(
            total >= first.slot_bytes && total.is_multiple_of(first.slot_bytes),
            "incomplete or variable-size ARL time slots"
        );
        let slots = total / first.slot_bytes;
        let chosen = if let Some(at) = q.valid_time.filter(|t| *t != first.valid_time) {
            Some(self.locate(&first, slots, at).await?)
        } else if let Some(n) = q.slot.filter(|n| *n != 0) {
            ensure!(n < slots, "ARL slot must be less than {slots}");
            Some((n, self.header(n * first.slot_bytes).await?))
        } else {
            None
        };
        let (slot, index) = if let Some((n, header)) = chosen {
            let idx = self.directory(n * first.slot_bytes, header).await?;
            ensure!(
                idx.slot_bytes == first.slot_bytes
                    && idx.model == first.model
                    && idx.grid.width == first.grid.width
                    && idx.grid.height == first.grid.height,
                "inconsistent ARL time slot layout"
            );
            (n, idx)
        } else {
            (0, first)
        };
        let sites = sites(q, &index.grid)?;
        let mut fields = Vec::new();
        if !sites.is_empty() {
            let cells = index.grid.width * index.grid.height;
            let length = if q.verify {
                cells
            } else {
                sites.last().unwrap().offset + 1
            };
            let bytes = LABEL + length;
            ensure!(
                bytes as u64 * q.fields.len() as u64 <= self.limit - self.transfer.bytes,
                "ARL fields require {} bytes plus {} metadata bytes under {} byte limit",
                bytes as u64 * q.fields.len() as u64,
                self.transfer.bytes,
                self.limit
            );
            let mut plan = Vec::new();
            for (name, z) in &q.fields {
                let level = index
                    .levels
                    .get(*z)
                    .context("ARL level index out of range")?;
                let field = level
                    .fields
                    .iter()
                    .find(|v| name.eq_ignore_ascii_case(&v.name))
                    .with_context(|| format!("no ARL variable {name} on level index {z}"))?;
                ensure!(
                    !q.verify || field.checksum != 0,
                    "no stored ARL checksum for {name} on level {z}"
                );
                plan.push((field, *z));
            }
            let start = |field: &Variable| {
                slot * index.slot_bytes + field.record as u64 * index.record_bytes
            };
            match &self.input {
                Input::Remote(client, src) if plan.len() > 1 => {
                    use futures_util::{StreamExt, TryStreamExt, stream};
                    // The aggregate cost was checked before launching any
                    // field request. Bound both buffered payloads and sockets.
                    let parallel = (8 * 1024 * 1024 / bytes).clamp(1, 8);
                    let source = &src.url;
                    let mut pending = stream::iter(plan)
                        .map(|(field, z)| {
                            let offset = start(field);
                            async move {
                                let body = client
                                    .read_window(source, offset, offset + bytes as u64 - 1, false)
                                    .await?;
                                Ok::<_, anyhow::Error>((field, z, body))
                            }
                        })
                        .buffered(parallel);
                    while let Some((field, z, (data, total, tag))) = pending.try_next().await? {
                        ensure!(
                            total == self.transfer.object_bytes && tag == self.transfer.validator,
                            "ARL file changed between requests"
                        );
                        ensure!(data.len() == bytes, "incomplete ARL field");
                        self.transfer.bytes += bytes as u64;
                        self.transfer.requests += 1;
                        fields.push(decode(&data, &index, field, z, &sites)?);
                    }
                }
                _ => {
                    for (field, z) in plan {
                        let data = self.span(start(field), bytes).await?;
                        fields.push(decode(&data, &index, field, z, &sites)?);
                    }
                }
            }
        }
        Ok(Report {
            index,
            slot,
            slots,
            fields,
            transfer: self.transfer,
        })
    }
}

struct Site {
    id: String,
    offset: usize,
    order: usize,
    xy: Option<(f64, f64)>,
}
fn sites(q: &Selection, grid: &Grid) -> Result<Vec<Site>> {
    if q.fields.is_empty() {
        return Ok(vec![]);
    }
    let projection = Projection::new(grid);
    let mut sites = Vec::new();
    if !q.locations.is_empty() {
        let map = projection?;
        for p in &q.locations {
            let (col, row) = map
                .nearest(p.latitude, p.longitude)
                .with_context(|| format!("location {:?}", p.id))?;
            sites.push(Site {
                id: p.id.clone(),
                offset: row * grid.width + col,
                order: sites.len(),
                xy: Some(map.coordinates(col, row)),
            });
        }
    } else {
        for &(col, row) in &q.cells {
            ensure!(
                col < grid.width && row < grid.height,
                "ARL cell outside grid"
            );
            sites.push(Site {
                id: format!("{col},{row}"),
                offset: row * grid.width + col,
                order: sites.len(),
                xy: projection.as_ref().ok().map(|p| p.coordinates(col, row)),
            });
        }
    }
    sites.sort_unstable_by_key(|s| s.offset);
    Ok(sites)
}

fn decode(bytes: &[u8], idx: &Index, field: &Variable, z: usize, sites: &[Site]) -> Result<Field> {
    let label = ascii(&bytes[..LABEL])?;
    ensure!(
        stamp(label, idx.valid_time.minute())? == idx.valid_time
            && usize::from(integer(&label[10..12])?) == z
            && label[12..14] == idx.grid_code
            && label[14..18].trim() == field.name,
        "ARL time, grid, variable or level differs from directory"
    );
    let label_hour = integer(&label[8..10])?;
    let exponent = label[18..22].trim().parse::<i32>()?;
    let precision = number(&label[22..36])?;
    let mut first = number(&label[36..50])? as f32;
    ensure!(
        (-119..=127).contains(&exponent) && first.is_finite() && precision >= 0.,
        "invalid ARL packing"
    );
    let scale = 2f32.powi(exponent - 7);
    let data = &bytes[LABEL..];
    let verified = bytes.len() as u64 == idx.record_bytes && field.checksum != 0;
    if verified {
        let sum = data.iter().map(|&b| u64::from(b)).sum::<u64>();
        let checksum = if sum == 0 { 0 } else { (sum - 1) % 255 + 1 };
        ensure!(
            checksum == u64::from(field.checksum),
            "ARL field checksum mismatch"
        );
    }
    // Each row starts from the first cell of the preceding row. Walk
    // those cells once, advancing across only the rows with requested sites.
    let width = idx.grid.width;
    let mut points = Vec::with_capacity(sites.len());
    let mut next_row = 0;
    let mut next_column = 0;
    let mut value = first;
    for site in sites {
        let row = site.offset / width;
        let column = site.offset % width;
        while next_row <= row {
            first += (f32::from(data[next_row * width]) - 127.) * scale;
            next_row += 1;
            value = first;
            next_column = 1;
        }
        while next_column <= column {
            value += (f32::from(data[row * width + next_column]) - 127.) * scale;
            next_column += 1;
        }
        ensure!(value.is_finite(), "nonfinite ARL result");
        let (latitude, longitude) = site.xy.unzip();
        let point = Point {
            id: site.id.clone(),
            row,
            column,
            latitude,
            longitude,
            value,
        };
        points.push((site.order, point));
    }
    points.sort_unstable_by_key(|p| p.0);
    Ok(Field {
        name: field.name.clone(),
        level_index: z,
        coordinate: idx.levels[z].coordinate,
        label_hour,
        precision,
        checksum_verified: verified,
        points: points.into_iter().map(|(_, p)| p).collect(),
    })
}

fn check(q: &Selection, max_bytes: u64) -> Result<()> {
    ensure!(
        (HEADER as u64..=134_217_728).contains(&max_bytes),
        "ARL byte limit must be 158 to 134217728"
    );
    q.check()
}

/// Read the directory or selected cells of a local ARL meteorological file.
pub async fn read(path: impl AsRef<Path>, q: &Selection, max_bytes: u64) -> Result<Report> {
    check(q, max_bytes)?;
    let f = tokio::fs::File::open(path).await?;
    let object_bytes = f.metadata().await?.len();
    let mut reader = Reader {
        input: Input::Local(f),
        limit: max_bytes,
        transfer: Transfer {
            source: "local".into(),
            url: None,
            object_bytes,
            bytes: 0,
            requests: 0,
            validator: None,
        },
    };
    let header = reader.header(0).await?;
    reader.read(q, header).await
}

impl Client {
    /// Read one ARL time slot. Alternate mirrors are considered only before
    /// a file header has been read. All subsequent reads share one validator.
    pub async fn arl(&self, sources: &[Source], q: &Selection, max_bytes: u64) -> Result<Report> {
        check(q, max_bytes)?;
        ensure!(
            !sources.is_empty() && sources.iter().all(|s| s.format == Format::Arl),
            "expected ARL sources"
        );
        let mut errors = Vec::new();
        for src in sources {
            let mut r = Reader {
                input: Input::Remote(self, src),
                limit: max_bytes,
                transfer: Transfer {
                    source: src.name.clone(),
                    url: Some(crate::client::redact(&src.url)?),
                    object_bytes: 0,
                    bytes: 0,
                    requests: 0,
                    validator: None,
                },
            };
            match r.header(0).await {
                Ok(header) => return r.read(q, header).await,
                Err(e) if r.transfer.requests == 0 => errors.push(format!("{} - {e:#}", src.name)),
                Err(e) => return Err(e),
            }
        }
        bail!("no available ARL mirror\n{}", errors.join("\n"))
    }
}
