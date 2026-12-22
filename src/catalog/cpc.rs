//! Monthly North American Multi-Model Ensemble files at NOAA CPC.
//! The provider uses the eighth of the issue month at 00 UTC as the directory
//! key. Individual forecasts inside a file have separate target coordinates.
use super::*;
use chrono::Datelike;

pub(crate) const ROOT: &str = "https://ftp.cpc.ncep.noaa.gov/NMME/";
const PAGE: &str = "https://www.cpc.ncep.noaa.gov/products/NMME/";
const BASE: List = &["tmp2m", "prate", "tmpsfc"];
#[cfg(feature = "grid")]
pub(crate) fn is_global(id: &str) -> bool {
    id.starts_with("cpc-") && SYSTEMS.iter().any(|s| s.id == id)
}
const NORMAL: List = &["anomaly", "mean", "mean-anomaly", "climatology"];
const LEGACY: List = &["grib-mean", "grib-mean-anomaly"];
const OLD: List = &[
    "anomaly",
    "mean",
    "mean-anomaly",
    "grib-mean",
    "grib-mean-anomaly",
    "grib-member",
];
const BOTH: List = &["forecast", "anomaly", "mean", "mean-anomaly"];
const ALL: List = &["forecast", "anomaly", "mean", "mean-anomaly", "climatology"];
const MIXED: List = &[
    "forecast",
    "anomaly",
    "mean",
    "mean-anomaly",
    "climatology",
    "grib-mean",
    "grib-mean-anomaly",
    "grib-member",
];
// Keep spelling and case of provider stems independent of the public CLI ids.
struct System {
    id: &'static str,
    label: &'static str,
    key: &'static str,
    products: List,
}
const SYSTEMS: &[System] = &[
    System {
        id: "cpc-canesm5",
        label: "NMME CanESM5",
        key: "CanESM5",
        products: BOTH,
    },
    System {
        id: "cpc-cancm4i",
        label: "NMME CanCM4i",
        key: "CanCM4i",
        products: NORMAL,
    },
    System {
        id: "cpc-gem52",
        label: "NMME GEM 5.2 NEMO",
        key: "GEM5.2_NEMO",
        products: ALL,
    },
    System {
        id: "cpc-gem5",
        label: "NMME GEM 5 NEMO",
        key: "GEM5_NEMO",
        products: NORMAL,
    },
    System {
        id: "cpc-gemnemo",
        label: "NMME GEM NEMO",
        key: "GEM_NEMO",
        products: NORMAL,
    },
    System {
        id: "cpc-cfsv2",
        label: "NMME Climate Forecast System v2",
        key: "CFSv2",
        products: MIXED,
    },
    System {
        id: "cpc-ccsm4",
        label: "NMME NCAR Community Climate System Model 4",
        key: "NCAR_CCSM4",
        products: MIXED,
    },
    System {
        id: "cpc-cesm1",
        label: "NMME NCAR Community Earth System Model 1",
        key: "NCAR_CESM1",
        products: BOTH,
    },
    System {
        id: "cpc-geos5v2",
        label: "NMME NASA GEOS-5 v2",
        key: "NASA_GEOS5v2",
        products: ALL,
    },
    System {
        id: "cpc-gfdl",
        label: "NMME GFDL",
        key: "GFDL",
        products: OLD,
    },
    System {
        id: "cpc-flor",
        label: "NMME GFDL FLOR",
        key: "GFDL_FLOR",
        products: OLD,
    },
    System {
        id: "cpc-spear",
        label: "NMME GFDL SPEAR",
        key: "GFDL_SPEAR",
        products: NORMAL,
    },
    System {
        id: "cpc-cfsv1",
        label: "NMME Climate Forecast System v1",
        key: "CFSv1",
        products: LEGACY,
    },
    System {
        id: "cpc-echama",
        label: "NMME ECHAM A",
        key: "ECHAMA",
        products: LEGACY,
    },
    System {
        id: "cpc-echamf",
        label: "NMME ECHAM F",
        key: "ECHAMF",
        products: LEGACY,
    },
    System {
        id: "cpc-cmc1",
        label: "NMME CMC1",
        key: "CMC1",
        products: LEGACY,
    },
    System {
        id: "cpc-cmc2",
        label: "NMME CMC2",
        key: "CMC2",
        products: LEGACY,
    },
    System {
        id: "cpc-nasa",
        label: "NMME NASA",
        key: "NASA",
        products: LEGACY,
    },
    System {
        id: "cpc-ncar",
        label: "NMME NCAR",
        key: "NCAR",
        products: LEGACY,
    },
    System {
        id: "cpc-nmme",
        label: "NMME North American Multi-Model Ensemble combined guidance",
        key: "NMME",
        products: &[
            "mean-anomaly",
            "grib-mean-anomaly",
            "monthly",
            "seasonal",
            "monthly-adjusted",
            "seasonal-adjusted",
        ],
    },
];
pub(super) fn models() -> Vec<Model> {
    const HISTORY: &str = "Historical GRIB1 ensemble means. Use issue month day 08 at 00 UTC. Products vary by month. Use grib --message to read a target.";
    const GUIDE: &str = "Use day 08 of the issue month at 00 UTC. Default variable tmp2m. Read NetCDF ensembles by ensmem and target. grib-* products use older GRIB1 files. Check available issues with discover cpc.";
    SYSTEMS
        .iter()
        .map(|s| {
            let mut m = Model::new(s.id, s.label, "NOAA CPC", PAGE, s.products, resolve)
                .cycles(&[0])
                .lead(0, 1);
            if !matches!(
                s.id,
                "cpc-canesm5" | "cpc-gem52" | "cpc-cfsv2" | "cpc-ccsm4" | "cpc-cesm1" | "cpc-nmme"
            ) {
                m = m.archived();
            }
            m.options(if s.products.contains(&"grib-member") {
                &["variable", "member"]
            } else {
                &["variable"]
            })
            .note(if s.products == LEGACY { HISTORY } else { GUIDE })
        })
        .collect()
}

