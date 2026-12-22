use super::*;

const DOCS: &str = "https://eccc-msc.github.io/open-data/msc-data/nwp/readme_nwp_en/";
const ROOT: &str = "https://dd.weather.gc.ca";
const PARAMS: List = &["variable", "level"];

// Each product is split by parameter. Keep the native spelling and level
// notation because it varies even between models at the same centre.
struct Profile {
    id: &'static str,
    name: &'static str,
    directory: &'static str,
    tag: &'static str,
    grid: &'static str,
    variable: &'static str,
    level: &'static str,
    cycles: &'static [u32],
    max: u16,
    step: u16,
    by_hour: bool,
    format: Format,
}

macro_rules! profile {
    ($id:literal, $name:literal, $dir:literal, $tag:literal, $grid:literal, $var:literal, $lev:literal, $cycles:expr, $max:literal, $step:literal, $by:literal, $fmt:ident) => {
        Profile {
            id: $id,
            name: $name,
            directory: $dir,
            tag: $tag,
            grid: $grid,
            variable: $var,
            level: $lev,
            cycles: $cycles,
            max: $max,
            step: $step,
            by_hour: $by,
            format: Format::$fmt,
        }
    };
}
const PROFILES: &[Profile] = &[
    profile!(
        "hrepa",
        "High Resolution Ensemble Precipitation Analysis",
        "model_hrepa/2.5km",
        "HREPA",
        "RLatLon0.0225",
        "Precip-Accum06h",
        "Sfc",
        SYNOPTIC,
        0,
        1,
        false,
        Netcdf
    ),
    profile!(
        "nsrps-caldas",
        "Canadian Land Data Assimilation System",
        "model_nsrps-caldas/2.5km",
        "NSRPS-CaLDAS",
        "RLatLon0.0225",
        "AirTemp",
        "AGL-1.5m",
        THREE,
        0,
        1,
        false,
        Netcdf
    ),
    profile!(
        "ohps",
        "Operational Hydrodynamic Prediction System, St. Lawrence",
        "model_ohps/slfe/100m",
        "OHPS-SLFE",
        "PS100m",
        "WaterLvlRiver",
        "Sfc",
        &[],
        48,
        1,
        true,
        Netcdf
    ),
    profile!(
        "gdps",
        "Global Deterministic",
        "model_gdps/15km",
        "GDPS",
        "LatLon0.15",
        "AirTemp",
        "AGL-2m",
        TWICE,
        240,
        1,
        true,
        Grib
    ),
    profile!(
        "gdps-geml",
        "Global GEML",
        "model_gdps-geml/25km",
        "GDPS-GEML",
        "LatLon0.25",
        "AirTemp",
        "AGL-2m",
        TWICE,
        240,
        6,
        true,
        Grib
    ),
    profile!(
        "rdps",
        "Regional Deterministic",
        "model_rdps/10km",
        "RDPS",
        "RLatLon0.09",
        "AirTemp",
        "AGL-2m",
        SYNOPTIC,
        84,
        1,
        true,
        Grib
    ),
    profile!(
        "hrdps",
        "High Resolution Deterministic",
        "model_hrdps/continental/2.5km",
        "HRDPS",
        "RLatLon0.0225",
        "TMP",
        "AGL-2m",
        SYNOPTIC,
        48,
        1,
        true,
        Grib
    ),
    profile!(
        "caps",
        "Canadian Arctic Prediction",
        "model_caps/3km",
        "CAPS",
        "RLatLon0.03",
        "AirTemp",
        "AGL-2m",
        TWICE,
        48,
        1,
        true,
        Grib
    ),
    profile!(
        "geps-prob",
        "Global Ensemble probabilities",
        "ensemble/geps/grib2/products",
        "GEPS",
        "latlon0p5x0p5",
        "TEMP",
        "TGL_2m",
        TWICE,
        384,
        3,
        true,
        Grib
    ),
    profile!(
        "geps",
        "Global Ensemble",
        "ensemble/geps/grib2/raw",
        "GEPS",
        "latlon0p5x0p5",
        "TMP",
        "TGL_2m",
        TWICE,
        384,
        3,
        true,
        Grib
    ),
    profile!(
        "reps",
        "Regional Ensemble",
        "ensemble/reps/10km/grib2",
        "REPS",
        "RLatLon0.09x0.09",
        "TMP",
        "AGL-2m",
        SYNOPTIC,
        72,
        3,
        true,
        Grib
    ),
    profile!(
        "raqdps",
        "Regional Air Quality",
        "model_raqdps/10km/grib2",
        "RAQDPS",
        "RLatLon0.09",
        "NO2",
        "Sfc",
        TWICE,
        72,
        1,
        true,
        Grib
    ),
    profile!(
        "rdaqa",
        "Regional Air Quality Analysis",
        "model_rdaqa/10km",
        "RDAQA-FW",
        "RLatLon0.09",
        "PM2.5",
        "Sfc",
        &[],
        0,
        1,
        false,
        Grib
    ),
    profile!(
        "rdpa",
        "Regional Precipitation Analysis",
        "model_rdpa/10km",
        "RDPA",
        "RLatLon0.09",
        "APCP-Accum6h",
        "Sfc",
        SYNOPTIC,
        0,
        1,
        false,
        Grib
    ),
    profile!(
        "hrdpa",
        "High Resolution Precipitation Analysis",
        "model_hrdpa/2.5km",
        "HRDPA",
        "RLatLon0.0225",
        "APCP-Accum6h",
        "Sfc",
        SYNOPTIC,
        0,
        1,
        false,
        Grib
    ),
    profile!(
        "gdwps",
        "Global Deterministic Wave",
        "model_gdwps/25km",
        "GDWPS",
        "LatLon0.25",
        "HTSGW",
        "Sfc",
        TWICE,
        240,
        1,
        false,
        Grib
    ),
    profile!(
        "gewps",
        "Global Ensemble Wave",
        "model_gewps/25km",
        "GEWPS",
        "LatLon0.25",
        "HTSGW",
        "Sfc",
        TWICE,
        384,
        3,
        false,
        Grib
    ),
    profile!(
        "rdwps",
        "Lake Erie Deterministic Wave",
        "model_rdwps/erie/1km",
        "RDWPS-Lake-Erie",
        "LatLon0.009x0.012",
        "HTSGW",
        "Sfc",
        SYNOPTIC,
        84,
        1,
        false,
        Grib
    ),
    profile!(
        "rewps",
        "Great Lakes Ensemble Wave",
        "model_rewps/great-lakes/grib2",
        "REWPS-Great-Lakes",
        "LatLon0.022x0.031",
        "HTSGW",
        "Sfc",
        SYNOPTIC,
        72,
        3,
        false,
        Grib
    ),
    profile!(
        "hrdlps",
        "High Resolution Land",
        "model_hrdlps/2.5km",
        "HRDLPS",
        "RLatLon0.0225",
        "AirTemp",
        "AGL-1.5m",
        TWICE,
        48,
        1,
        true,
        Netcdf
    ),
    profile!(
        "gdsps",
        "Global Storm Surge",
        "model_gdsps/15km",
        "GDSPS",
        "LatLon0.144x0.200",
        "ETAS",
        "Sfc",
        TWICE,
        240,
        1,
        false,
        Netcdf
    ),
    profile!(
        "resps",
        "Northwest Atlantic Ensemble Storm Surge",
        "model_resps/atlantic-nw/9km",
        "RESPS-Atlantic-North-West",
        "LatLon0.083",
        "ETAS",
        "Sfc",
        TWICE,
        72,
        1,
        false,
        Netcdf
    ),
    profile!(
        "ciops",
        "Coastal Ice Ocean East",
        "model_ciops/east/2km",
        "CIOPS-East",
        "LatLon0.03x0.02",
        "SeaIceAreaFraction",
        "Sfc",
        SYNOPTIC,
        48,
        1,
        true,
        Netcdf
    ),
    profile!(
        "wcps",
        "Water Cycle Prediction",
        "model_wcps/ocean-atmosphere/1km",
        "WCPS",
        "LatLon0.008",
        "AirTemp",
        "AGL-1.5m",
        SYNOPTIC,
        48,
        1,
        true,
        Netcdf
    ),
    profile!(
        "giops",
        "Global Ice Ocean",
        "model_giops/netcdf/lat_lon/2d",
        "GIOPS",
        "latlon0.2x0.2",
        "iiceconc",
        "sfc_0",
        TWICE,
        240,
        3,
        true,
        Netcdf
    ),
    profile!(
        "riops",
        "Regional Ice Ocean",
        "model_riops/netcdf/forecast/polar_stereographic/2d",
        "RIOPS",
        "PS5km",
        "IICECONC",
        "SFC",
        SYNOPTIC,
        48,
        1,
        true,
        Netcdf
    ),
];

