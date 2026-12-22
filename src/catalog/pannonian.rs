//! Single-field HungaroMet files and ARSO model archives.
use super::*;

pub(crate) const HU: &str = "https://odp.met.hu/weather/nwp/";
pub(crate) const SI: &str = "https://meteo.arso.gov.si/uploads/probase/www/";
const SLOVENIA: &str =
    "https://meteo.arso.gov.si/uploads/meteo/help/sl/NumericniRezultatiGRIB.html";

const WRF: List = &[
    "T2",
    "CLOUD_BASE",
    "CLOUD_HIGH",
    "CLOUD_LOW",
    "CLOUD_MID",
    "CLOUD_TOTAL",
    "Geopot_p1000",
    "Geopot_p500",
    "Geopot_p700",
    "Geopot_p850",
    "PBLH",
    "PSEALVLC",
    "RAIN_TOT",
    "RelHum_p1000",
    "RelHum_p500",
    "RelHum_p700",
    "RelHum_p850",
    "SNOWH",
    "SWDOWN",
    "T_p1000",
    "T_p500",
    "T_p700",
    "T_p850",
    "T_pbl_h100",
    "U10",
    "V10",
    "WGUST",
    "maxLogz",
    "u_p1000",
    "u_p500",
    "u_p700",
    "u_p850",
    "v_p1000",
    "v_p500",
    "v_p700",
    "v_p850",
];
const AROME: List = &[
    "T2",
    "CCL",
    "Cape",
    "CloudTot",
    "DT",
    "Geopot_p1000",
    "Geopot_p500",
    "Geopot_p700",
    "Geopot_p850",
    "InstPrec",
    "PSurf",
    "PrecTot",
    "RelHum2",
    "RelHum_p1000",
    "RelHum_p500",
    "RelHum_p700",
    "RelHum_p850",
    "RelHum_pbl_h100",
    "SWRadSurf",
    "SnowM",
    "SnowTot",
    "Snowd",
    "SurfRain",
    "T_p1000",
    "T_p500",
    "T_p700",
    "T_p850",
    "T_pbl_h100",
    "Tmax2",
    "Tmin2",
    "Tsurf",
    "U10",
    "V10",
    "Wgust",
    "lsmask",
    "mslpres",
    "pblh",
    "surfgeo",
    "u_p1000",
    "u_p500",
    "u_p700",
    "u_p850",
    "u_pbl_h100",
    "v_p1000",
    "v_p500",
    "v_p700",
    "v_p850",
    "v_pbl_h100",
];
const MEANDER: List = &[
    "T2",
    "PSEALEVEL",
    "PSFC",
    "U10",
    "V10",
    "Visibility",
    "WGUST",
    "cloudines",
    "maxRadSig",
    "presWeather",
    "simpleWeather",
    "sumPrec_01hour",
    "sumRadPrec",
];
const FOCUS: List = &[
    "T2",
    "CL",
    "CL12h",
    "CL24h",
    "CL6h",
    "GFE_CsapVE",
    "GFE_CsapVF",
    "GFE_CsapVH",
    "GFE_CsapVHe",
    "GFE_CsapVO",
    "LSM",
    "OROG",
    "Prec",
    "Prec12h",
    "Prec24h",
    "Prec6h",
    "PrecProb",
    "PrecProb20",
    "PrecProb5",
    "Pres",
    "RHU2",
    "RadGlobal",
    "Snowdrift",
    "Snowdrift12h",
    "Snowdrift24h",
    "Snowdrift6h",
    "TMax2",
    "TMin2",
    "Tmax6h",
    "Tmin6h",
    "WDir10",
    "WDir12h",
    "WDir24h",
    "WDir6h",
    "WGust",
    "WGust12h",
    "WGust24h",
    "WGust6h",
    "WGustMin24h",
    "WSpeed10",
    "WSpeed12h",
    "WSpeed24h",
    "WSpeed6h",
    "WSpeedMax24h",
    "WSpeedMin24h",
    "newCloudyWT",
    "newCloudyWT12h",
    "newCloudyWT24h",
    "newCloudyWT6h",
    "newPtypeWT",
    "newPtypeWT12h",
    "newPtypeWT24h",
    "newPtypeWT6h",
    "weather",
    "weather12h",
    "weather24h",
    "weather6h",
];
const CHIMERE: List = &["NO2", "O3", "PM10", "PM25", "SO2"];

