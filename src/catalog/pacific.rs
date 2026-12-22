//! Run-specific NetCDF Subset Service requests for Pacific Island forecasts.
use super::*;
use crate::Location;

const ROOT: &str = "https://pae-paha.pacioos.hawaii.edu/thredds";
const DOCS: &str = "https://pae-paha.pacioos.hawaii.edu/thredds/catalog.html";
const NCEP: List = &[
    "tmp2m", "prmslmsl", "tmpsfc", "pratesfc", "dswrfsfc", "dlwrfsfc", "uswrfsfc", "ulwrfsfc",
    "rh2m", "ugrd10m", "vgrd10m",
];
const WRF: List = &[
    "Tair",
    "Pair",
    "Uwind",
    "Vwind",
    "Qair",
    "rain",
    "swrad",
    "lwrad_down",
];
const WW3: List = &[
    "Thgt", "Tper", "Tdir", "shgt", "sper", "sdir", "whgt", "wper", "wdir",
];
const SWAN: List = &["shgt", "mper", "mdir", "pper", "pdir"];
const ROMS: List = &["zeta", "u", "v", "temp", "salt"];
const ROMS_TURBID: List = &["zeta", "u", "v", "temp", "salt", "turbidity"];
const DEPTHS: &[f64] = &[
    0.25, 1.0, 2.0, 5.0, 10.0, 20.0, 30.0, 50.0, 75.0, 100.0, 125.0, 150.0, 200.0, 250.0, 300.0,
    400.0, 500.0, 600.0, 700.0, 800.0, 900.0, 1000.0, 1100.0, 1200.0, 1300.0, 1400.0, 1500.0,
    1750.0, 2000.0, 2500.0, 3000.0, 3500.0, 4000.0, 4500.0, 5000.0, 5500.0,
];

struct Domain {
    id: &'static str,
    key: &'static str,
    name: &'static str,
    fields: List,
    // Native longitudes can be negative or cross the antimeridian.
    bounds: [f64; 4],
    leads: [u16; 3],
    depths: usize,
    // Pad small requests by at least two cells. Zero denotes a curvilinear grid.
    padding: f64,
}