/// Advance by publication month, including year boundaries, without probing
/// hundreds of hourly cycles between issues.
pub(crate) fn latest_issue(before: DateTime<Utc>) -> Result<DateTime<Utc>> {
    let issue = before
        .date_naive()
        .with_day(8)
        .context("invalid issue month")?
        .and_time(chrono::NaiveTime::MIN)
        .and_utc();
    if issue <= before {
        return Ok(issue);
    }
    issue
        .checked_sub_months(chrono::Months::new(1))
        .context("CPC issue out of range")
}

pub(super) fn variables(id: &str, product: &str) -> List {
    match (id, product) {
        ("cpc-nmme", "monthly" | "seasonal" | "monthly-adjusted" | "seasonal-adjusted") => {
            &["tmp2m", "prate", "tmpsfc", "z200"]
        }
        ("cpc-nmme", "mean-anomaly") | ("cpc-ccsm4" | "cpc-gem52", "climatology") => {
            &["tmp2m", "prate", "tmpsfc", "tmax", "tmin", "z200"]
        }
        _ => BASE,
    }
}
fn resolve(q: &Query) -> Result<Vec<Source>> {
    let s = SYSTEMS
        .iter()
        .find(|s| s.id == q.model)
        .context("unknown CPC system")?;
    let id = s.key;
    let p = q.product.as_str();
    let m = q.run.format("%Y%m");
    let var = if q.variable.is_empty() {
        "tmp2m"
    } else {
        &q.variable
    };
    ensure!(
        variables(s.id, p).contains(&var),
        "unknown CPC variable, use show {}",
        q.model
    );
    ensure!(
        q.member.is_empty() || p == "grib-member",
        "--member selects individual grib-member files. Use --select ensmem=INDEX for NetCDF"
    );
    ensure!(
        q.run.year() >= 2011 && (q.run.year() > 2011 || q.run.month() >= 8),
        "CPC archive starts August 2011"
    );
    let path = match p {
        "anomaly" => format!("realtime_anom/{id}/{m}0800/{id}.{var}.{m}.anom.nc"),
        "forecast" => format!("realtime/{m}0800/{id}.{var}.{m}.fcst.nc"),
        "mean" | "mean-anomaly" => {
            let kind = if p == "mean" { "fcst" } else { "anom" };
            format!("realtime_anom/ENSMEAN/{m}0800/{id}.{var}.{m}.ENSMEAN.{kind}.nc")
        }
        "climatology" => format!("clim/{id}.{var}.{:02}.mon.clim.nc", q.run.month()),
        "monthly" | "seasonal" | "monthly-adjusted" | "seasonal-adjusted" => {
            let unit = if p.starts_with("monthly") {
                "mon"
            } else {
                "seas"
            };
            let adj = if p.ends_with("-adjusted") { "adj." } else { "" };
            ensure!(
                q.run.year() >= 2019,
                "CPC probability products begin in 2019"
            );
            format!("prob/netcdf/{var}.{m}.prob.{adj}{unit}.nc")
        }
        "grib-mean" | "grib-mean-anomaly" => {
            let name = if id == "NMME" { "ENSMEAN" } else { id };
            let kind = if p == "grib-mean" { "fcst" } else { "anom" };
            format!("realtime_anom/ENSMEAN/{m}0800/{var}.{m}0800.{name}.ensmean.{kind}.1x1.grb")
        }
        "grib-member" => {
            let member = q.member_id(
                1,
                match id {
                    "CFSv2" => 32,
                    "GFDL_FLOR" => 24,
                    _ => 10,
                },
            )?;
            format!("realtime_anom/{id}/{m}0800/{var}.{m}0100.{member:02}.{id}.anom.avrg.1x1.grb")
        }
        _ => bail!("invalid CPC product"),
    };
    let format = if p.starts_with("grib-") {
        Format::Grib
    } else {
        Format::Netcdf
    };
    Ok(vec![
        Source::new("cpc", format!("{ROOT}{path}")).format(format),
    ])
}