pub(super) fn models() -> Vec<Model> {
    PROFILES
        .iter()
        .map(|p| {
            let products: List = match p.format {
                Format::Netcdf => &["netcdf"],
                _ => &["grib2"],
            };
            let m = Model::new(p.id, p.name, "ECCC", DOCS, products, resolve)
                .cycles(p.cycles)
                .lead(p.max, p.step)
                .options(PARAMS)
                .note("One parameter per file. Use provider spelling for --variable and --level.");
            match p.id {
                "nsrps-caldas" => m.aliases(&["caldas"]),
                "ohps" => m.aliases(&["ohps-slfe"]).note("Hourly analyses. Forecasts to 48 h at 00, 06, 12 and 18 UTC. WaterLvlRiver at Sfc or RiverVelocity at DBS-Avg."),
                "gdps" => m.aliases(&["gem", "gem-global"]),
                "rdps" => m.aliases(&["gem-regional"]),
                "hrdps" => m.aliases(&["gem-hrdps"]),
                "geps-prob" => m.aliases(&["geps-prod"]).first(3),
                _ => m,
            }
        })
        .chain(seasonal_models())
        .collect()
}
fn resolve(q: &Query) -> Result<Vec<Source>> {
    let p = PROFILES
        .iter()
        .find(|p| p.id == q.model)
        .context("unknown Canadian product")?;
    let (d, c, f) = (q.date(), q.cycle(), q.hour);
    let v = if q.variable.is_empty() {
        p.variable
    } else {
        &q.variable
    };
    let l = if q.level.is_empty() {
        p.level
    } else {
        &q.level
    };
    let dir = if p.by_hour {
        format!("{f:03}/")
    } else {
        String::new()
    };
    ensure!(
        p.id != "ohps" || f == 0 || SYNOPTIC.contains(&q.run.hour()),
        "OHPS hourly analyses use lead 0, forecasts run every six hours"
    );
    let prefix = format!("{d}T{c}Z_MSC_{}_{v}_{l}_{}", p.tag, p.grid);
    let name = match p.id {
        "geps-prob" => format!(
            "CMC_geps-prob_{v}_{l}_{}_{d}{c}_P{f:03}_all-products.grib2",
            p.grid
        ),
        "geps" => format!(
            "CMC_geps-raw_{v}_{l}_{}_{d}{c}_P{f:03}_allmbrs.grib2",
            p.grid
        ),
        "giops" => {
            let suffix = if f == 0 {
                format!("{d}{c}_Anal000")
            } else {
                format!("3h-mean_{d}{c}_P{f:03}")
            };
            format!("CMC_giops_{v}_{l}_{}_{suffix}.nc", p.grid)
        }
        "hrepa" | "nsrps-caldas" => format!("{prefix}_PT0H.nc"),
        "ohps" if f == 0 => format!("{prefix}_PT0H.nc"),
        "riops" => format!("{prefix}_P{f:03}.nc"),
        "rdpa" | "hrdpa" | "gdps-geml" | "rdaqa" => format!("{prefix}_PT{f}H.grib2"),
        _ => format!("{prefix}_PT{f:03}H.{}", p.format.extension()),
    };
    Ok(vec![
        Source::new(
            "msc",
            format!("{ROOT}/{d}/WXO-DD/{}/{c}/{dir}{name}", p.directory),
        )
        .format(p.format),
    ])
}

