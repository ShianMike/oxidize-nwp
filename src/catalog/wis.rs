//! Short-lived WIS2 products, as published in the WMO global cache.
use super::*;

pub(crate) const ROOT: &str = "https://wis2globalcache.s3.amazonaws.com/";
const DOCS: &str = "https://registry.opendata.aws/wis2-global-cache/";
const REGIONS: List = &[
    "europe",
    "americas",
    "asia",
    "africa",
    "south-america",
    "australia",
];
const TILES: List = &[
    "-50_0_70_90",
    "-170_0_-50_90",
    "70_0_-170_90",
    "-50_-90_70_0",
    "-170_-90_-50_0",
    "70_-90_-170_0",
];
const ANALYSIS: List = &[
    "cape-most-unstable-below-500hpa",
    "cape-surface",
    "dewpoint-temperature.1_5",
    "geopotential-height.20000",
    "geopotential-height.25000",
    "geopotential-height.50000",
    "geopotential-height.85000",
    "pressure-reduced-to-msl",
    "relative-humidity.20000",
    "relative-humidity.50000",
    "relative-humidity.70000",
    "relative-humidity.85000",
    "temperature.1_5",
    "temperature.20000",
    "temperature.25000",
    "temperature.50000",
    "temperature.85000",
    "total-cloud-cover",
    "u-component-of-wind.10",
    "u-component-of-wind.20000",
    "u-component-of-wind.25000",
    "u-component-of-wind.50000",
    "u-component-of-wind.70000",
    "u-component-of-wind.85000",
    "u-component-of-wind.92500",
    "v-component-of-wind.10",
    "v-component-of-wind.20000",
    "v-component-of-wind.25000",
    "v-component-of-wind.50000",
    "v-component-of-wind.70000",
    "v-component-of-wind.85000",
    "v-component-of-wind.92500",
];
static FORECAST: LazyLock<Vec<&'static str>> = LazyLock::new(|| {
    let mut names = ANALYSIS.to_vec();
    names.extend([
        "precipitation-accumulation-3h",
        "snowfall-accumulation-water-equivalent-unsmoothed-orography-3h",
        "wind-speed-gust-max-3h.10",
        "temperature-max-3h.1_5",
        "temperature-min-3h.1_5",
        "precipitation-accumulation-6h",
        "snowfall-accumulation-water-equivalent-unsmoothed-orography-6h",
        "wind-speed-gust-max-6h.10",
    ]);
    names
});

pub(super) fn variables(p: &str) -> List {
    match p {
        "analysis" => ANALYSIS,
        "forecast" => FORECAST.as_slice(),
        _ => &[],
    }
}

pub(super) fn models() -> Vec<Model> {
    let model = |id, name, provider, products| {
        Model::new(id, name, provider, DOCS, products, resolve).cycles(TWICE)
    };
    vec![
        model("cma-geps", "CMA global ensemble guidance", "CMA", &["global"]).lead(360, 3)
            .note("One WIPPS GRIB2 bundle per step. Three-hourly to 78 h, then six-hourly. Short retention."),
        model("cma-dust", "CMA 15 km Asian dust forecast", "CMA", &["asia"]).lead(168, 1)
            .note("Hourly through 72 h, then three-hourly. One NetCDF file per step. Short retention."),
        model("wipps-it", "Italian limited-area WIPPS forecast", "MeteoAM", &["regional"]).lead(48, 1)
            .note("Rolling day and month keys. Reads check the year encoded in GRIB."),
        model("wrf-cyprus", "Cyprus WRF", "Cyprus Department of Meteorology", &["T2m", "W10m", "MSLP", "Precipitation"])
            .lead(0, 1)
            .note("Latest run only. Each WMO bulletin file bundles multiple forecast steps. Use --message to select a field."),
        model("ukmo-wis", "Met Office global WIS2 tiles", "Met Office", &["forecast", "analysis"]).lead(144, 3)
            .options(&["region", "variable"])
            .note("Use europe (default), americas, asia, africa, south-america or australia. Forecasts every 3 h to 72 h, then every 6 h."),
    ]
}

impl Query {
    /// Choose an available tile or a server-side subset for one site.
    pub fn for_location(self, latitude: f64, longitude: f64) -> Result<Self> {
        self.for_locations(&[crate::Location {
            id: "point".into(),
            latitude,
            longitude,
        }])
    }

