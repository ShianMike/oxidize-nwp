//! NCEI seasonal NetCDF files. A query selects an initialization, not
//! an individual time step within the response.
use super::*;
use chrono::{Datelike, Months};

const DOCS: &str =
    "https://www.ncei.noaa.gov/products/weather-climate-models/north-american-multi-model";
const ROOT: &str = "north-american-multi-model-ensemble/access";
const DAILY: List = &[
    "g500", "hus", "pr", "psl", "stx", "sty", "tasmax", "tasmin", "ts", "ua200", "ua850", "va200",
    "va850",
];
const SIX: List = &[
    "g500", "hus850", "pr", "psl", "stx", "sty", "tasmax", "tasmin", "ts", "ua200", "ua850",
    "va200", "va850",
];

pub(super) fn models() -> Vec<Model> {
    [
        ("nmme-cancm3","NMME Canadian Coupled Climate Model 3","November 2018 to July 2019. Use the first of a month, members 1..10. Daily fields. Some months are missing."),
        ("nmme-cancm4","NMME Canadian Coupled Climate Model 4","November 2018 to June 2024. Use the first of a month, members 1..10. Daily fields."),
        ("nmme-gemnemo","NMME GEM-NEMO","October 2019 to June 2024. Use the first of a month, members 1..10. Daily fields."),
        ("nmme-ccsm4","NMME Community Climate System Model 4","January 2018 to May 2025. Use the first of a month, members 1..10. Select the TIME dimension."),
        ("nmme-geos5","NMME GEOS-5","September 2018 to March 2025. Use the first of a month at 09 UTC, members 1..4."),
        ("nmme-cfsv2","NMME Climate Forecast System v2","2016 to May 2025. Selected first and last days of the month at 00, 06, 12 and 18 UTC. Each file contains six-hourly forecast_time steps."),
    ].into_iter().map(|(id,name,notes)|{
        let six=id=="nmme-cfsv2";
        let geos=id=="nmme-geos5";
        let mut model=Model::new(id,name,"NCEI",DOCS,if six{&["6hour"]}else{&["daily"]},resolve)
            .archived().lead(0,1)
            .options(if six {&["variable"]}else{&["variable","member"]})
            .cycles(if six{SYNOPTIC}else if geos{&[9]}else{&[0]});
        if geos {model=model.aliases(&["nmme-geos-5"]);}
        model.note(notes)
    }).collect()
}

pub(super) fn variables(id: &str) -> List {
    if id == "nmme-cfsv2" { SIX } else { DAILY }
}

pub(super) fn scheduled(id: &str, date: chrono::NaiveDate) -> bool {
    if date.day() == 1 {
        return true;
    }
    if id != "nmme-cfsv2" {
        return false;
    }
    // The 2016 and 2024 files use February 28. The 2020 files use leap day.
    if matches!(date.year(), 2016 | 2024) && date.month() == 2 {
        return date.day() == 28;
    }
    date.succ_opt().is_some_and(|next| next.day() == 1)
}

fn resolve(q: &Query) -> Result<Vec<Source>> {
    let date = q.run.date_naive();
    let id = q.model.as_str();
    let code = if q.variable.is_empty() {
        "g500"
    } else {
        &q.variable
    };
    ensure!(
        variables(id).contains(&code),
        "unknown seasonal variable, see 'oxinwp show {id}'"
    );
    let d = q.date();
    let first = date.with_day(1).context("invalid month")?;
    let mut files = Vec::new();
    let mut add = |label: &str, folder: &str, year: i32, file: String| {
        files.push(
            Source::new(
                label,
                format!("{}{ROOT}/{folder}/{year}/{file}.nc", super::archives::STORE),
            )
            .format(Format::Netcdf),
        );
    };
    let stamp = q.run_id();
    if id == "nmme-cfsv2" {
        ensure!(
            ("20160131"..="20250501").contains(&d.as_str()),
            "outside archived NMME CFSv2 dates"
        );
        let next = first
            .checked_add_months(Months::new(1))
            .context("invalid month")?;
        let init = if date.day() == 1 { date } else { next };
        let end = init
            .checked_add_months(Months::new(6))
            .context("invalid final month")?;
        let file = |end: chrono::NaiveDate| {
            format!(
                "{code}_6hour_cfsv2-2011.{stamp}_{stamp}-{}00",
                end.format("%Y%m%d")
            )
        };
        let folder = "cfsv2-2011";
        let year = init.pred_opt().context("invalid start")?.year();
        add("ncei", folder, year, file(end));
        if date.year() != year {
            add("ncei-year", folder, date.year(), file(end));
        }
        if date.year() <= 2019 {
            if end.year() != year {
                add("ncei-end", folder, end.year(), file(end));
            }
            let short = end
                .checked_sub_months(Months::new(1))
                .context("invalid short season")?;
            add("ncei-short", folder, year, file(short));
        }
    } else {
        let (from, to) = match id {
            "nmme-cancm3" => ("20181101", "20190701"),
            "nmme-cancm4" => ("20181101", "20240601"),
            "nmme-ccsm4" => ("20180101", "20250501"),
            "nmme-geos5" => ("20180901", "20250301"),
            "nmme-gemnemo" => ("20191001", "20240601"),
            _ => bail!("unknown seasonal model"),
        };
        ensure!(
            (from..=to).contains(&d.as_str()),
            "archive dates for {id} span {from} to {to}"
        );
        let year = date.year();
        if id == "nmme-geos5" {
            let member = q.member_id(1, 4)?;
            let end = date
                .checked_add_months(Months::new(9))
                .context("invalid season")?
                .format("%Y%m%d")
                .to_string();
            let file =
                |name: &str| format!("{code}_daily_{name}.{stamp}_E{member}_{stamp}-{end}00");
            let padded = year == 2019 && matches!(date.month(), 1 | 2 | 4 | 6);
            add(
                "ncei",
                "geos-5",
                year,
                file(if padded { "geos-05" } else { "geos-5" }),
            );
            if year == 2018 {
                add("ncei-geos", "geos", year, file("geos-2011"));
            }
        } else {
            let member = q.member_id(1, 10)?;
            let end = date
                .checked_add_months(Months::new(12))
                .and_then(|t| t.pred_opt())
                .context("invalid season")?
                .format("%Y%m%d")
                .to_string();
            let name = id.trim_start_matches("nmme-");
            let file = if name == "ccsm4" {
                format!("{code}_day_ccsm4_{d}_r{member}i1p1_{d}-{end}")
            } else {
                format!("{code}_daily_{name}.{d}_E{member}_{d}-{end}")
            };
            add("ncei", name, year, file);
        }
    }
    Ok(files)
}
