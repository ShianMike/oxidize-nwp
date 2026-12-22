use anyhow::Result;
use chrono::{DateTime, NaiveDateTime, Utc};
use oxidize_nwp::{Download, Query, Source, geosphere, grid, model, netcdf, om, zarr};
use pyo3::types::{PyBool, PyBytes};
use pyo3::{exceptions::PyValueError, prelude::*};
use serde::Serialize;
use serde_json::json;
use std::path::PathBuf;

fn error(e: anyhow::Error) -> PyErr {
    PyValueError::new_err(format!("{e:#}"))
}
fn convert<T: Serialize>(py: Python<'_>, value: T) -> PyResult<Py<PyAny>> {
    let text = serde_json::to_string(&value).map_err(|e| PyValueError::new_err(e.to_string()))?;
    Ok(py.import("json")?.call_method1("loads", (text,))?.unbind())
}
fn timestamp(run: &str) -> Result<DateTime<Utc>> {
    Ok(
        if run.len() == 12 && run.bytes().all(|c| c.is_ascii_digit()) {
            NaiveDateTime::parse_from_str(run, "%Y%m%d%H%M")?.and_utc()
        } else if run.len() == 10 && run.bytes().all(|c| c.is_ascii_digit()) {
            NaiveDateTime::parse_from_str(&format!("{run}00"), "%Y%m%d%H%M")?.and_utc()
        } else {
            DateTime::parse_from_rfc3339(run)?.to_utc()
        },
    )
}
fn target(
    id: &str,
    run: &str,
    hour: Option<u16>,
    product: &str,
    variable: &str,
    level: &str,
) -> Result<Query> {
    let m = model(id)?;
    // Resolve defaults only after attaching the member and locations.
    // Both can choose a different product when the caller omitted it.
    Ok(Query::new(
        m.id,
        timestamp(run)?,
        hour.unwrap_or_else(|| m.first_lead(product)),
    )
    .product(product)
    .variable(variable)
    .level(level))
}

