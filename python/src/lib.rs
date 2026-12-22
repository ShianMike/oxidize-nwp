//! Python interface to the numerical weather prediction engine.
mod api;
use pyo3::prelude::*;

#[pymodule]
fn _oxidize_nwp(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    m.add(
        "BUFKIT_MODELS",
        pyo3::types::PyTuple::new(m.py(), oxidize_nwp::bufkit::MODELS.iter().copied())?,
    )?;
    m.add(
        "MOS_MODELS",
        pyo3::types::PyTuple::new(m.py(), oxidize_nwp::mos::MODELS.iter().copied())?,
    )?;
    m.add(
        "ARCO_STORES",
        pyo3::types::PyTuple::new(m.py(), oxidize_nwp::zarr::arco_stores())?,
    )?;
    m.add(
        "SEASONAL_STORES",
        pyo3::types::PyTuple::new(m.py(), oxidize_nwp::zarr::seasonal_stores())?,
    )?;
    m.add_class::<api::Client>()?;
    m.add_function(wrap_pyfunction!(api::models, m)?)?;
    m.add_function(wrap_pyfunction!(api::load_catalog, m)?)?;
    m.add_function(wrap_pyfunction!(api::urls, m)?)?;
    m.add_function(wrap_pyfunction!(api::run_for, m)?)?;
    m.add_function(wrap_pyfunction!(api::profile, m)?)?;
    m.add_function(wrap_pyfunction!(api::sample, m)?)?;
    m.add_function(wrap_pyfunction!(api::local_arrays, m)?)?;
    m.add_function(wrap_pyfunction!(api::local_inventory, m)?)?;
    m.add_function(wrap_pyfunction!(api::crop, m)?)?;
    m.add_function(wrap_pyfunction!(api::subset, m)?)?;
    m.add_function(wrap_pyfunction!(api::analyze, m)?)?;
    m.add_function(wrap_pyfunction!(api::bufkit_file, m)?)?;
    Ok(())
}
