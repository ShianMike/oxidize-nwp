//! National forecast files with one variable and multiple steps per object.
use super::*;

pub(crate) const CHMI: &str = "https://opendata.chmi.cz/meteorology/weather/nwp_aladin/";
pub(crate) const FMI_SFC: &str =
    "https://fmi-opendata-rcrhirlam-surface-grib.s3.eu-west-1.amazonaws.com/";
pub(crate) const FMI_PL: &str =
    "https://fmi-opendata-rcrhirlam-pressure-grib.s3.eu-west-1.amazonaws.com/";
pub(crate) const SILAM: &str =
    "https://fmi-opendata-silam-surface-netcdf.s3.eu-west-1.amazonaws.com/";

const CZ: List = &[
    "CLPVEIND_MOD_XFU",
    "CLSDEW_P_TEMPER",
    "CLSHUMI_RELATIVE",
    "CLSMAXI_TEMPERAT",
    "CLSMINI_TEMPERAT",
    "CLSRAFAL_MOD_XFU",
    "CLSTEMPERATURE",
    "CLSTPRIM_W",
    "CLSWIND_DIREC",
    "CLSWIND_SPEED",
    "CLS_VISICLD",
    "CLS_VISIPRE",
    "MSLPRESSURE",
    "PRECIP_TYPE",
    "PRECIP_TYPESEV",
    "SUNSHINE_DUR",
    "SURFCAPE_POS_F00",
    "SURFDIAG_FLASH",
    "SURFGEOPOTENTIEL",
    "SURFNEBUL_BASSE",
    "SURFNEBUL_HAUTE",
    "SURFNEBUL_MOYENN",
    "SURFNEBUL_TOTALE",
    "SURFPREC_TOTAL",
    "SURFRAINFALL",
    "SURFRESERV_NEIGE",
    "SURFRF_LONG_DO",
    "SURFRF_SHORT_DO",
    "SURFSNOWFALL",
    "SURFTEMPERATURE",
    "SURF_RAYT_DIR",
];
const CENTRAL: List = &[
    "CLPVEIND_MOD_XFU",
    "CLSDEW_P_TEMPER",
    "CLSHUMI_RELATIVE",
    "CLSMAXI_TEMPERAT",
    "CLSMINI_TEMPERAT",
    "CLSTEMPERATURE",
    "CLSTPRIM_W",
    "CLSU_RAF_MOD_XFU",
    "CLSV_RAF_MOD_XFU",
    "CLSWIND_DIREC",
    "CLSWIND_SPEED",
    "CLS_VISICLD",
    "CLS_VISIPRE",
    "MAXSIM_REFLECTI",
    "MSLPRESSURE",
    "PRECIP_TYPE",
    "PRECIP_TYPESEV",
    "SUNSHINE_DUR",
    "SURFCAPE_POS_F00",
    "SURFCIEN_POS_F00",
    "SURFDIAG_FLASH",
    "SURFGEOPOTENTIEL",
    "SURFIND_TERREMER",
    "SURFNEBUL_BASSE",
    "SURFNEBUL_HAUTE",
    "SURFNEBUL_MOYENN",
    "SURFNEBUL_TOTALE",
    "SURFPREC_TOTAL",
    "SURFRAINFALL",
    "SURFRESERV_NEIGE",
    "SURFRF_LONG_DO",
    "SURFRF_SHORT_DO",
    "SURFSNOWFALL",
    "SURFTEMPERATURE",
    "SURF_RAYT_DIR",
];
const PRESSURE: List = &[
    "GEOPOTENTI",
    "HUMI_RELAT",
    "TEMPERATUR",
    "THETA_P_W",
    "VITESSE_VE",
    "WIND_U_COM",
    "WIND_V_COM",
];
pub const LEVELS_HPA: &[u16] = &[
    1000, 950, 925, 850, 800, 700, 600, 500, 450, 400, 350, 300, 275, 250, 200, 150, 100,
];
const HIRLAM_SFC: List = &[
    "DewPoint",
    "GeopHeight",
    "HighCloudCover",
    "Humidity",
    "LowCloudCover",
    "MaximumWind",
    "MediumCloudCover",
    "Precipitation1h",
    "PrecipitationAmount",
    "Pressure",
    "RadiationGlobalAccumulation",
    "RadiationLWAccumulation",
    "RadiationNetSurfaceLWAccumulation",
    "RadiationNetSurfaceSWAccumulation",
    "Temperature",
    "TotalCloudCover",
    "WindGust",
    "WindUMS",
    "WindVMS",
];
const HIRLAM_PL: List = &[
    "DewPoint",
    "GeopHeight",
    "Humidity",
    "Temperature",
    "VelocityPotential",
    "WindUMS",
    "WindVMS",
];
const POLLUTANTS: List = &["CO", "NO2", "NO", "O3", "PM10", "PM25", "SO2", "airdens"];

pub(super) fn models() -> Vec<Model> {
    vec![
        Model::new("aladin-cz","ALADIN Czechia 1 km","CHMI",CHMI,&["surface"],aladin)
            .aliases(&["chmi-aladin-cz","aladin-cz-1km"]).lead(0,1).options(&["variable"])
            .note("All steps per bzip2 file. Default CLSTEMPERATURE. Use grib --message 1 for the first step."),
        Model::new("aladin","ALADIN Central Europe 2.3 km","CHMI",CHMI,&["surface","pressure"],aladin)
            .aliases(&["chmi-aladin","aladin-lambert"]).lead(0,1).options(&["variable","level"])
            .note("All steps per bzip2 file. Defaults CLSTEMPERATURE for surface and TEMPERATUR at 850 hPa for pressure."),
        Model::new("hirlam","HIRLAM 7.4","FMI","https://registry.opendata.aws/hirlam/",&["surface","pressure"],hirlam)
            .aliases(&["hirlam74","fmi-hirlam"]).lead(0,1).options(&["variable"]).archived()
            .note("April 2017 to November 2022. Try 2021010100. One multi-step GRIB2 per variable, default Temperature."),
        Model::new("silam","SILAM global atmospheric composition","FMI","https://registry.opendata.aws/silam/",&["global"],silam)
            .aliases(&["fmi-silam"]).cycles(&[0]).lead(96,24).options(&["variable"])
            .note("Daily NetCDF bundles. Select the start of the forecast day with -f 0, 24, 48, 72 or 96. Default O3."),
    ]
}