enum Pattern {
    Regex(String),
    Message(usize),
}
impl Pattern {
    fn parse(value: &Bound<'_, PyAny>) -> PyResult<Self> {
        if let Ok(regex) = value.extract::<String>() {
            return Ok(Self::Regex(regex));
        }
        if value.is_instance_of::<PyBool>() {
            return Err(PyValueError::new_err(
                "expected a pattern or message number",
            ));
        }
        Ok(Self::Message(value.extract()?))
    }
    fn selection(&self) -> grid::Selection<'_> {
        match self {
            Self::Regex(s) => grid::Selection::Fields(s),
            Self::Message(i) => grid::Selection::Message(*i),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn grib_sources(
    model: &str,
    run: &str,
    hour: Option<u16>,
    product: &str,
    variable: &str,
    level: &str,
    member: &str,
    region: &str,
    index: Option<&str>,
    sites: Option<&[grid::Location]>,
) -> PyResult<Vec<Source>> {
    let sources = if model.starts_with("https://") || model.starts_with("http://") {
        if [product, variable, level, member, region]
            .iter()
            .any(|s| !s.is_empty())
        {
            return Err(PyValueError::new_err(
                "a direct template accepts only run, hour and index",
            ));
        }
        let mut s = Source::new("direct", model);
        if let Some(url) = index {
            s = s.index(url);
        }
        vec![
            s.at(timestamp(run).map_err(error)?, hour.unwrap_or(0))
                .map_err(error)?,
        ]
    } else {
        if index.is_some() {
            return Err(PyValueError::new_err("index is only for direct URLs"));
        }
        target(model, run, hour, product, variable, level)
            .and_then(|q| {
                let q = q.member(member).region(region);
                match sites {
                    Some(points) => q.for_locations(points)?.resolve(),
                    None => q.resolve(),
                }
            })
            .map_err(error)?
    };

    Ok(sources)
}

/// Infer an exact initialization including collection-specific time offsets.
#[pyfunction(signature=(model,valid,hour=None,product="",*,level=""))]
pub fn run_for(
    model: &str,
    valid: &str,
    hour: Option<u16>,
    product: &str,
    level: &str,
) -> PyResult<String> {
    let m = oxidize_nwp::model(model).map_err(error)?;
    let valid = timestamp(valid).map_err(error)?;
    let q = Query::new(m.id, valid, hour.unwrap_or_else(|| m.first_lead(product)))
        .product(product)
        .level(level)
        .at_valid(valid)
        .map_err(error)?;
    Ok(q.run_id())
}

/// Register one trusted local JSON catalog for this Python process.
#[pyfunction]
pub fn load_catalog(py: Python<'_>, path: PathBuf) -> PyResult<usize> {
    py.detach(|| oxidize_nwp::catalog::load_catalog(path))
        .map_err(error)
}

/// List the catalog, or candidate products for a coordinate pair.
#[pyfunction(signature=(lat=None,lon=None))]
pub fn models(py: Python<'_>, lat: Option<f64>, lon: Option<f64>) -> PyResult<Py<PyAny>> {
    match (lat, lon) {
        (Some(y), Some(x)) => convert(py, om::coverage(y, x).map_err(error)?),
        (None, None) => convert(py, oxidize_nwp::models()),
        _ => Err(PyValueError::new_err("supply lat and lon together")),
    }
}

#[allow(clippy::too_many_arguments)]
#[pyfunction(signature=(model,run,hour=None,product="",*,variable="",level="",member="",region=""))]
pub fn urls(
    py: Python<'_>,
    model: &str,
    run: &str,
    hour: Option<u16>,
    product: &str,
    variable: &str,
    level: &str,
    member: &str,
    region: &str,
) -> PyResult<Py<PyAny>> {
    convert(
        py,
        target(model, run, hour, product, variable, level)
            .and_then(|q| q.member(member).region(region).resolve())
            .map_err(error)?,
    )
}

// Keep one raw f32 buffer per field. Avoid creating a Python object or a JSON
// token per cell. numpy.frombuffer borrows these immutable native-endian bytes.
type Buffers = (Py<PyAny>, Vec<Py<PyBytes>>);
fn buffers(py: Python<'_>, data: grid::Dataset) -> PyResult<Buffers> {
    let meta = convert(py, &data)?;
    let mut arrays = Vec::with_capacity(data.fields.len());
    for f in data.fields {
        arrays.push(
            PyBytes::new_with(py, f.values.len() * 4, |b| {
                for (v, dst) in f.values.iter().zip(b.as_chunks_mut::<4>().0) {
                    *dst = v.to_ne_bytes();
                }
                Ok(())
            })?
            .unbind(),
        );
    }
    Ok((meta, arrays))
}

#[pyfunction(signature=(path,*,fields=None,max_cells=16_777_216))]
pub fn local_arrays(
    py: Python<'_>,
    path: PathBuf,
    fields: Option<Vec<usize>>,
    max_cells: usize,
) -> PyResult<Buffers> {
    let data = py
        .detach(|| grid::arrays(path, fields.as_deref().unwrap_or_default(), max_cells))
        .map_err(error)?;
    buffers(py, data)
}

#[pyfunction]
pub fn local_inventory(py: Python<'_>, path: PathBuf) -> PyResult<Py<PyAny>> {
    convert(
        py,
        py.detach(|| grid::local_inventory(path))
            .map_err(error)?
            .fields,
    )
}

/// Write selected grid cells from a local file to a new GRIB2 file.
#[pyfunction(signature=(path,bounds,output,*,fields=None,max_bytes=100_000_000))]
pub fn crop(
    py: Python<'_>,
    path: PathBuf,
    bounds: (f64, f64, f64, f64),
    output: PathBuf,
    fields: Option<Vec<usize>>,
    max_bytes: u64,
) -> PyResult<Py<PyAny>> {
    let (w, s, e, n) = bounds;
    let b = grid::Bounds::new(w, s, e, n).map_err(error)?;
    convert(
        py,
        py.detach(move || {
            grid::crop(
                path,
                b,
                fields.as_deref().unwrap_or_default(),
                output,
                max_bytes,
            )
        })
        .map_err(error)?,
    )
}

#[pyfunction(signature=(path,pattern,output,*,max_bytes=100_000_000))]
pub fn subset(
    py: Python<'_>,
    path: PathBuf,
    pattern: &str,
    output: PathBuf,
    max_bytes: u64,
) -> PyResult<Py<PyAny>> {
    convert(
        py,
        py.detach(|| grid::subset_local(path, pattern, output, max_bytes))
            .map_err(error)?,
    )
}

#[pyfunction]
pub fn sample(py: Python<'_>, path: PathBuf, lat: f64, lon: f64) -> PyResult<Py<PyAny>> {
    convert(
        py,
        py.detach(move || grid::sample(path, lat, lon))
            .map_err(error)?,
    )
}

#[pyfunction]
pub fn profile(py: Python<'_>, path: PathBuf, lat: f64, lon: f64) -> PyResult<Py<PyAny>> {
    convert(
        py,
        py.detach(move || grid::profile(path, lat, lon))
            .map_err(error)?,
    )
}

/// Analyze a list of pressure-level dictionaries in descending pressure order.
#[pyfunction(signature=(levels,*,pressures=None,heights=None,shear=None))]
pub fn analyze(
    py: Python<'_>,
    levels: &Bound<'_, PyAny>,
    pressures: Option<Vec<f64>>,
    heights: Option<Vec<f64>>,
    shear: Option<(f64, f64)>,
) -> PyResult<Py<PyAny>> {
    let text: String = py
        .import("json")?
        .call_method1("dumps", (levels,))?
        .extract()?;
    let result = py
        .detach(move || -> Result<_> {
            let input: Vec<grid::PressureLevel> = serde_json::from_str(&text)?;
            let column = grid::Column::new(&input)?;
            let k = column.k_index_c();
            let shear = shear.map(|(a, b)| column.shear(a, b)).transpose()?;
            let selected = match (pressures, heights) {
                (None, None) => input,
                (Some(p), None) => p
                    .into_iter()
                    .map(|x| column.pressure(x))
                    .collect::<Result<Vec<_>>>()?,
                (None, Some(h)) => h
                    .into_iter()
                    .map(|x| column.height(x))
                    .collect::<Result<Vec<_>>>()?,
                _ => anyhow::bail!("choose pressure or height coordinates"),
            };
            let levels: Vec<_> = selected
                .iter()
                .map(|r| {
                    let mut row = json!(r);
                    row["diagnostics"] = json!(r.diagnostics());
                    row
                })
                .collect();
            Ok(json!({"levels":levels,"bulk_shear":shear,"k_index_c":k}))
        })
        .map_err(error)?;
    convert(py, result)
}

/// Reuse an HTTP pool and a single background runtime between requests.
#[pyclass(subclass)]
pub struct Client {
    runtime: tokio::runtime::Runtime,
    client: oxidize_nwp::Client,
}

#[pymethods]
impl Client {
    #[new]
    #[pyo3(signature=(jobs=4))]
    fn new(jobs: usize) -> PyResult<Self> {
        let client = oxidize_nwp::Client::new(jobs).map_err(error)?;
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()?;
        Ok(Self { client, runtime })
    }

    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature=(id,hour=None,product="",indexed=false,*,variable="",level="",member="",region="",attempts=8))]
    fn latest(
        &self,
        py: Python<'_>,
        id: &str,
        hour: Option<u16>,
        product: &str,
        indexed: bool,
        variable: &str,
        level: &str,
        member: &str,
        region: &str,
        attempts: usize,
    ) -> PyResult<Py<PyAny>> {
        let m = model(id).map_err(error)?;
        let q = Query::new(
            id,
            Utc::now(),
            hour.unwrap_or_else(|| m.first_lead(product)),
        )
        .product(product)
        .variable(variable)
        .level(level)
        .member(member)
        .region(region);
        let (query, availability) = py
            .detach(|| {
                self.runtime
                    .block_on(self.client.latest(&q, q.run, attempts, None, indexed))
            })
            .map_err(error)?;
        convert(py, json!({"query":query,"availability":availability}))
    }

