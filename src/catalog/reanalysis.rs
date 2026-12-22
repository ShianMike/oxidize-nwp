//! Deutscher Wetterdienst reanalysis archives. The issue date selects the
//! publication interval of the file, which may contain multiple valid times.
use super::*;
use chrono::{Datelike, Months};

pub(crate) const ROOT: &str = "https://opendata.dwd.de/climate_environment/REA/";

pub(super) fn models() -> Vec<Model> {
    let entry = |id, name, products: List, resolve| {
        Model::new(id, name, "DWD", ROOT, products, resolve)
            .archived()
            .cycles(&[0])
            .lead(0, 1)
            .options(&["variable"])
    };
    let dream = |id, name| {
        entry(id,name,&["monthly","daily","hourly","constant","grid"],icon)
        .note("GRIB2 by month from 2010. Default T_2M. Constant fields are GRIB2 and the grid is NetCDF.")
    };
    vec![
        dream("icon-dream-eu","ICON-DREAM European reanalysis"),
        dream("icon-dream-global","ICON-DREAM global reanalysis"),
        entry("cosmo-rea6","COSMO-REA6 regional reanalysis",
            &["monthly","daily","hourly","monthly-3d","daily-3d","hourly-3d"],rea6)
            .note("1995 to August 2019. Default T_2M or T on model levels. Hourly 2D is bzip2, hourly 3D is tar.bz2."),
        entry("cosmo-r6g2","COSMO-R6G2 regional reanalysis",
            &["monthly","daily","hourly","hourly-mean","hourly-z","daily-z","monthly-z"],r6g2)
            .note("NetCDF. Use tas for temperature, pr for hourly-mean or SP_100m for height products. Daily and monthly use complete annual files. Check discover dwd-rea for partial years."),
    ]
}

fn file(path: String, format: Format) -> Result<Vec<Source>> {
    Ok(vec![
        Source::new("dwd-rea", format!("{ROOT}{path}")).format(format),
    ])
}

fn icon(q: &Query) -> Result<Vec<Source>> {
    let name = if q.model == "icon-dream-eu" {
        "ICON-DREAM-EU"
    } else {
        "ICON-DREAM-Global"
    };
    let p = q.product.as_str();
    if matches!(p, "constant" | "grid") {
        ensure!(q.variable.is_empty(), "static files do not take a variable");
        let (suffix, format) = if p == "grid" {
            ("grid.nc", Format::Netcdf)
        } else {
            ("constant_fields.grb", Format::Grib)
        };
        return file(format!("{name}/invariant/{name}_{suffix}"), format);
    }
    ensure!(q.run.year() >= 2010, "ICON-DREAM begins in 2010");
    let v = if q.variable.is_empty() {
        "T_2M"
    } else {
        &q.variable
    };
    let suffix = if p == "hourly" {
        "hourly".to_owned()
    } else {
        let op = match v {
            "TOT_PREC" => "sum",
            "TMAX_2M" | "VMAX_10M" => "max",
            "TMIN_2M" => "min",
            _ => "avg",
        };
        let period = if p == "daily" { "day" } else { "mon" };
        format!("{period}{op}")
    };
    let ym = q.run.format("%Y%m");
    file(
        format!("{name}/{p}/{v}/{name}_{ym}_{v}_{suffix}.grb"),
        Format::Grib,
    )
}

fn rea6(q: &Query) -> Result<Vec<Source>> {
    let (year, month) = (q.run.year(), q.run.month());
    ensure!(
        (1995..=2018).contains(&year) || (year == 2019 && month <= 8),
        "COSMO-REA6 covers January 1995 to August 2019"
    );
    let three = q.product.ends_with("-3d");
    let period = q.product.trim_end_matches("-3d");
    let dir = if three { "3D" } else { "2D" };
    let v = if q.variable.is_empty() {
        if three { "T" } else { "T_2M" }
    } else {
        &q.variable
    };
    let op = match v {
        "VMAX_10M" | "TMAX_2M" => "Max",
        "TMIN_2M" => "Min",
        "TOT_PRECIP" | "RAIN_CON" | "RAIN_GSP" | "SNOW_CON" | "SNOW_GSP" | "DURSUN"
        | "RUNOFF_G" | "RUNOFF_S" => "Sum",
        _ => "Mean",
    };
    let date = match (three, period) {
        (true, "daily" | "hourly") => q.date(),
        (false, "monthly") if year < 2019 || v == "DURSUN" => year.to_string(),
        _ => q.run.format("%Y%m").to_string(),
    };
    let (ext, format) = match period {
        "hourly" => (
            if three { "tar.bz2" } else { "grb.bz2" }.to_owned(),
            Format::Bzip2,
        ),
        "daily" => (format!("Day{op}.grb"), Format::Grib),
        _ => (format!("Mon{op}.grb"), Format::Grib),
    };
    let sub = if three {
        format!("{year}/")
    } else {
        String::new()
    };
    file(
        format!("COSMO_REA6/{period}/{dir}/{v}/{sub}{v}.{dir}.{date}.{ext}"),
        format,
    )
}

