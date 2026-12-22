//! ItaliaMeteo public per-variable forecasts and calendar products.
use super::*;
use chrono::{Datelike, Months};

pub(crate) const ROOT: &str = "https://meteohub.agenziaitaliameteo.it/nwp/";
const DOCS: &str = "https://meteohub.agenziaitaliameteo.it/ui/user-guide?lang=en";

pub(super) fn models() -> Vec<Model> {
    let entry = |id, name, products: List| {
        Model::new(id, name, "ItaliaMeteo", DOCS, products, resolve)
            .cycles(&[0])
            .lead(0, 1)
    };
    let mut models=vec![
        entry("ww3-medita","WAVEWATCH III Mediterranean",&["wave"]).options(&["variable"])
            .note("One NetCDF file per variable. Default HS. Use an internal time index with nc."),
        entry("shyfem","SHYFEM hydrodynamic forecasts",&["ICON-assim","ICON-noassim","ECMWF-assim","ECMWF-noassim","BOLAM-assim","BOLAM-noassim"])
            .note("Select the atmospheric forcing and assimilation configuration. All steps share a NetCDF file."),
        entry("italy-seasonal","Seasonal downscaling over Italy",&["m0","m1","m2","m3","m4","m5"]).archived()
            .note("GRIB1. Use the issue month at 00 UTC. m0 is that month, m1 is the next calendar month."),
        entry("italy-subseasonal","Subseasonal weekly forecasts over Italy",&["w1","w2","w3","w4"])
            .note("GRIB1. w1 starts on the first Monday strictly after the issue date. Check the published dates with discover italy SUBSEASONAL/."),
    ];
    for (id, name, cycles, products) in [
        (
            "icon-2i",
            "ICON-2I Italy",
            TWICE,
            &["surface", "pressure", "soil"][..],
        ),
        (
            "icon-2i-ruc",
            "ICON-2I Italy rapid update",
            THREE,
            &["surface", "pressure", "soil"][..],
        ),
        (
            "moloch-aim",
            "MOLOCH AIM",
            TWICE,
            &["surface", "pressure"][..],
        ),
        (
            "wrf-italy",
            "WRF Italy",
            TWICE,
            &["surface", "pressure"][..],
        ),
    ] {
        models.push(entry(id,name,products).cycles(cycles).options(&["variable","level"])
            .note("Each GRIB file spans multiple leads. Default T_2M, T at 850 hPa or T_SO at depth index 0. Use provider variable names from discover italy."));
    }
    models
}

fn resolve(q: &Query) -> Result<Vec<Source>> {
    let p = q.product.as_str();
    let run = q.run.format("%Y%m%d%H");
    let var = |default: &str| {
        if q.variable.is_empty() {
            default.to_owned()
        } else {
            q.variable.clone()
        }
    };
    let (path, format) = match q.model.as_str() {
        "ww3-medita" => (
            format!("ww3/{run}/{}/ww3_{run}_surface-0.nc", var("HS")),
            Format::Netcdf,
        ),
        "shyfem" => {
            let (forcing, kind) = p.split_once('-').context("missing SHYFEM forcing")?;
            let date = q.date();
            (
                format!("shyfem/{date}/{forcing}/{forcing}_{date}_{kind}.nc"),
                Format::Netcdf,
            )
        }
        "italy-seasonal" => {
            let k = p[1..].parse()?;
            let valid = q
                .run
                .with_day(1)
                .and_then(|t| t.checked_add_months(Months::new(k)))
                .context("invalid target month")?;
            (
                format!(
                    "SEASONAL/{}/downscaled_seasonal_{}.grib",
                    q.run.format("%Y_%m"),
                    valid.format("%Y_%m")
                ),
                Format::Grib,
            )
        }
        "italy-subseasonal" => {
            let k: i64 = p[1..].parse()?;
            let days = 7 * k - i64::from(q.run.weekday().num_days_from_monday());
            let monday = q
                .run
                .checked_add_signed(Duration::days(days))
                .context("invalid target week")?;
            (
                format!(
                    "SUBSEASONAL/{}/{}.grib",
                    q.run.format("%Y-%m-%d"),
                    monday.format("%Y-%m-%d")
                ),
                Format::Grib,
            )
        }
        id => {
            let dir = match id {
                "icon-2i" => "ICON-2I_SURFACE_PRESSURE_LEVELS",
                "icon-2i-ruc" => "ICON_2I_RUC",
                "moloch-aim" => "MOLOCH_AIM",
                "wrf-italy" => "WRF",
                _ => unreachable!(),
            };
            let (variable, level) = match p {
                "pressure" => {
                    let h = if q.level.is_empty() {
                        850
                    } else {
                        q.level
                            .parse::<u16>()
                            .context("use hPa for pressure levels")?
                    };
                    ensure!((1..=1100).contains(&h), "pressure level out of range");
                    (var("T"), format!("isobaricInhPa-{h}"))
                }
                "soil" => {
                    let k = if q.level.is_empty() {
                        0
                    } else {
                        q.level.parse::<u16>().context("expected a depth index")?
                    };
                    (var("T_SO"), format!("depthBelowLand-{k}"))
                }
                _ => {
                    let v = var("T_2M");
                    let label = if q.level.is_empty() {
                        match v.as_str() {
                            "PMSL" => "meanSea-0",
                            "gust" | "U_10M" | "V_10M" | "VMAX_10M" | "VABSMX_10M" => {
                                "heightAboveGround-10"
                            }
                            v if v.ends_with("_2M") => "heightAboveGround-2",
                            _ => "surface-0",
                        }
                    } else {
                        &q.level
                    };
                    (v, label.to_owned())
                }
            };
            let stem = dir.replace('-', "_");
            (
                format!("{dir}/{run}/{variable}/{stem}_{run}_{level}.grib"),
                Format::Grib,
            )
        }
    };
    Ok(vec![
        Source::new("italy", format!("{ROOT}{path}")).format(format),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn calendar_files_follow_issue_date() {
        let run = "2026-12-07T00:00:00Z".parse().unwrap();
        let url = |id, p| {
            Query::new(id, run, 0)
                .product(p)
                .resolve()
                .unwrap()
                .remove(0)
                .url
        };
        assert!(url("italy-subseasonal", "w1").ends_with("/2026-12-07/2026-12-14.grib"));
        assert!(url("italy-subseasonal", "w4").ends_with("/2026-12-07/2027-01-04.grib"));
        assert!(url("italy-seasonal", "m2").ends_with("/2026_12/downscaled_seasonal_2027_02.grib"));
        assert!(url("shyfem", "ECMWF-noassim").ends_with("/ECMWF/ECMWF_20261207_noassim.nc"));
    }
    #[test]
    fn native_field_names_and_level_labels() {
        let q = Query::new("icon-2i", "2026-12-18T00:00:00Z".parse().unwrap(), 0);
        assert!(q.resolve().unwrap()[0].url.ends_with(
            "/T_2M/ICON_2I_SURFACE_PRESSURE_LEVELS_2026121800_heightAboveGround-2.grib"
        ));
        assert!(
            q.clone()
                .product("pressure")
                .variable("U")
                .level("500")
                .resolve()
                .unwrap()[0]
                .url
                .ends_with("_isobaricInhPa-500.grib")
        );
        assert!(q.product("pressure").level("surface-0").resolve().is_err());
    }
}