    /// Check a specific cycle without saving the forecast file.
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature=(model,run,*,hour=None,product="",variable="",level="",member="",region="",indexed=false))]
    fn probe(
        &self,
        py: Python<'_>,
        model: &str,
        run: &str,
        hour: Option<u16>,
        product: &str,
        variable: &str,
        level: &str,
        member: &str,
        region: &str,
        indexed: bool,
    ) -> PyResult<Py<PyAny>> {
        let sources = target(model, run, hour, product, variable, level)
            .and_then(|q| q.member(member).region(region).resolve())
            .map_err(error)?;
        let a = py
            .detach(|| {
                self.runtime
                    .block_on(self.client.probe_mirrors(&sources, indexed))
            })
            .map_err(|e| pyo3::exceptions::PyOSError::new_err(format!("{e:#}")))?;
        convert(py, a)
    }

    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature=(model,run,*,hour=None,product="",variable="",level="",member="",region="",pattern=None))]
    fn inventory(
        &self,
        py: Python<'_>,
        model: &str,
        run: &str,
        hour: Option<u16>,
        product: &str,
        variable: &str,
        level: &str,
        member: &str,
        region: &str,
        pattern: Option<&str>,
    ) -> PyResult<Py<PyAny>> {
        let sources = target(model, run, hour, product, variable, level)
            .and_then(|q| q.member(member).region(region).resolve())
            .map_err(error)?;
        let (_, idx) = py
            .detach(|| self.runtime.block_on(self.client.inventory(&sources)))
            .map_err(error)?;
        match pattern {
            None => convert(py, &idx.fields),
            Some(regex) => convert(py, idx.select(regex).map_err(error)?),
        }
    }

    /// Fetch a bounded GRIB selection, then write a regional GRIB2 file.
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature=(model,run,pattern,bounds,output,*,hour=None,product="",variable="",level="",member="",region="",fields=None,max_bytes=67_108_864,max_output_bytes=100_000_000,index=None))]
    fn crop(
        &self,
        py: Python<'_>,
        model: &str,
        run: &str,
        pattern: &Bound<'_, PyAny>,
        bounds: (f64, f64, f64, f64),
        output: PathBuf,
        hour: Option<u16>,
        product: &str,
        variable: &str,
        level: &str,
        member: &str,
        region: &str,
        fields: Option<Vec<usize>>,
        max_bytes: u64,
        max_output_bytes: u64,
        index: Option<&str>,
    ) -> PyResult<Py<PyAny>> {
        let (w, s, e, n) = bounds;
        let bounds = grid::Bounds::new(w, s, e, n).map_err(error)?;
        let sources = grib_sources(
            model,
            run,
            hour,
            product,
            variable,
            level,
            member,
            region,
            index,
            Some(&bounds.sites()),
        )?;
        let pattern = Pattern::parse(pattern)?;
        let selection = pattern.selection();

        let result = py
            .detach(|| -> Result<_> {
                anyhow::ensure!(
                    !output.try_exists()? && !oxidize_nwp::receipt_path(&output).try_exists()?,
                    "output or receipt already exists"
                );
                let remote = self
                    .runtime
                    .block_on(self.client.grib(&sources, selection, max_bytes))?;
                let report = remote.crop(
                    bounds,
                    fields.as_deref().unwrap_or_default(),
                    output,
                    max_output_bytes,
                )?;
                Ok(json!({"crop":report,"transfer":remote.transfer}))
            })
            .map_err(error)?;
        convert(py, result)
    }

    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature=(model,run,pattern,*,hour=None,product="",variable="",level="",member="",region="",fields=None,max_bytes=16_777_216,max_cells=16_777_216,index=None))]
    fn _arrays(
        &self,
        py: Python<'_>,
        model: &str,
        run: &str,
        pattern: &Bound<'_, PyAny>,
        hour: Option<u16>,
        product: &str,
        variable: &str,
        level: &str,
        member: &str,
        region: &str,
        fields: Option<Vec<usize>>,
        max_bytes: u64,
        max_cells: usize,
        index: Option<&str>,
    ) -> PyResult<(Buffers, Py<PyAny>)> {
        let sources = grib_sources(
            model, run, hour, product, variable, level, member, region, index, None,
        )?;
        let pattern = Pattern::parse(pattern)?;
        let selection = pattern.selection();
        let (data, transfer) = py
            .detach(|| -> Result<_> {
                let remote = self
                    .runtime
                    .block_on(self.client.grib(&sources, selection, max_bytes))?;
                let data = remote.arrays(fields.as_deref().unwrap_or_default(), max_cells)?;
                Ok((data, remote.transfer))
            })
            .map_err(error)?;
        Ok((buffers(py, data)?, convert(py, transfer)?))
    }

    /// List seasonal initialization times, quality flags and valid selectors.
    #[pyo3(signature=(store,field,*,max_bytes=8_388_608))]
    fn seasonal_runs(
        &self,
        py: Python<'_>,
        store: &str,
        field: &str,
        max_bytes: u64,
    ) -> PyResult<Py<PyAny>> {
        let report = py
            .detach(|| {
                self.runtime
                    .block_on(self.client.seasonal_runs(store, field, max_bytes))
            })
            .map_err(error)?;
        convert(py, report)
    }

    /// Inspect the consolidated metadata of a public Zarr store without reading field chunks.
    #[pyo3(signature=(store,*,max_bytes=8_388_608))]
    fn zarr_metadata(&self, py: Python<'_>, store: &str, max_bytes: u64) -> PyResult<Py<PyAny>> {
        let report = py
            .detach(|| {
                self.runtime
                    .block_on(self.client.zarr(store, None, max_bytes))
            })
            .map_err(error)?;
        convert(py, report)
    }

    /// Read multiple (id, latitude, longitude) sites with shared chunks and one budget.
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature=(store,field,locations,*,run=None,hour=None,level=None,member=None,select=None,max_bytes=8_388_608))]
    fn zarr_points(
        &self,
        py: Python<'_>,
        store: &str,
        field: &str,
        locations: Vec<(String, f64, f64)>,
        run: Option<&str>,
        hour: Option<u32>,
        level: Option<f64>,
        member: Option<i32>,
        select: Option<std::collections::BTreeMap<String, (usize, usize)>>,
        max_bytes: u64,
    ) -> PyResult<Py<PyAny>> {
        let q = zarr::Selection {
            field: field.into(),
            run: run.map(timestamp).transpose().map_err(error)?,
            hour,
            member,
            level,
            indices: select.unwrap_or_default(),
            ..Default::default()
        };
        let sites: Vec<_> = locations
            .into_iter()
            .map(|(id, latitude, longitude)| grid::Location {
                id,
                latitude,
                longitude,
            })
            .collect();
        let report = py
            .detach(|| {
                self.runtime
                    .block_on(self.client.zarr_points(store, &q, &sites, max_bytes))
            })
            .map_err(error)?;
        convert(py, report)
    }

    /// Read an exact time and vertical coordinate at the closest horizontal cell.
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature=(store,field,lat,lon,*,run=None,hour=None,level=None,member=None,select=None,max_bytes=8_388_608))]
    fn zarr(
        &self,
        py: Python<'_>,
        store: &str,
        field: &str,
        lat: f64,
        lon: f64,
        run: Option<&str>,
        hour: Option<u32>,
        level: Option<f64>,
        member: Option<i32>,
        select: Option<std::collections::BTreeMap<String, (usize, usize)>>,
        max_bytes: u64,
    ) -> PyResult<Py<PyAny>> {
        let q = zarr::Selection {
            run: run.map(timestamp).transpose().map_err(error)?,
            hour,
            member,
            level,
            indices: select.unwrap_or_default(),
            ..zarr::Selection::new(field, lat, lon)
        };
        let report = py
            .detach(|| {
                self.runtime
                    .block_on(self.client.zarr(store, Some(&q), max_bytes))
            })
            .map_err(error)?;
        convert(py, report)
    }

    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature=(model,run,pattern,lat,lon,*,hour=None,product="",variable="",level="",member="",region="",max_bytes=16_777_216,sparse=false,subfield=None))]
    fn point(
        &self,
        py: Python<'_>,
        model: &str,
        run: &str,
        pattern: &Bound<'_, PyAny>,
        lat: f64,
        lon: f64,
        hour: Option<u16>,
        product: &str,
        variable: &str,
        level: &str,
        member: &str,
        region: &str,
        max_bytes: u64,
        sparse: bool,
        subfield: Option<usize>,
    ) -> PyResult<Py<PyAny>> {
        let sources = target(model, run, hour, product, variable, level)
            .and_then(|q| {
                q.member(member)
                    .region(region)
                    .for_location(lat, lon)?
                    .resolve()
            })
            .map_err(error)?;
        let pattern = Pattern::parse(pattern)?;
        let selection = pattern.selection();
        let data = py
            .detach(|| -> Result<_> {
                let sites = [grid::Location {
                    id: "point".into(),
                    latitude: lat,
                    longitude: lon,
                }];
                grid::validate_locations(&sites)?;
                anyhow::ensure!(
                    subfield.is_none()
                        || sparse && matches!(selection, grid::Selection::Message(_)),
                    "subfield requires sparse=True and a message number"
                );
                if sparse {
                    let report = self.runtime.block_on(self.client.grib_sparse(
                        &sources,
                        selection,
                        subfield.unwrap_or(1),
                        &sites,
                        max_bytes,
                    ))?;
                    return Ok(json!(report));
                }
                let subset = self
                    .runtime
                    .block_on(self.client.grib(&sources, selection, max_bytes))?;
                let fields = subset.sample_many(&sites)?;
                Ok(json!({"transfer":subset.transfer,"fields":fields}))
            })
            .map_err(error)?;
        convert(py, data)
    }

    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature=(model,run,path,*,pattern=None,hour=None,product="",variable="",level="",member="",region="",max_bytes=16_777_216))]
    fn fetch(
        &self,
        py: Python<'_>,
        model: &str,
        run: &str,
        path: PathBuf,
        pattern: Option<String>,
        hour: Option<u16>,
        product: &str,
        variable: &str,
        level: &str,
        member: &str,
        region: &str,
        max_bytes: u64,
    ) -> PyResult<Py<PyAny>> {
        let sources = target(model, run, hour, product, variable, level)
            .and_then(|q| q.member(member).region(region).resolve())
            .map_err(error)?;
        let opts = Download {
            pattern,
            max_bytes: Some(max_bytes),
            ..Default::default()
        };
        convert(
            py,
            py.detach(|| {
                self.runtime
                    .block_on(self.client.fetch(&sources, path, &opts))
            })
            .map_err(error)?,
        )
    }

    /// List one remote directory, THREDDS catalog or page of a public bucket.
    #[pyo3(signature=(provider,prefix="",*,token=None))]
    fn discover(
        &self,
        py: Python<'_>,
        provider: &str,
        prefix: &str,
        token: Option<&str>,
    ) -> PyResult<Py<PyAny>> {
        let page = py
            .detach(|| {
                self.runtime
                    .block_on(self.client.discover(provider, prefix, token))
            })
            .map_err(error)?;
        convert(py, page)
    }

    /// Find the last NEXRAD Level II scan starting at or before the UTC time.
    #[pyo3(signature=(station,at,*,within=15))]
    fn nexrad(&self, py: Python<'_>, station: &str, at: &str, within: u16) -> PyResult<Py<PyAny>> {
        let at = timestamp(at).map_err(error)?;
        let volume = py
            .detach(|| {
                self.runtime
                    .block_on(self.client.nexrad(station, at, within))
            })
            .map_err(error)?;
        convert(py, volume)
    }

    /// Without a message number, return a page of member names and offsets.
    /// With a number, select a GRIB message and optionally sample stations.
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature=(model,run,*,product="",offset=0,limit=8,message=None,locations=None,max_bytes=16_777_216))]
    fn archive(
        &self,
        py: Python<'_>,
        model: &str,
        run: &str,
        product: &str,
        offset: u64,
        limit: usize,
        message: Option<usize>,
        locations: Option<Vec<(String, f64, f64)>>,
        max_bytes: u64,
    ) -> PyResult<Py<PyAny>> {
        let data = py
            .detach(|| -> Result<_> {
                let sources = target(model, run, None, product, "", "")?.resolve()?;
                let src = &sources[0];
                let Some(number) = message else {
                    anyhow::ensure!(
                        locations.is_none(),
                        "sampling locations requires a GRIB message number"
                    );
                    anyhow::ensure!(
                        (1..=64).contains(&limit) && max_bytes >= 512,
                        "expected 1..64 headers and a budget of at least 512 bytes"
                    );
                    let limit = limit.min((max_bytes / 512).min(64) as usize);
                    return Ok(json!(
                        self.runtime
                            .block_on(self.client.tar_list(src, offset, limit))?
                    ));
                };
                let sites = locations.map(|values| {
                    values
                        .into_iter()
                        .map(|(id, latitude, longitude)| grid::Location {
                            id,
                            latitude,
                            longitude,
                        })
                        .collect::<Vec<_>>()
                });
                if let Some(points) = &sites {
                    grid::validate_locations(points)?;
                }
                let (member, remote) = self
                    .runtime
                    .block_on(self.client.tar_grib(src, offset, number, max_bytes))?;
                let fields = match sites {
                    Some(points) => json!(remote.sample_many(&points)?),
                    None => json!(remote.inspect()),
                };
                Ok(json!({"member":member,"transfer":remote.transfer,"fields":fields}))
            })
            .map_err(error)?;
        convert(py, data)
    }

    /// List NDFD validity times or sample a bulletin from one WMO issue.
    /// Locations are (id, latitude, longitude) tuples. Use UTC compact or RFC 3339 timestamps.
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature=(*,product="conus",variable="",run=None,as_of=None,message=None,valid=None,locations=None,max_bytes=4_194_304))]
    fn ndfd(
        &self,
        py: Python<'_>,
        product: &str,
        variable: &str,
        run: Option<&str>,
        as_of: Option<&str>,
        message: Option<usize>,
        valid: Option<&str>,
        locations: Option<Vec<(String, f64, f64)>>,
        max_bytes: u64,
    ) -> PyResult<Py<PyAny>> {
        let report = py
            .detach(|| -> Result<_> {
                let select = grid::NdfdQuery {
                    product,
                    variable,
                    run: run.map(timestamp).transpose()?,
                    as_of: as_of.map(timestamp).transpose()?,
                    message,
                    valid: valid.map(timestamp).transpose()?,
                };
                let sites = locations.map(|points| {
                    points
                        .into_iter()
                        .map(|(id, latitude, longitude)| grid::Location {
                            id,
                            latitude,
                            longitude,
                        })
                        .collect::<Vec<_>>()
                });
                if let Some(sites) = &sites {
                    grid::validate_locations(sites)?;
                }
                self.runtime.block_on(self.client.ndfd(
                    &select,
                    sites.as_deref().unwrap_or_default(),
                    max_bytes,
                ))
            })
            .map_err(error)?;
        convert(py, report)
    }

    /// Read a NOAA ARL directory or named fields for one or more locations.
    /// A forecast selects its exact valid time from the lead. For an archive
    /// choose an exact time or a zero-based slot within the file.
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature=(model,run,*,product="",hour=None,member=None,slot=None,time=None,fields=None,levels=None,locations=None,cells=None,verify=false,max_bytes=16_777_216))]
    fn arl(
        &self,
        py: Python<'_>,
        model: &str,
        run: &str,
        product: &str,
        hour: Option<u16>,
        member: Option<u16>,
        slot: Option<u64>,
        time: Option<&str>,
        fields: Option<Vec<String>>,
        levels: Option<Vec<usize>>,
        locations: Option<Vec<(String, f64, f64)>>,
        cells: Option<Vec<(usize, usize)>>,
        verify: bool,
        max_bytes: u64,
    ) -> PyResult<Py<PyAny>> {
        use oxidize_nwp::arl;
        let report = py
            .detach(|| -> Result<_> {
                let mut q = target(model, run, hour, product, "", "")?;
                if let Some(m) = member {
                    q = q.member(m.to_string());
                }
                let mut select = arl::Selection {
                    slot,
                    valid_time: time.map(timestamp).transpose()?,
                    fields: arl::fields(&fields.unwrap_or_default(), &levels.unwrap_or_default())?,
                    locations: locations
                        .unwrap_or_default()
                        .into_iter()
                        .map(|(id, latitude, longitude)| oxidize_nwp::Location {
                            id,
                            latitude,
                            longitude,
                        })
                        .collect(),
                    cells: cells.unwrap_or_default(),
                    verify,
                };
                let q = q.normalized()?;
                select.select_forecast(&q)?;
                self.runtime
                    .block_on(self.client.arl(&q.resolve()?, &select, max_bytes))
            })
            .map_err(error)?;
        convert(py, report)
    }

    /// Sample one DWD snow archive at (id, latitude, longitude) sites.
    #[pyo3(signature=(run,locations,*,product="obdn",max_bytes=2_000_000))]
    fn snow4(
        &self,
        py: Python<'_>,
        run: &str,
        locations: Vec<(String, f64, f64)>,
        product: &str,
        max_bytes: usize,
    ) -> PyResult<Py<PyAny>> {
        let q = target("snow4", run, None, product, "", "")
            .and_then(|q| q.normalized())
            .map_err(error)?;
        let sites: Vec<_> = locations
            .into_iter()
            .map(|(id, latitude, longitude)| grid::Location {
                id,
                latitude,
                longitude,
            })
            .collect();
        let data = py
            .detach(|| {
                self.runtime
                    .block_on(self.client.snow4(&q, &sites, max_bytes))
            })
            .map_err(error)?;
        convert(py, data)
    }

    /// Search the DWD station catalog. Pass near=(latitude,longitude) for distance ranking.
    #[pyo3(signature=(search="",*,near=None,limit=10,max_bytes=524_288,road=false))]
    fn stations(
        &self,
        py: Python<'_>,
        search: &str,
        near: Option<(f64, f64)>,
        limit: usize,
        max_bytes: usize,
        road: bool,
    ) -> PyResult<Py<PyAny>> {
        let data = py
            .detach(|| {
                self.runtime.block_on(
                    self.client
                        .find_stations(search, near, limit, max_bytes, road),
                )
            })
            .map_err(error)?;
        convert(py, data)
    }

    /// Retrieve native station guidance. The values in each series align with valid and hours.
    /// Set station to a provider ID or comma-separated hourly MOSMIX or SWSMOS IDs.
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature=(model,station="",*,run=None,icao=None,near=None,max_distance_km=None,hour=None,valid=None,fields=None,inventory=false,max_bytes=1_048_576))]
    fn mos(
        &self,
        py: Python<'_>,
        model: &str,
        station: &str,
        run: Option<&str>,
        icao: Option<&str>,
        near: Option<(f64, f64)>,
        max_distance_km: Option<f64>,
        hour: Option<u16>,
        valid: Option<&str>,
        fields: Option<Vec<String>>,
        inventory: bool,
        max_bytes: usize,
    ) -> PyResult<Py<PyAny>> {
        let q = oxidize_nwp::mos::Request {
            station,
            icao,
            near,
            max_distance_km,
            run: run.map(timestamp).transpose().map_err(error)?,
            valid: valid.map(timestamp).transpose().map_err(error)?,
            hour,
            fields: fields.as_deref().unwrap_or_default(),
            inventory,
        };
        let data = py
            .detach(|| self.runtime.block_on(self.client.mos(model, &q, max_bytes)))
            .map_err(error)?;
        convert(py, data)
    }

    /// Read a station sounding, inventory or series of converted profiles (hours=[] for all).
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature=(model,run,station,*,hour=None,member=None,inventory=false,hours=None,max_bytes=4_194_304))]
    fn bufkit(
        &self,
        py: Python<'_>,
        model: &str,
        run: &str,
        station: &str,
        hour: Option<u16>,
        member: Option<&Bound<'_, PyAny>>,
        inventory: bool,
        hours: Option<Vec<u16>>,
        max_bytes: u64,
    ) -> PyResult<Py<PyAny>> {
        use oxidize_nwp::bufkit::Selection;
        if inventory && (hour.is_some() || member.is_some()) {
            return Err(PyValueError::new_err(
                "inventory cannot select an hour or member",
            ));
        }
        let run = timestamp(run).map_err(error)?;
        let member = bufkit_member(member)?;
        if let Some(hours) = hours {
            if inventory || hour.is_some() {
                return Err(PyValueError::new_err(
                    "hours conflicts with hour and inventory",
                ));
            }
            let report = py
                .detach(|| {
                    self.runtime.block_on(self.client.bufkit_series(
                        model,
                        run,
                        station,
                        member.as_deref(),
                        &hours,
                        max_bytes,
                    ))
                })
                .map_err(error)?;
            return bufkit_profiles(py, report);
        }
        let q = (!inventory).then_some(Selection {
            hour: hour.unwrap_or_default(),
            member: member.as_deref(),
        });
        let report = py
            .detach(|| {
                self.runtime
                    .block_on(self.client.bufkit(model, run, station, q, max_bytes))
            })
            .map_err(error)?;
        bufkit_data(py, report)
    }

    /// Read a named NetCDF field at (id, latitude, longitude) sites.
    /// Select inclusive indices, numeric coordinates or UTC, e.g. ["time=@2025-01-01T06:00:00Z", "p=@850"].
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature=(model,run,field,locations,*,select=None,hour=None,product="",variable="",level="",member="",region="",max_bytes=16_777_216))]
    fn netcdf(
        &self,
        py: Python<'_>,
        model: &str,
        run: &str,
        field: &str,
        locations: Vec<(String, f64, f64)>,
        select: Option<Vec<String>>,
        hour: Option<u16>,
        product: &str,
        variable: &str,
        level: &str,
        member: &str,
        region: &str,
        max_bytes: u64,
    ) -> PyResult<Py<PyAny>> {
        let result = py
            .detach(|| {
                self.runtime.block_on(async {
                    let sites: Vec<_> = locations
                        .into_iter()
                        .map(|(id, latitude, longitude)| grid::Location {
                            id,
                            latitude,
                            longitude,
                        })
                        .collect();
                    grid::validate_locations(&sites)?;
                    let m = oxidize_nwp::model(model)?;
                    let (product, field) = m.netcdf_field(product, field);
                    let variable = m.netcdf_variable(product, variable, field);
                    let selection = select
                        .unwrap_or_default()
                        .iter()
                        .try_fold(netcdf::Selection::new(field), |q, s| q.parse_range(s))?;
                    let sources = target(model, run, hour, product, variable, level)?
                        .member(member)
                        .region(region)
                        .for_locations(&sites)?
                        .resolve()?;
                    let source = self.client.netcdf_source(sources).await?;
                    self.client
                        .netcdf_points(&source, &selection, &sites, max_bytes)
                        .await
                })
            })
            .map_err(error)?;
        convert(py, result)
    }

    /// List Austrian datasets, inspect one, or query (id, latitude, longitude) tuples.
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature=(dataset=None,*,locations=None,variables=None,run=None,offset=None,start=None,end=None,max_bytes=None))]
    fn geosphere(
        &self,
        py: Python<'_>,
        dataset: Option<&str>,
        locations: Option<Vec<(String, f64, f64)>>,
        variables: Option<Vec<String>>,
        run: Option<&str>,
        offset: Option<usize>,
        start: Option<&str>,
        end: Option<&str>,
        max_bytes: Option<usize>,
    ) -> PyResult<Py<PyAny>> {
        let value = py
            .detach(|| {
                self.runtime.block_on(async {
                    let read = locations.is_some()
                        || variables.is_some()
                        || run.is_some()
                        || offset.is_some()
                        || start.is_some()
                        || end.is_some()
                        || max_bytes.is_some();
                    let Some(id) = dataset else {
                        anyhow::ensure!(!read, "supply a dataset");
                        return Ok(json!(self.client.geosphere_datasets().await?));
                    };
                    if !read {
                        return Ok(json!(self.client.geosphere_product(id).await?));
                    }
                    let q = geosphere::Query {
                        locations: locations
                            .unwrap_or_default()
                            .into_iter()
                            .map(|(id, latitude, longitude)| grid::Location {
                                id,
                                latitude,
                                longitude,
                            })
                            .collect(),
                        variables: variables.unwrap_or_default(),
                        run: run.map(timestamp).transpose()?,
                        offset,
                        start: start.map(timestamp).transpose()?,
                        end: end.map(timestamp).transpose()?,
                        max_bytes,
                    };
                    grid::validate_locations(&q.locations)?;
                    anyhow::ensure!(!q.variables.is_empty(), "supply variables");
                    let product = self.client.geosphere_product(id).await?;
                    Ok(json!(self.client.geosphere(&product, &q).await?))
                })
            })
            .map_err(error)?;
        convert(py, value)
    }
}

