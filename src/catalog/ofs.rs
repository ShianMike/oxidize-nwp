//! NOAA NOS operational forecast systems. AWS includes regular grids, while
//! the operational NOMADS tree also publishes meteorological forcing.
use super::*;

const DOCS: &str = "https://tidesandcurrents.noaa.gov/ofs/ofs_faq.html";
pub(crate) const AWS: &str = "https://noaa-nos-ofs-pds.s3.amazonaws.com/";
const NOMADS: &str = "https://nomads.ncep.noaa.gov/pub/data/nccf/com/nosofs/prod";
const OFFSET: &[u32] = &[3, 9, 15, 21];
const BUNDLES: &[u32] = &[5, 11, 17, 23];

/// Outer cell centres in the NOAA regulargrid products. The native fields
/// use other grids. These bounds do not describe the water mask.
#[cfg(any(feature = "netcdf", feature = "grid"))]
pub(crate) struct Regular {
    pub id: &'static str,
    pub ny: u64,
    pub nx: u64,
    pub south: f64,
    pub west: f64,
    pub step: f64,
}

#[cfg(any(feature = "netcdf", feature = "grid"))]
const fn regular(id: &'static str, ny: u64, nx: u64, south: f64, west: f64, step: f64) -> Regular {
    Regular {
        id,
        ny,
        nx,
        south,
        west,
        step,
    }
}

// Check the first 2 x 2 and opposite corner with nc --field Latitude
// and Longitude. Layouts sampled from the 2026-12-19 files.
#[cfg(any(feature = "netcdf", feature = "grid"))]
pub(crate) const GRIDS: &[Regular] = &[
    regular("cbofs", 693, 509, 36.17, -77.34, 0.005),
    regular("ciofs", 973, 1461, 56.68, -156.22, 0.005),
    regular("dbofs", 487, 529, 37.79, -75.89, 0.005),
    regular("tbofs", 393, 329, 27.06, -83.19, 0.0025),
    regular("leofs", 313, 933, 41.36, -83.50, 0.005),
    regular("lmhofs", 478, 837, 41.60, -88.06, 0.01),
    regular("loofs", 217, 757, 43.16, -79.82, 0.005),
    regular("lsofs", 529, 1555, 46.39, -92.11, 0.005),
    regular("sfbofs", 329, 553, 37.41, -123.04, 0.0025),
    regular("sscofs", 1553, 1519, 44.37, -129.53, 0.005),
    regular("gomofs", 737, 1066, 38.52, -71.89, 0.01),
    regular("ngofs2", 904, 1217, 21.77, -97.88, 0.01),
    regular("wcofs", 935, 833, 18.42, -145.38, 0.04),
];

#[cfg(feature = "grid")]
impl Regular {
    pub(crate) fn contains(&self, lat: f64, lon: f64) -> bool {
        (self.south..=self.south + self.step * (self.ny - 1) as f64 + 1e-9).contains(&lat)
            && (self.west..=self.west + self.step * (self.nx - 1) as f64 + 1e-9).contains(&lon)
    }
}
const BASIC: List = &[
    "fields",
    "regulargrid",
    "stations.forecast",
    "stations.nowcast",
    "met.forecast",
    "met.nowcast",
];
const SURFACE: List = &[
    "fields",
    "regulargrid",
    "2ds",
    "stations.forecast",
    "stations.nowcast",
    "met.forecast",
    "met.nowcast",
];
const LAKES: List = &[
    "fields",
    "regulargrid",
    "stations.forecast",
    "stations.nowcast",
    "met.forecast",
    "met.nowcast",
    "hflux.forecast",
    "hflux.nowcast",
];
const BUNDLE: List = &[
    "fields.forecast",
    "fields.nowcast",
    "stations.forecast",
    "stations.nowcast",
];

pub(super) fn models() -> Vec<Model> {
    let entry = |id, name, products, h| {
        Model::new(id,name,"NOAA",DOCS,products,resolve).lead(h,1)
        .note("NetCDF. Use lead 0 for run bundles. Meteorological forcing and heat flux use the shorter NOMADS retention.")
    };
    let surface = |id, name, h| {
        entry(id,name,SURFACE,h)
        .note("Fields and regulargrid every 3 hours, 2ds hourly. Lead 0 for bundled stations or forcing.")
    };
    vec![
        entry("cbofs", "Chesapeake Bay OFS", BASIC, 48),
        entry("ciofs", "Cook Inlet OFS", BASIC, 48),
        entry("dbofs", "Delaware Bay OFS", BASIC, 48),
        entry("tbofs", "Tampa Bay OFS", BASIC, 48),
        entry("leofs", "Lake Erie OFS", LAKES, 120),
        entry("lmhofs", "Lake Michigan and Huron OFS", LAKES, 120),
        entry("loofs", "Lake Ontario OFS", LAKES, 120),
        entry("lsofs", "Lake Superior OFS", LAKES, 120),
        entry("sfbofs", "San Francisco Bay OFS", BASIC, 48).cycles(OFFSET),
        entry("sscofs", "Salish Sea and Columbia River OFS", BASIC, 72).cycles(OFFSET),
        surface("gomofs", "Gulf of Maine OFS", 72),
        surface("ngofs2", "Northern Gulf OFS", 48).cycles(OFFSET),
        surface("wcofs", "West Coast OFS", 72).cycles(&[3]),
        entry("nyofs", "New York and New Jersey OFS", BUNDLE, 0)
            .cycles(BUNDLES)
            .options(&["region"])
            .note("NetCDF bundles. Use --region fg for the fine grid."),
        entry("sjrofs", "St. Johns River OFS", BUNDLE, 0)
            .cycles(BUNDLES)
            .note("NetCDF bundles."),
    ]
}

fn resolve(q: &Query) -> Result<Vec<Source>> {
    let (m, p, d, c, f) = (
        q.model.as_str(),
        q.product.as_str(),
        q.date(),
        q.cycle(),
        q.hour,
    );
    let suffix = match p {
        "fields" | "regulargrid" | "2ds" => {
            if matches!(m, "gomofs" | "wcofs" | "ngofs2") && p != "2ds" {
                ensure!(f.is_multiple_of(3), "{m} {p} uses three-hour intervals");
            }
            format!("{p}.f{f:03}")
        }
        _ => {
            ensure!(f == 0, "{p} bundles require lead 0");
            p.to_owned()
        }
    };
    let prefix = if m == "nyofs" && q.area(&["standard", "fg"])? == "fg" {
        "nyofs_fg"
    } else {
        m
    };
    let file = format!("{prefix}.t{c}z.{d}.{suffix}.nc");
    let mut sources = vec![];
    if !p.starts_with("met.") && !p.starts_with("hflux.") {
        let date = q.run.format("%Y/%m/%d");
        sources.push(
            Source::new("aws", format!("{AWS}{m}/netcdf/{date}/{file}")).format(Format::Netcdf),
        );
    }
    if !matches!(m, "nyofs" | "sjrofs") && p != "regulargrid" {
        sources
            .push(Source::new("nomads", format!("{NOMADS}/{m}.{d}/{file}")).format(Format::Netcdf));
    }
    Ok(sources)
}