const DOMAINS: &[Domain] = &[
    Domain {
        id: "ncep-pac",
        key: "ncep_pac",
        name: "NCEP Pacific Atmospheric Model",
        fields: NCEP,
        bounds: [120.0, -40.0, 280.0, 40.0],
        leads: [15, 207, 3],
        depths: 0,
        padding: 1.0,
    },
    Domain {
        id: "wrf-hi",
        key: "wrf_hi",
        name: "WRF Hawaii Regional Atmospheric Model",
        fields: WRF,
        bounds: [-164.47, 16.755, -151.75, 24.29],
        leads: [6, 168, 1],
        depths: 0,
        padding: 0.3,
    },
    Domain {
        id: "wrf-maui-oahu",
        key: "wrf_mo",
        name: "WRF Maui-Oahu Regional Atmospheric Model",
        fields: WRF,
        bounds: [-159.12, 20.2, -155.64, 21.892],
        leads: [6, 168, 1],
        depths: 0,
        padding: 0.12,
    },
    Domain {
        id: "wrf-oahu",
        key: "wrf_oa",
        name: "WRF Oahu Regional Atmospheric Model",
        fields: WRF,
        bounds: [-158.575, 21.06, -157.45, 21.915],
        leads: [6, 72, 1],
        depths: 0,
        padding: 0.12,
    },
    Domain {
        id: "wrf-cnmi",
        key: "wrf_cnmi",
        name: "WRF CNMI Regional Atmospheric Model",
        fields: WRF,
        bounds: [115.9337, 9.968155, 149.0728, 27.00456],
        leads: [6, 144, 1],
        depths: 0,
        padding: 0.3,
    },
    Domain {
        id: "wrf-guam",
        key: "wrf_guam",
        name: "WRF Guam Regional Atmospheric Model",
        fields: WRF,
        bounds: [142.9017, 11.93188, 147.0725, 15.9786],
        leads: [6, 144, 1],
        depths: 0,
        padding: 0.12,
    },
    Domain {
        id: "wrf-samoa",
        key: "wrf_samoa",
        name: "WRF Samoa Regional Atmospheric Model",
        fields: WRF,
        bounds: [-174.0714, -16.07504, -168.6818, -11.94626],
        leads: [6, 168, 1],
        depths: 0,
        padding: 0.12,
    },
    Domain {
        id: "ww3-pacioos",
        key: "ww3_global",
        name: "WaveWatch III Global Wave Model",
        fields: WW3,
        bounds: [0.0, -77.5, 359.5, 77.5],
        leads: [6, 186, 1],
        depths: 0,
        padding: 1.0,
    },
    Domain {
        id: "ww3-nwhi",
        key: "ww3_nwhi",
        name: "WaveWatch III Northwestern Hawaiian Islands Regional Wave Model",
        fields: WW3,
        bounds: [190.0, 22.0, 198.5, 27.0],
        leads: [6, 186, 1],
        depths: 0,
        padding: 0.12,
    },
    Domain {
        id: "ww3-hawaii",
        key: "ww3_hawaii",
        name: "WaveWatch III Hawaii Regional Wave Model",
        fields: WW3,
        bounds: [199.0, 18.0, 206.0, 23.0],
        leads: [6, 186, 1],
        depths: 0,
        padding: 0.12,
    },
    Domain {
        id: "swan-kauai",
        key: "swan_kauai",
        name: "SWAN Kauai Regional Wave Model",
        fields: SWAN,
        bounds: [199.65, 21.7, 200.79999, 22.35],
        leads: [6, 186, 1],
        depths: 0,
        padding: 0.02,
    },
    Domain {
        id: "swan-oahu",
        key: "swan_oahu",
        name: "SWAN Oahu Regional Wave Model",
        fields: SWAN,
        bounds: [201.65, 21.2, 202.4, 21.75],
        leads: [6, 186, 1],
        depths: 0,
        padding: 0.02,
    },
    Domain {
        id: "swan-maui",
        key: "swan_maui",
        name: "SWAN Maui Regional Wave Model",
        fields: SWAN,
        bounds: [202.6, 20.4, 204.1, 21.3],
        leads: [6, 186, 1],
        depths: 0,
        padding: 0.02,
    },
    Domain {
        id: "swan-big-island",
        key: "swan_bigi",
        name: "SWAN Big Island Regional Wave Model",
        fields: SWAN,
        bounds: [203.8, 18.85, 205.3, 20.35],
        leads: [6, 186, 1],
        depths: 0,
        padding: 0.02,
    },
    Domain {
        id: "ww3-mariana",
        key: "ww3_mariana",
        name: "WaveWatch III Mariana Regional Wave Model",
        fields: WW3,
        bounds: [143.5, 12.25, 146.5, 15.75],
        leads: [6, 186, 1],
        depths: 0,
        padding: 0.12,
    },
    Domain {
        id: "swan-saipan",
        key: "swan_saipan",
        name: "SWAN Saipan Regional Wave Model",
        fields: SWAN,
        bounds: [144.8, 14.5, 146.087, 15.391],
        leads: [6, 186, 1],
        depths: 0,
        padding: 0.02,
    },
    Domain {
        id: "swan-rota",
        key: "swan_rota",
        name: "SWAN Rota Regional Wave Model",
        fields: SWAN,
        bounds: [144.7, 13.8, 145.5, 14.3],
        leads: [6, 186, 1],
        depths: 0,
        padding: 0.02,
    },
    Domain {
        id: "swan-guam",
        key: "swan_guam",
        name: "SWAN Guam Regional Wave Model",
        fields: SWAN,
        bounds: [144.5, 13.15, 145.05, 13.75],
        leads: [6, 186, 1],
        depths: 0,
        padding: 0.02,
    },
    Domain {
        id: "swan-apra",
        key: "swan_apra",
        name: "SWAN Apra Harbor Regional Wave Model",
        fields: SWAN,
        bounds: [144.61, 13.41, 144.69, 13.48],
        leads: [6, 186, 1],
        depths: 0,
        padding: 0.002,
    },
    Domain {
        id: "ww3-samoa",
        key: "ww3_samoa",
        name: "WaveWatch III Samoa Regional Wave Model",
        fields: WW3,
        bounds: [186.0, -15.0, 191.0, -13.0],
        leads: [6, 186, 1],
        depths: 0,
        padding: 0.12,
    },
    Domain {
        id: "swan-tutuila",
        key: "swan_tutuila",
        name: "SWAN Tutuila Regional Wave Model",
        fields: SWAN,
        bounds: [189.0, -14.4, 189.6, -14.15],
        leads: [6, 185, 1],
        depths: 0,
        padding: 0.02,
    },
    Domain {
        id: "swan-manua",
        key: "swan_manua",
        name: "SWAN Manua Regional Wave Model",
        fields: SWAN,
        bounds: [190.25, -14.35, 190.65, -14.05],
        leads: [6, 186, 1],
        depths: 0,
        padding: 0.02,
    },
    Domain {
        id: "roms-hi",
        key: "roms_hiig",
        name: "ROMS Hawaii Regional Ocean Model",
        fields: ROMS,
        bounds: [-163.8307, 17.018433, -152.5193, 23.98239],
        leads: [0, 168, 3],
        depths: 36,
        padding: 0.12,
    },
    Domain {
        id: "roms-oahu",
        key: "roms_hiog",
        name: "ROMS Oahu Regional Ocean Model",
        fields: ROMS,
        bounds: [-158.385, 20.7882, -157.227, 21.566],
        leads: [0, 168, 3],
        depths: 31,
        padding: 0.0,
    },
    Domain {
        id: "roms-south-shore",
        key: "roms_hiomsg",
        name: "ROMS Oahu South Shore Regional Ocean Model",
        fields: ROMS_TURBID,
        bounds: [-158.12178, 21.231937, -157.79033, 21.323555],
        leads: [0, 72, 3],
        depths: 20,
        padding: 0.02,
    },
    Domain {
        id: "roms-waikiki",
        key: "roms_hiomsag",
        name: "ROMS Waikiki Regional Ocean Model",
        fields: ROMS_TURBID,
        bounds: [-157.921, 21.2411, -157.809, 21.3417],
        leads: [0, 72, 1],
        depths: 14,
        padding: 0.0,
    },
    Domain {
        id: "roms-kaneohe",
        key: "roms_hioekg",
        name: "ROMS Kaneohe Regional Ocean Model",
        fields: ROMS,
        bounds: [-158.02, 21.3431, -157.6207, 21.7166],
        leads: [0, 72, 1],
        depths: 18,
        padding: 0.0,
    },
    Domain {
        id: "roms-guam",
        key: "roms_marig",
        name: "ROMS Guam Regional Ocean Model",
        fields: ROMS,
        bounds: [142.91875, 11.937391, 146.97229, 15.975384],
        leads: [0, 144, 3],
        depths: 36,
        padding: 0.12,
    },
    Domain {
        id: "roms-samoa",
        key: "roms_samoa",
        name: "ROMS Samoa Regional Ocean Model",
        fields: ROMS,
        bounds: [-174.0, -15.5, -168.80878, -12.498546],
        leads: [0, 168, 3],
        depths: 36,
        padding: 0.12,
    },
    Domain {
        id: "roms-wpac",
        key: "roms_wpac",
        name: "ROMS Western North Pacific Regional Ocean Model",
        fields: ROMS,
        bounds: [116.09919, 1.9499134, 148.90125, 26.943897],
        leads: [0, 168, 3],
        depths: 36,
        padding: 0.3,
    },
];