pub(super) fn models() -> Vec<Model> {
    let hu = |id, name, products: List| Model::new(id, name, "HungaroMet", HU, products, resolve);
    let mut inca = Model::new(
        "inca-si", "INCA Slovenia nowcasts", "ARSO", SLOVENIA, &["hourly", "30min"], resolve,
    )
        .cycles(&[])
            .lead(0, 1)
        .note("Hourly temperature and wind or half-hourly precipitation and clear sky guidance. All leads in one GRIB1 member.");
    inca.cycle_minutes = 30;
    vec![
        hu("arome-hu", "AROME Hungary", AROME).lead(48, 1)
            .note("Hourly NetCDF fields. lsmask and surfgeo are available only at f000."),
        hu("wrf-hu", "WRF Hungary", WRF).lead(36, 1)
            .note("One field and lead per ZIP. Use nc for a direct point read."),
        hu("focus-hu", "FOCUS Hungary", FOCUS).cycles(&[0]).lead(168, 1)
            .note("Hourly to 36 h, every 3 h to 72 h, then every 6 h to 168 h."),
        hu("meander", "MEANDER Hungary nowcasts", MEANDER).cycles(&[])
            .lead(2, 1).options(&["level"])
            .note("Hourly runs through 2 hours. Add -l 15, 30 or 45 for a fractional forecast hour."),
        hu("chimere-hu", "CHIMERE Hungary air quality", CHIMERE).cycles(&[0]).lead(48, 1).options(&["region"])
            .note("Regions hun (national), bud (Budapest), mis (Miskolc), pec (Pécs). Points select a shared city grid when possible."),
        Model::new("aladin-si", "ALADIN Slovenia", "ARSO", SLOVENIA, &["surface"], resolve)
            .lead(72, 1)
            .note("Hourly GRIB1 members in a ZIP. Select a lead with -f and a field with --message."),
        inca,
    ]
}

impl Model {
    /// An ACCESS file is named for the field it contains. Let explicit
    /// filenames win, e.g. when reading a coordinate instead of a data field.
    pub fn netcdf_variable<'a>(&self, product: &str, variable: &'a str, field: &'a str) -> &'a str {
        if !variable.is_empty()
            || self.provider != "Bureau of Meteorology"
            || !self.id.starts_with("access-")
        {
            return variable;
        }
        let product = if product.is_empty() {
            self.products[0]
        } else {
            product
        };
        if self.variables(product).contains(&field) {
            field
        } else {
            variable
        }
    }

    /// Return (product, variable) for a requested NetCDF field. Single-field
    /// products may encode the pressure or height only in the filename.
    pub fn netcdf_field<'a>(&self, product: &'a str, field: &'a str) -> (&'a str, &'a str) {
        if self.provider == "PacIOOS" && product.is_empty() && self.products.contains(&field) {
            return (field, field);
        }
        if self.provider != "HungaroMet"
            || (!product.is_empty() && product != field)
            || !self.products.contains(&field)
        {
            return (product, field);
        }
        let variable = match field.rsplit_once('_') {
            Some((name, "p1000" | "p850" | "p700" | "p500" | "h100")) => name,
            _ => field,
        };
        (field, variable)
    }
}

pub(super) fn minute(level: &str) -> Result<u8> {
    match level {
        "" | "0" | "00" => Ok(0),
        "15" => Ok(15),
        "30" => Ok(30),
        "45" => Ok(45),
        _ => bail!("MEANDER minute offset must be 00, 15, 30 or 45"),
    }
}