#[test]
fn cpc_month_products_and_members() {
    assert_eq!(
        latest_issue("2026-01-07T23:59:59Z".parse().unwrap()).unwrap(),
        "2025-12-08T00:00:00Z".parse::<DateTime<Utc>>().unwrap()
    );
    let run = "2019-05-08T00:00:00Z".parse().unwrap();
    assert_eq!(latest_issue(run).unwrap(), run);
    let q = Query::new("cpc-cfsv2", run, 0);
    let members = q.clone().product("grib-member");
    assert_eq!(
        members
            .clone()
            .variable("prate")
            .member("32")
            .resolve()
            .unwrap()[0]
            .url,
        format!("{ROOT}realtime_anom/CFSv2/2019050800/prate.2019050100.32.CFSv2.anom.avrg.1x1.grb")
    );
    assert!(members.clone().member("33").resolve().is_err());
    assert!(members.member("0").resolve().is_err());
    assert!(q.clone().member("2").resolve().is_err());
    assert!(q.clone().variable("unknown").resolve().is_err());
    assert!(
        q.product("climatology").resolve().unwrap()[0]
            .url
            .ends_with("/clim/CFSv2.tmp2m.05.mon.clim.nc")
    );
    for date in [
        "2019-05-01T00:00:00Z",
        "2019-05-08T06:00:00Z",
        "2011-07-08T00:00:00Z",
    ] {
        assert!(
            Query::new("cpc-cfsv2", date.parse().unwrap(), 0)
                .resolve()
                .is_err()
        );
    }
    assert!(
        Query::new("cpc-nmme", run, 0)
            .product("seasonal-adjusted")
            .variable("z200")
            .resolve()
            .unwrap()[0]
            .url
            .ends_with("/prob/netcdf/z200.201905.prob.adj.seas.nc")
    );
}