// Keep calendar intervals separate from elapsed hours. P00M is the month
// of initialization. Valid time is the exclusive end, as in GRIB section 4.
const MONTHS: List = &[
    "P00M", "P01M", "P02M", "P03M", "P04M", "P05M", "P06M", "P07M", "P08M", "P09M", "P10M", "P11M",
];
const PERIODS: List = &[
    "P00M",
    "P01M",
    "P02M",
    "P03M",
    "P04M",
    "P05M",
    "P06M",
    "P07M",
    "P08M",
    "P09M",
    "P10M",
    "P11M",
    "P00M-P02M",
    "P01M-P03M",
    "P02M-P04M",
    "P03M-P05M",
    "P04M-P06M",
    "P05M-P07M",
    "P06M-P08M",
    "P07M-P09M",
    "P08M-P10M",
    "P09M-P11M",
];
const SEASONAL_DOCS: &str =
    "https://eccc-msc.github.io/open-data/msc-data/nwp_cansips/readme_cansips-datamart_en/";

fn seasonal_models() -> [Model; 2] {
    let make = |id, name, products| {
        Model::new(id, name, "ECCC", SEASONAL_DOCS, products, seasonal)
            .cycles(&[0])
            .lead(0, 1)
            .options(PARAMS)
    };
    [make("cansips","Canadian Seasonal to Interannual Prediction System",PERIODS)
        .note("First of each month from November 2023. P00M is the initial month. Monthly files default to AirTemp, windows to AirTemp-ProbAboveNormal. Try PrecipAccum-ProbGT70Pct or GeopotentialHeight."),
    make("cansips-hindcast","Canadian Seasonal to Interannual Prediction System hindcasts",MONTHS).archived()
        .note("First of each month from 1990 through 2020. One field across members. Select P00M to P11M for the month offset.")]
}
pub(super) fn months(product: &str) -> Result<chrono::Months> {
    let product = if product.is_empty() { "P00M" } else { product };
    ensure!(
        PERIODS.contains(&product),
        "unknown CanSIPS interval {product}"
    );
    let last = product.rsplit('-').next().unwrap();
    Ok(chrono::Months::new(last[1..3].parse::<u32>()? + 1))
}
fn seasonal(q: &Query) -> Result<Vec<Source>> {
    use chrono::Datelike;
    let hindcast = q.model == "cansips-hindcast";
    let (folder, tag) = if hindcast {
        ensure!(
            (1990..=2020).contains(&q.run.year()),
            "CanSIPS hindcasts cover 1990 through 2020"
        );
        ("hindcast", "CanSIPS-Hindcast")
    } else {
        ensure!(
            (q.run.year(), q.run.month()) >= (2023, 11),
            "use November 2023 or later for the current CanSIPS layout"
        );
        ("forecast", "CanSIPS")
    };
    let window = q.product.contains('-');
    let variable = if !q.variable.is_empty() {
        q.variable.as_str()
    } else if window {
        "AirTemp-ProbAboveNormal"
    } else {
        "AirTemp"
    };
    let (base, prob) = variable
        .split_once("-Prob")
        .map_or((variable, None), |(v, p)| (v, Some(p)));
    let levels: List = if let Some(stat) = prob {
        ensure!(!hindcast, "CanSIPS probability products require a forecast");
        ensure!(
            matches!(
                stat,
                "AboveNormal"
                    | "BelowNormal"
                    | "NearNormal"
                    | "GT10Pct"
                    | "GT20Pct"
                    | "GT30Pct"
                    | "GT40Pct"
                    | "GT50Pct"
                    | "GT60Pct"
                    | "GT70Pct"
                    | "GT80Pct"
                    | "GT90Pct"
            ),
            "unknown CanSIPS probability statistic"
        );
        match base {
            "AirTemp" | "AirTemp-Min24h" | "AirTemp-Max24h" => &["AGL-2m"],
            "PrecipAccum" | "SnowWaterEquiv" => &["Sfc"],
            _ => bail!("unknown CanSIPS probability variable {base}"),
        }
    } else {
        ensure!(!window, "three-month windows require a probability field");
        match base {
            "AirTemp" => &["AGL-2m", "ISBL-0850"],
            "GeopotentialHeight" => &["ISBL-0500"],
            "PrecipRate" | "WaterTemp" => &["Sfc"],
            "Pressure" => &["MSL"],
            "SeaSfcHeight-Geoid" => &[""],
            "WindU" | "WindV" => &["ISBL-0200", "ISBL-0850"],
            _ => bail!("unknown CanSIPS field {base}"),
        }
    };
    let level = if q.level.is_empty() {
        levels[0]
    } else {
        q.level.as_str()
    };
    ensure!(
        levels.contains(&level),
        "invalid level for {variable}, expected {levels:?}"
    );
    let suffix = if level.is_empty() {
        String::new()
    } else {
        format!("_{level}")
    };
    let folder_date = q.run.format("%Y/%m");
    let init = q.run.format("%Y%m");
    let period = &q.product;
    let path = format!(
        "{ROOT}/today/model_cansips/100km/{folder}/{folder_date}/{init}_MSC_{tag}_{variable}{suffix}_LatLon1.0_{period}.grib2"
    );
    Ok(vec![Source::new("msc", path).format(Format::Grib)])
}