fn resolve(q: &Query) -> Result<Vec<Source>> {
    let h = q.hour;
    if q.model == "aladin-si" || q.model == "inca-si" {
        let stamp = q.run.format("%Y%m%d-%H%M");
        let (url, member) = if q.model == "aladin-si" {
            (
                format!("{SI}model/data/nwp_{stamp}.zip"),
                format!("nwp_{}_{h:04}.grb", q.run_id()),
            )
        } else {
            let extra = if q.product == "30min" { "_30min" } else { "" };
            (
                format!("{SI}nowcast/data/nowcast{extra}_{stamp}.zip"),
                format!("public_inca{extra}_{stamp}.grb"),
            )
        };
        let mut src = Source::new("arso", url).format(Format::ZipGrib);
        src.zip_member = Some(if q.model == "aladin-si" {
            ZipMember::Indexed(member)
        } else {
            ZipMember::Single(member)
        });
        return Ok(vec![src]);
    }
    let mut minutes = 0;
    let (folder, prefix) = match q.model.as_str() {
        "arome-hu" => {
            ensure!(
                h == 0 || !matches!(q.product.as_str(), "lsmask" | "surfgeo"),
                "{} requires f000",
                q.product
            );
            ("AROME".into(), "AROME".into())
        }
        "wrf-hu" => ("WRF".into(), "WRF".into()),
        "meander" => {
            minutes = minute(&q.level)?;
            ensure!(h < 2 || minutes == 0, "MEANDER ends at 02:00");
            ("MEANDER".into(), "MEANDER".into())
        }
        "focus-hu" => {
            let step = match h {
                0..=36 => 1,
                37..=72 => 3,
                _ => 6,
            };
            ensure!(
                h.is_multiple_of(step),
                "FOCUS requires a {step} hour interval at f{h:03}"
            );
            ("FOCUS".into(), "FOCUS".into())
        }
        "chimere-hu" => {
            let region = q.area(&["hun", "bud", "mis", "pec"])?.to_ascii_uppercase();
            (format!("CHIMERE/{region}"), format!("CHIMERE_{region}"))
        }
        _ => bail!("unknown Central European grid"),
    };
    let subdir = if prefix == "FOCUS" {
        String::new()
    } else {
        format!("{}/", q.cycle())
    };
    let member = format!(
        "{prefix}-{}-{}+{h:03}{minutes:02}.nc",
        q.product,
        q.run.format("%Y%m%d_%H%M")
    );
    let url = format!("{HU}{folder}/nc/{subdir}{member}.zip");
    let mut src = Source::new("hungaromet", url).format(Format::ZipNetcdf);
    src.zip_member = Some(ZipMember::Single(member));
    Ok(vec![src])
}

// Bounds of the centres in the provider's lonlat files, [west,south,east,north].
#[cfg(feature = "grid")]
pub(crate) fn bounds(id: &str) -> Option<[f64; 4]> {
    Some(match id {
        "arome-hu" => [14.3, 44.9, 24.3, 49.5],
        "wrf-hu" => [13.93832, 44.32531, 24.51385, 49.93735],
        "meander" => [15.7, 45.65122, 23.231, 48.8],
        "focus-hu" => [14.3, 44.9, 24.2, 49.5],
        "chimere-hu" => [14., 45., 25., 50.],
        "aladin-si" => [11.625, 44.642, 17.895, 47.407],
        _ => return None,
    })
}

pub(super) fn city(sites: &[crate::Location]) -> Option<&'static str> {
    [
        ("bud", [18.85, 47.3, 19.37, 47.66]),
        ("mis", [20.51, 48.02, 20.89, 48.185]),
        ("pec", [18.11, 46.01, 18.39, 46.19]),
    ]
    .into_iter()
    .find(|(_, [w, s, e, n])| {
        sites
            .iter()
            .all(|p| (*w..=*e).contains(&p.longitude) && (*s..=*n).contains(&p.latitude))
    })
    .map(|(region, _)| region)
}