fn bufkit_member(member: Option<&Bound<'_, PyAny>>) -> PyResult<Option<String>> {
    member
        .map(|v| -> PyResult<String> {
            if let Ok(label) = v.extract::<String>() {
                if !label.trim().is_empty() {
                    return Ok(label);
                }
            } else if !v.is_instance_of::<pyo3::types::PyBool>()
                && let Ok(index) = v.extract::<u8>()
                && index < 128
            {
                return Ok(index.to_string());
            }
            Err(PyValueError::new_err(
                "expected a BUFKIT member index or label",
            ))
        })
        .transpose()
}
fn station_profile(p: &oxidize_nwp::bufkit::Sounding) -> Result<serde_json::Value> {
    let mut profile = json!(p.profile()?);
    profile["station"] = json!(p.station);
    profile["station_number"] = json!(p.station_number);
    profile["member"] = json!(p.member);
    profile["member_index"] = json!(p.member_index);
    Ok(profile)
}

fn bufkit_profiles(py: Python<'_>, report: oxidize_nwp::bufkit::Series) -> PyResult<Py<PyAny>> {
    let first = report
        .soundings
        .first()
        .ok_or_else(|| PyValueError::new_err("empty BUFKIT series"))?;
    let profiles = report
        .soundings
        .iter()
        .map(station_profile)
        .collect::<Result<Vec<_>>>()
        .map_err(error)?;
    convert(
        py,
        json!({"transfer":report.transfer,"profiles":profiles,"station":first.station,
                "member":first.member,"member_index":first.member_index,"elevation_m":first.elevation_m}),
    )
}
fn bufkit_data(py: Python<'_>, report: oxidize_nwp::bufkit::Report) -> PyResult<Py<PyAny>> {
    use oxidize_nwp::bufkit::Data;
    let mut data = json!(report);
    if let Data::Sounding(p) = &report.data {
        data["profile"] = station_profile(p).map_err(error)?;
    }
    convert(py, data)
}