fn r6g2(q: &Query) -> Result<Vec<Source>> {
    let p = q.product.as_str();
    let ym = q.run.format("%Y%m");
    if let Some(period) = p.strip_suffix("-z") {
        let v = if q.variable.is_empty() {
            "SP_100m"
        } else {
            &q.variable
        };
        ensure!(
            matches!(
                v,
                "SP_100m" | "SP_150m" | "SP_200m" | "DD_100m" | "DD_150m" | "DD_200m"
            ),
            "choose SP or DD at 100m, 150m or 200m, e.g. SP_100m"
        );
        let suffix = match period {
            "hourly" => "",
            "daily" => ".DM",
            _ => ".MM",
        };
        return file(
            format!(
                "COSMO_R6G2/{period}_zlev/{v}/{}.{ym}{suffix}.nc4",
                v.replace('_', ".")
            ),
            Format::Netcdf,
        );
    }
    let v = if !q.variable.is_empty() {
        &q.variable
    } else if p == "hourly-mean" {
        "pr"
    } else {
        "tas"
    };
    let year = q.run.year();
    let first = q.run.with_day(1).context("invalid month")?;
    let next = first
        .checked_add_months(Months::new(1))
        .context("month overflow")?;
    let (period, code, dates) = match p {
        "hourly" => (
            "hourly",
            "1hrPt",
            format!("{ym}010100-{}010000", next.format("%Y%m")),
        ),
        "hourly-mean" => (
            "hourly",
            "1hr",
            format!(
                "{ym}010030-{}2330",
                next.date_naive()
                    .pred_opt()
                    .context("missing end of month")?
                    .format("%Y%m%d")
            ),
        ),
        "daily" => ("daily", "day", format!("{year}0101-{year}1231")),
        _ => ("monthly", "mon", format!("{year}01-{year}12")),
    };
    file(
        format!(
            "COSMO_R6G2/{period}/{code}_{v}/{v}_EUR-6km_ECMWF-ERA5_R6G2_r1i1p1f1_COSMOv5_v1_{code}_{dates}.nc"
        ),
        Format::Netcdf,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn boundaries_and_aggregate_names() {
        let q = |id, run: &str, product| Query::new(id, run.parse().unwrap(), 0).product(product);
        let path = |q: Query| q.resolve().unwrap().remove(0).url;
        assert!(
            path(q("cosmo-r6g2", "2024-02-14T00:00:00Z", "hourly-mean"))
                .ends_with("202402010030-202402292330.nc")
        );
        assert!(
            path(q("cosmo-r6g2", "2024-12-30T00:00:00Z", "hourly"))
                .ends_with("202412010100-202501010000.nc")
        );
        assert!(
            path(q("icon-dream-eu", "2020-02-29T00:00:00Z", "monthly").variable("TOT_PREC"))
                .ends_with("202002_TOT_PREC_monsum.grb")
        );
        assert!(
            path(q("cosmo-rea6", "2018-03-01T00:00:00Z", "monthly"))
                .ends_with("T_2M.2D.2018.MonMean.grb")
        );
        assert!(
            path(q("cosmo-rea6", "2019-08-01T00:00:00Z", "monthly"))
                .ends_with("T_2M.2D.201908.MonMean.grb")
        );
        assert!(
            q("cosmo-rea6", "2019-09-01T00:00:00Z", "monthly")
                .resolve()
                .is_err()
        );
    }
}
