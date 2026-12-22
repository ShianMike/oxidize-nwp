//! NOAA Physical Sciences Laboratory reanalysis NetCDF archive.
use super::*;
use chrono::Datelike;

pub(crate) const ROOT: &str = "https://downloads.psl.noaa.gov/Datasets/";
pub(crate) const THREDDS: &str = "https://psl.noaa.gov/thredds/fileServer/Datasets/";
const REANALYSIS: &str = "https://psl.noaa.gov/data/gridded/reanalysis/";

pub(super) fn models() -> Vec<Model> {
    let entry = |id, name, products: List| {
        Model::new(id, name, "NOAA PSL", REANALYSIS, products, resolve)
            .cycles(&[0])
            .lead(0, 1)
            .archived()
            .options(&["variable"])
    };
    let century = |id, name| {
        entry(id, name, &["subdaily", "daily", "monthly", "spread"]).options(&["variable", "level"])
    };
    vec![
        entry("ncep-r1","NCEP/NCAR Reanalysis 1",&["surface","pressure","gaussian","spectral","tropopause","other-gauss","daily-surface","daily-pressure","daily-gaussian","daily-tropopause","daily-other-gauss"])
            .aliases(&["ncep-reanalysis","ncep-ncar","ncep1"])
            .note("Annual files for 1948 to 2026. Final year is partial. Use -v for a file stem such as air.sig995 or air.2m.gauss."),
        entry("ncep-r2","NCEP/DOE Reanalysis 2",&["surface","pressure","gaussian","spectral","daily-surface","daily-pressure","daily-gaussian"])
            .aliases(&["ncep-reanalysis2","ncep-doe","ncep2"])
            .note("Annual files from 1979. Defaults are mslp, air, air.2m.gauss or div.spec."),
        entry("narr","North American Regional Reanalysis",&["monolevel","pressure","subsurface","daily-monolevel","daily-pressure","daily-subsurface","monthly-monolevel","monthly-pressure","monthly-subsurface"])
            .note("From 1979. Default air.2m, air or soill. Monolevel files span a year. Pressure and subsurface files span a month. Monthly means cover the archive."),
        century("20cr-v3","Twentieth Century Reanalysis v3").aliases(&["20cr","20crv3"])
            .note("1806 to 2015 including the extension. Use -l 2m, 10m, prs, sfc or another published group and -v for the file stem. Uses SI through 1980 and MO from 1981."),
        century("20cr-v2c","Twentieth Century Reanalysis v2c").aliases(&["20crv2c"])
            .note("1851 to 2014. Choose -l gaussian, monolevel, pressure or subsurface and a file stem with -v."),
        century("20cr-v2","Twentieth Century Reanalysis v2").aliases(&["20crv2"])
            .note("1871 to 2012. Choose -l gaussian, monolevel, pressure or subsurface and a file stem with -v."),
        Model::new("godas","Global Ocean Data Assimilation System","NOAA PSL","https://psl.noaa.gov/data/gridded/data.godas.html",&["pentad"],resolve)
            .cycles(&[0]).lead(0,1).archived().options(&["variable"])
            .note("Annual files of five-day means from 1980. Default sshg. Other stems include pottmp, salt, ucur and vcur."),
    ]
}