pub(super) fn models() -> Vec<Model> {
    DOMAINS.iter().map(|d| {
        let [first,last,step]=d.leads;
        let m=Model::new(d.id,d.name,"PacIOOS",DOCS,d.fields,resolve)
            .cycles(&[0]).first(first).lead(last,step);
        if d.depths>0 {
            m.options(&["region","level"]).note("One field per run and lead. Optional --level in metres below sea level for 3-D fields. Short retention.")
        } else {
            m.options(&["region"]).note("One field per run and lead. Use --region west_south_east_north or full. Short retention.")
        }
    }).collect()
}

fn domain(id: &str) -> Option<&'static Domain> {
    DOMAINS.iter().find(|d| d.id == id)
}

impl Domain {
    fn x(&self, lon: f64) -> f64 {
        if self.bounds[0] < 0. {
            (lon + 180.).rem_euclid(360.) - 180.
        } else {
            lon.rem_euclid(360.)
        }
    }
    fn contains(&self, lat: f64, lon: f64) -> bool {
        let [w, s, e, n] = self.bounds;
        let x = self.x(lon);
        (s..=n).contains(&lat) && (self.key == "ww3_global" || (w - 1e-9..=e + 1e-9).contains(&x))
    }
}

#[cfg(feature = "grid")]
pub(crate) fn covers(id: &str, lat: f64, lon: f64) -> Option<bool> {
    domain(id).map(|d| d.contains(lat, lon))
}

