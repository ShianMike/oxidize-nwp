//! Representative cells for the optional OM provider checks. Many coastal,
//! cropped or triangular domains have no values at their first array element.
use oxidize_nwp::om::Cell;

pub fn sample(id: &str) -> Cell {
    let (lat, lon) = match id {
        s if s.starts_with("dwd_") && s.contains("_native") => (52.52, 13.405),
        s if s.starts_with("dwd_icon_d2") && !s.contains("native") => (50., 10.),
        s if s.starts_with("meteofrance_arome_france") => (48.85, 2.35),
        "ncep_rrfs_north_america" => (37., -95.),
        s if s.contains("_europe_ensemble") => (51.5, -0.1),
        "glofas_forecast_v4" => (30., 90.),
        "copernicus_era5_ocean"
        | "dwd_gwam"
        | "ecmwf_wam"
        | "ecmwf_wam025"
        | "meteofrance_currents"
        | "meteofrance_sea_surface_temperature"
        | "meteofrance_wave"
        | "ncep_gfswave016"
        | "ncep_gfswave025" => (21.5, 122.5),
        "cmc_gem_gdps_15km_upper_level" => (14.6, 120.98),
        _ => return Cell::Index { row: 0, column: 0 },
    };
    Cell::Point { lat, lon }
}

pub fn variable(names: &[String]) -> Option<&str> {
    [
        "temperature_2m",
        "wave_height",
        "precipitation",
        "geopotential_height_500hPa",
    ]
    .into_iter()
    .find(|v| names.iter().any(|s| s == v))
    .or_else(|| names.first().map(String::as_str))
}