fn resolve(q: &Query) -> Result<Vec<Source>> {
    let year = q.run.year();
    let p = q.product.as_str();
    let v = |fallback: &str| {
        if q.variable.is_empty() {
            fallback.to_string()
        } else {
            q.variable.clone()
        }
    };
    let path = match q.model.as_str() {
        "ncep-r1" | "ncep-r2" => {
            let r1 = q.model == "ncep-r1";
            ensure!(
                if r1 {
                    (1948..=2026).contains(&year)
                } else {
                    year >= 1979
                },
                "year outside NCEP reanalysis coverage"
            );
            let series = if r1 {
                "ncep.reanalysis"
            } else {
                "ncep.reanalysis2"
            };
            let daily = if p.starts_with("daily-") {
                ".dailyavgs"
            } else {
                ""
            };
            let (dir, stem) = match p.trim_start_matches("daily-") {
                "surface" => ("surface", if r1 { "air.sig995" } else { "mslp" }),
                "pressure" => ("pressure", "air"),
                "gaussian" => (
                    if r1 { "surface_gauss" } else { "gaussian_grid" },
                    "air.2m.gauss",
                ),
                "spectral" => ("spectral", "div.spec"),
                "tropopause" => ("tropopause", "air.tropp"),
                "other-gauss" => ("other_gauss", "csulf.ntat.gauss"),
                _ => unreachable!(),
            };
            format!("{series}{daily}/{dir}/{}.{year}.nc", v(stem))
        }
        "narr" => {
            ensure!(year >= 1979, "NARR starts in 1979");
            let (period, dir) = p.split_once('-').unwrap_or(("", p));
            let stem = match dir {
                "monolevel" => "air.2m",
                "pressure" => "air",
                _ => "soill",
            };
            let prefix = match period {
                "daily" => "Dailies/",
                "monthly" => "Monthlies/",
                _ => "",
            };
            let interval = if period == "monthly" {
                "mon.mean".to_owned()
            } else if dir == "monolevel" {
                year.to_string()
            } else {
                q.run.format("%Y%m").to_string()
            };
            format!("NARR/{prefix}{dir}/{}.{interval}.nc", v(stem))
        }
        "godas" => {
            ensure!(year >= 1980, "GODAS starts in 1980");
            format!("godas/{}.{year}.nc", v("sshg"))
        }
        _ => {
            let (version, range) = match q.model.as_str() {
                "20cr-v2" => ("V2", 1871..=2012),
                "20cr-v2c" => ("V2c", 1851..=2014),
                "20cr-v3" => ("V3", 1806..=2015),
                _ => unreachable!(),
            };
            ensure!(range.contains(&year), "20CR {version} years are {range:?}");
            let mut period = match p {
                "monthly" => "Monthlies/",
                "daily" => "Dailies/",
                _ => "",
            };
            let (dir, stem) = if version == "V3" {
                if p == "spread" {
                    period = "spreads/";
                }
                let suffix = if year <= 1980 { "SI" } else { "MO" };
                let (group, default) = match q.level.as_str() {
                    "" | "2m" => ("2m", "air.2m"),
                    "10m" => ("10m", "uwnd.10m"),
                    "pressure" | "prs" => ("prs", "air"),
                    "sfc" => ("sfc", "albedo"),
                    "subsfc" => ("subsfc", "soill"),
                    "sig995" => ("sig995", "air.sig995"),
                    "accums" => ("accums", "acpcp"),
                    "tropo" => ("tropo", "air.tropo"),
                    "HL1" => ("HL1", "air.hl1"),
                    "0Cisotherm" => ("0Cisotherm", "hgt.0Cisotherm"),
                    "hgt_above_sfc" => ("hgt_above_sfc", "air.hgtAbvSfc"),
                    "isentropic" => ("isentropic", "air.isentropic"),
                    "sfc_params" => ("sfc_params", "acond"),
                    "sfcFlx" => ("sfcFlx", "cduvb"),
                    "miscFlx" => ("miscFlx", "snohf"),
                    "ntatFlx" => ("ntatFlx", "csulf.ntat"),
                    "clrSkyFlx" => ("clrSkyFlx", "csdlf.sfc"),
                    "cldLyr" => ("cldLyr", "pres.hcb"),
                    "misc" => ("misc", "cldwtr.eatm"),
                    _ => bail!(
                        "unknown 20CR v3 group, see discover psl 20thC_ReanV3/ and omit the SI or MO suffix"
                    ),
                };
                (format!("{group}{suffix}"), default)
            } else {
                let suffix = if p == "spread" { "_sprd" } else { "" };
                match q.level.as_str() {
                    "" | "gaussian" | "2m" => (format!("gaussian{suffix}/monolevel"), "air.2m"),
                    "subsurface" => (format!("gaussian{suffix}/subsurface"), "soill"),
                    "monolevel" => (format!("monolevel{suffix}"), "air.sig995"),
                    "pressure" => (format!("pressure{suffix}"), "air"),
                    _ => bail!("choose gaussian, pressure, monolevel or subsurface"),
                }
            };
            let interval = if p == "monthly" {
                "mon.mean".into()
            } else {
                year.to_string()
            };
            format!(
                "20thC_Rean{version}/{period}{dir}/{}.{interval}.nc",
                v(stem)
            )
        }
    };
    Ok(vec![
        Source::new("thredds", format!("{THREDDS}{path}")).format(Format::Netcdf),
        Source::new("psl", format!("{ROOT}{path}")).format(Format::Netcdf),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    fn q(id: &str, year: u16, p: &str) -> Query {
        Query::new(id, format!("{year}-02-12T00:00:00Z").parse().unwrap(), 0).product(p)
    }
    fn url(q: Query) -> String {
        q.resolve().unwrap().remove(0).url
    }
    #[test]
    fn splits_archive_years_and_spreads() {
        assert!(url(q("20cr", 1980, "daily").level("prs")).ends_with("Dailies/prsSI/air.1980.nc"));
        assert!(url(q("20cr", 1981, "spread")).ends_with("spreads/2mMO/air.2m.1981.nc"));
        assert!(
            url(q("20cr-v2c", 1900, "spread").level("pressure"))
                .ends_with("V2c/pressure_sprd/air.1900.nc")
        );
        assert!(q("20cr", 2016, "monthly").resolve().is_err());
        assert!(q("20cr-v2", 1870, "daily").resolve().is_err());
        assert!(q("20cr", 2005, "daily").level("wrong").resolve().is_err());
    }
    #[test]
    fn date_selects_correct_container() {
        assert!(
            url(q("narr", 2024, "daily-pressure")).ends_with("NARR/Dailies/pressure/air.202402.nc")
        );
        assert!(
            url(q("narr", 2024, "monthly-monolevel"))
                .ends_with("NARR/Monthlies/monolevel/air.2m.mon.mean.nc")
        );
        assert!(
            url(q("ncep-r2", 2000, "daily-gaussian"))
                .ends_with("reanalysis2.dailyavgs/gaussian_grid/air.2m.gauss.2000.nc")
        );
        assert!(q("ncep-r1", 1947, "surface").resolve().is_err());
        assert!(q("godas", 1979, "pentad").resolve().is_err());
    }
}