/// Inspect a local BUFKIT text or BUZ file. Use hours=[] for every lead.
#[pyfunction]
#[pyo3(signature=(path,*,hour=None,member=None,inventory=false,hours=None,max_bytes=4_194_304))]
pub fn bufkit_file(
    py: Python<'_>,
    path: PathBuf,
    hour: Option<u16>,
    member: Option<&Bound<'_, PyAny>>,
    inventory: bool,
    hours: Option<Vec<u16>>,
    max_bytes: u64,
) -> PyResult<Py<PyAny>> {
    use oxidize_nwp::bufkit::{Selection, StationFile};
    if (inventory && (member.is_some() || hours.is_some() || hour.is_some()))
        || (hour.is_some() && hours.is_some())
    {
        return Err(PyValueError::new_err("choose inventory, hour or hours"));
    }
    let member = bufkit_member(member)?;
    if let Some(hours) = hours {
        let series = py
            .detach(|| StationFile::open(path, max_bytes)?.series(member.as_deref(), &hours))
            .map_err(error)?;
        return bufkit_profiles(py, series);
    }
    let q = (!inventory).then_some(Selection {
        hour: hour.unwrap_or_default(),
        member: member.as_deref(),
    });
    let report = py
        .detach(|| StationFile::open(path, max_bytes)?.read(q))
        .map_err(error)?;
    bufkit_data(py, report)
}