impl Model {
    /// Exact provider variable codes where a complete list is available.
    /// An empty list means the provider does not have a built-in list.
    pub fn variables(&self, product: &str) -> List {
        match (self.id, product) {
            (
                "nmme-ccsm4" | "nmme-cancm3" | "nmme-cancm4" | "nmme-geos5" | "nmme-cfsv2"
                | "nmme-gemnemo",
                _,
            ) => super::nmme::variables(self.id),
            (id, p) if self.provider == "NOAA CPC" => super::cpc::variables(id, p),
            ("navgem-godae", p) => super::godae::variables(p),
            ("ndfd", p) => super::ndfd::variables(p),
            ("ifs-gdex", p) => super::gdex::variables(p),
            ("aladin-cz", "surface") => CZ,
            ("aladin", "surface") => CENTRAL,
            ("aladin", "pressure") => PRESSURE,
            ("hirlam", "surface") => HIRLAM_SFC,
            ("hirlam", "pressure") => HIRLAM_PL,
            ("silam", "global") => POLLUTANTS,
            ("fmi-harmonie" | "fmi-nemo" | "fmi-wam", "grib2" | "netcdf") => {
                finland::variables(self.id, product)
            }
            ("ukmo-wis", p) => wis::variables(p),
            ("cfs-time", "daily") => america::TIME_FIELDS,
            ("glmp-fields" | "ccpa", _) => guidance::variables(self.id, product),
            (id, p) if self.provider == "Bureau of Meteorology" && id.starts_with("access-") => {
                access::variables(id, p)
            }
            (id, p) if barra::grid(id).is_some() => barra::variables(id, p),
            _ => {
                custom::variables(self.id).unwrap_or_else(|| australia::variables(self.id, product))
            }
        }
    }
    pub fn pressure_levels(&self, product: &str) -> &'static [u16] {
        if self.id == "aladin" && product == "pressure" {
            LEVELS_HPA
        } else {
            &[]
        }
    }
}

pub(super) fn code(q: &Query, default: &str) -> Result<&'static str> {
    let name = if q.variable.is_empty() {
        default
    } else {
        q.variable.as_str()
    };
    model(&q.model)?
        .variables(&q.product)
        .iter()
        .copied()
        .find(|key| name.eq_ignore_ascii_case(key))
        .with_context(|| {
            format!(
                "unknown variable {name:?} for {} {}, see 'oxinwp show {}'",
                q.model, q.product, q.model
            )
        })
}

fn aladin(q: &Query) -> Result<Vec<Source>> {
    let (folder, stub) = if q.model == "aladin-cz" {
        ("CZ_1km", "ALADCZ1K")
    } else {
        ("Lambert_2.3km", "ALADLAMB")
    };
    let variable = if q.product == "pressure" {
        let pressure = if q.level.is_empty() {
            850
        } else {
            q.level.parse::<u16>().context("expected pressure in hPa")?
        };
        ensure!(
            LEVELS_HPA.contains(&pressure),
            "unsupported ALADIN pressure, see 'oxinwp show aladin'"
        );
        // The pressure prefix reserves five digits in pascals and wraps at 1000 hPa.
        format!(
            "P{:05}{}",
            u32::from(pressure) * 100 % 100000,
            code(q, "TEMPERATUR")?
        )
    } else {
        ensure!(q.level.is_empty(), "use -p pressure with --level");
        code(q, "CLSTEMPERATURE")?.into()
    };
    let run = q.run.format("%Y%m%d%H");
    Ok(vec![
        Source::new(
            "chmi",
            format!(
                "{CHMI}{folder}/{}/{stub}4opendata_{run}_{variable}.grb.bz2",
                q.cycle()
            ),
        )
        .format(Format::Bzip2),
    ])
}

fn hirlam(q: &Query) -> Result<Vec<Source>> {
    let stamp = q.run.format("%Y%m%d%H").to_string();
    ensure!(
        ("2017040706"..="2022110100").contains(&stamp.as_str()),
        "HIRLAM archive spans 2017040706 to 2022110100 UTC"
    );
    let root = if q.product == "surface" {
        FMI_SFC
    } else {
        FMI_PL
    };
    let var = code(q, "Temperature")?;
    Ok(vec![Source::new(
        "fmi",
        format!(
            "{root}{}/numerical-hirlam74-forecast-{var}-{}.grb2",
            q.run.format("%Y/%m/%d/%H"),
            q.run.format("%Y%m%dT%H0000Z")
        ),
    )])
}

fn silam(q: &Query) -> Result<Vec<Source>> {
    let d = q.date();
    let var = code(q, "O3")?;
    Ok(vec![
        Source::new(
            "fmi",
            format!(
                "{SILAM}global/{d}/silam_glob_v6_1_{d}_{var}_d{}.nc",
                q.hour / 24
            ),
        )
        .format(Format::Netcdf),
    ])
}