// Quantize the corners, so the request does not send exact site positions.
// Curved grids and points spanning the global seam need the original grid.
pub(super) fn region(id: &str, sites: &[Location]) -> Result<Option<String>> {
    let Some(d) = domain(id) else { return Ok(None) };
    let [west, south, east, north] = d.bounds;
    let (mut w, mut s, mut e, mut n) = (east, north, west, south);
    for loc in sites {
        let y = loc.latitude;
        let x = d.x(loc.longitude);
        ensure!(
            d.contains(y, x),
            "location {:?} is outside the {id} envelope",
            loc.id
        );
        w = w.min(x);
        s = s.min(y);
        e = e.max(x);
        n = n.max(y);
    }
    let pad = d.padding;
    if pad == 0. || (d.key == "ww3_global" && (w < pad || e > east - pad || e - w > 180.)) {
        return Ok(Some("full".into()));
    }
    let lower = |x: f64, limit: f64| ((x / pad).floor() * pad - pad).max(limit);
    let upper = |x: f64, limit: f64| ((x / pad).ceil() * pad + pad).min(limit);
    Ok(Some(format!(
        "{:.7}_{:.7}_{:.7}_{:.7}",
        lower(w, west),
        lower(s, south),
        upper(e, east),
        upper(n, north)
    )))
}

fn resolve(q: &Query) -> Result<Vec<Source>> {
    let d = domain(&q.model).context("unknown PacIOOS domain")?;
    let fmt = "%Y-%m-%dT%H:%M:%SZ";
    let valid = q.valid_time()?.format(fmt).to_string();
    let run = q.run.format(fmt);
    let name = d.name.replace(' ', "_");
    let mut url = format!(
        "{ROOT}/ncss/grid/{}/runs/{name}_RUN_{run}?var={}&time_start={valid}&time_end={valid}",
        d.key, q.product
    );
    if !q.level.is_empty() {
        ensure!(
            d.depths > 0 && q.product != "zeta",
            "{} has no depth axis",
            q.product
        );
        let depth = q.level.parse::<f64>()?;
        let choices = &DEPTHS[..d.depths];
        ensure!(
            choices.contains(&depth),
            "choose a supported depth in metres from {choices:?}"
        );
        url.push_str(&format!("&vertCoord={depth}"));
    }
    if !q.region.is_empty() && q.region != "full" {
        let coords = q
            .region
            .split('_')
            .map(str::parse::<f64>)
            .collect::<Result<Vec<_>, _>>()?;
        let &[w, s, e, n] = coords.as_slice() else {
            bail!("PacIOOS region must be west_south_east_north")
        };
        ensure!(
            (-180.0..=360.).contains(&w) && (-180.0..=360.).contains(&e),
            "invalid longitude"
        );
        let (w, e) = (d.x(w), d.x(e));
        ensure!(
            s < n && w < e && d.contains(s, w) && d.contains(n, e),
            "invalid or out-of-bounds {} region",
            d.id
        );
        url.push_str(&format!("&west={w}&south={s}&east={e}&north={n}"));
    }
    url.push_str("&accept=netcdf");
    let mut src = Source::new("pacioos", url).format(Format::Netcdf);
    src.generated = true;
    Ok(vec![src])
}