    /// Select a shared region. Explicit regions always take precedence.
    /// FMI receives a coarse area around nearby sites, never the site IDs.
    pub fn for_locations(mut self, sites: &[crate::Location]) -> Result<Self> {
        crate::validate_locations(sites)?;
        let m = model(&self.model)?;
        if !self.region.is_empty() {
            return Ok(self);
        }
        if m.id == "chimere-hu" {
            if let Some(name) = pannonian::city(sites) {
                self.region = name.into();
            }
        } else if m.id == "auswave-g" && self.product.is_empty() {
            let points: Vec<_> = sites.iter().map(|s| (s.latitude, s.longitude)).collect();
            self.product = access::wave_grid(&points)
                .context("no shared AUSWAVE grid for these sites")?
                .into();
        } else if m.id == "nwps" && self.product.is_empty() {
            self.product = nwps::shared(sites)?.into();
        } else if let Some(area) = pacific::region(m.id, sites)? {
            self.region = area;
        } else if let Some(area) = finland::region(m.id, sites)? {
            self.region = area;
        } else {
            for site in sites {
                if let Some(tile) = m.region_at(site.latitude, site.longitude)? {
                    ensure!(
                        self.region.is_empty() || self.region == tile,
                        "sites span multiple tiles, split by --region ({} and {})",
                        self.region,
                        tile
                    );
                    self.region = tile.into();
                }
            }
        }
        Ok(self)
    }
}

impl Model {
    /// Named grid or WIS2 tile for a point, including wrapped longitudes near 180°.
    /// Returns None for models that do not use geographic tile selection.
    pub fn region_at(&self, latitude: f64, longitude: f64) -> Result<Option<&'static str>> {
        crate::location::coordinates(latitude, longitude)?;
        #[cfg(feature = "grid")]
        if self.id == "rrfs-retro" {
            let region = crate::om::retro_region(latitude, longitude)
                .context("location outside the archived RRFS domains")?;
            return Ok(Some(region));
        }
        if self.id != "ukmo-wis" {
            return Ok(None);
        }
        let lon = (longitude + 180.).rem_euclid(360.) - 180.;
        let col = if (-50.0..70.0).contains(&lon) {
            0
        } else if (-170.0..-50.0).contains(&lon) {
            1
        } else {
            2
        };
        Ok(Some(REGIONS[col + if latitude < 0. { 3 } else { 0 }]))
    }
}

fn tile(q: &Query) -> Result<String> {
    let p = q.product.as_str();
    let f = q.hour;
    let region = q.area(REGIONS)?;
    let tile = TILES[REGIONS
        .iter()
        .position(|s| *s == region)
        .context("unknown tile")?];
    let field = if q.variable.is_empty() {
        "temperature.1_5"
    } else {
        q.variable.as_str()
    };
    ensure!(
        variables(p).contains(&field),
        "unknown {p} variable {field}, see 'oxinwp show ukmo-wis'"
    );
    let available = if p == "analysis" {
        f == 0
    } else if field.contains("-6h") {
        f > 72 && f.is_multiple_of(6)
    } else if field.starts_with("temperature-max-") || field.starts_with("temperature-min-") {
        (57..=72).contains(&f)
    } else if field.contains("-3h") {
        f <= 72
    } else {
        f <= 72 || f.is_multiple_of(6)
    };
    ensure!(available, "{field} unavailable at {f} h for {p}");
    let init = q.run.format("%Y%m%dT%H0000Z");
    let valid = q.valid_time()?.format("%Y-%m-%dT%H_00_00Z").to_string();
    Ok(format!(
        "{p}/medium-range/deterministic/global/{init}.global.{p}.{tile}.{valid}.{field}.grib2"
    ))
}

fn resolve(q: &Query) -> Result<Vec<Source>> {
    let f = q.hour;
    let stamp = q.run.format("%Y%m%d%H0000");
    let (center, key, format) = match q.model.as_str() {
        "cma-geps" => {
            ensure!(
                f <= 78 || f.is_multiple_of(6),
                "CMA GEPS runs every six hours after 78 h"
            );
            (
                "cn-cma",
                format!(
                    "forecast/medium-range/probabilistic/global/Z_NAFP_C_BABJ_{stamp}_P_CMA-WIPPSGEPS-GLB-{f:03}.grib2"
                ),
                Format::Grib,
            )
        }
        "cma-dust" => {
            ensure!(
                f <= 72 || f.is_multiple_of(3),
                "dust output is three-hourly after 72 h"
            );
            (
                "cn-cma",
                format!(
                    "forecast/medium-range/deterministic/limited-area/Z_NAFP_C_BABJ_{stamp}_P_CEMC-CMA-CW-DUST_15KM_ASIA-{f:03}00.nc"
                ),
                Format::Netcdf,
            )
        }
        "wipps-it" => (
            "it-meteoam",
            format!(
                "forecast/short-range/deterministic/limited-area/WIPPS_{}_{f:03}",
                q.run.format("%d%m_%H")
            ),
            Format::Grib,
        ),
        "wrf-cyprus" => (
            "cy-dom",
            format!(
                "forecast/short-range/deterministic/limited-area/WRF_{}.grb",
                q.product
            ),
            Format::Wmo,
        ),
        "ukmo-wis" => ("uk-metoffice-wmc", tile(q)?, Format::Grib),
        _ => bail!("unknown WIS2 product"),
    };
    let mut source = Source::new(
        "wis2",
        format!("{ROOT}data/{center}/data/core/weather/prediction/{key}"),
    )
    .format(format);
    if matches!(q.model.as_str(), "wrf-cyprus" | "wipps-it") {
        source.expected_run = Some(q.run);
    }
    source.single_message = q.model == "ukmo-wis";
    Ok(vec![source])
}
