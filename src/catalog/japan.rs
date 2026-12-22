use super::*;

const RISH: &str = "https://database.rish.kyoto-u.ac.jp/arch/jmadata/data/gpv/original";

const LATEST: &str = "https://database.rish.kyoto-u.ac.jp/arch/jmadata/data/gpv/latest/";
const DAILY: &str = "https://database.rish.kyoto-u.ac.jp/arch/jmadata/data/gpv/netcdf/";
const PRODUCTS: List = &["surface", "pressure", "r1h"];

fn recent(q: &Query) -> Result<Vec<Source>> {
    let layer = match q.product.as_str() {
        "surface" => "S",
        "pressure" => "P",
        _ => bail!("invalid MSM forecast product"),
    };
    let stamp = q.run.format("%Y%m%d/MSM%Y%m%d%H");
    Ok(vec![
        Source::new("rish", format!("{LATEST}{stamp}{layer}.nc")).format(Format::Netcdf),
    ])
}

fn daily(q: &Query) -> Result<Vec<Source>> {
    let d = q.date().parse::<u32>()?;
    let prefix = match q.model.as_str() {
        "msm-daily" => {
            let start = if q.product == "pressure" {
                20020701
            } else {
                20020702
            };
            ensure!(d >= start, "MSM daily {} starts on {start}", q.product);
            "MSM"
        }
        "rsm-daily" => {
            ensure!(
                (20020701..=20071120).contains(&d),
                "RSM daily files cover 20020701 through 20071120"
            );
            "RSM"
        }
        _ => bail!("unknown Japan archive"),
    };
    let layer = match q.product.as_str() {
        "surface" => "S",
        "pressure" => "P",
        "r1h" => "S/r1h",
        _ => bail!("invalid daily product"),
    };
    let stamp = q.run.format("%Y/%m%d");
    Ok(vec![
        Source::new("rish", format!("{DAILY}{prefix}-{layer}/{stamp}.nc")).format(Format::Netcdf),
    ])
}

pub(super) fn models() -> Vec<Model> {
    vec![
        Model::new("msm-nc","Mesoscale Model Japan recent forecasts","JMA",LATEST,&["surface","pressure"],recent)
            .aliases(&["jma-msm-nc"]).cycles(THREE).lead(0,1)
            .note("Rolling RISH NetCDF. Leads 0 to 33 h in one file. Select time=@6 for hour 6, add p=@850 for 850 hPa. Pressure steps every 3 h."),
        Model::new("msm-daily","Mesoscale Model daily grids","JMA",DAILY,PRODUCTS,daily)
            .aliases(&["jma-msm-daily"]).cycles(&[0]).lead(0,1)
            .note("RISH daily NetCDF from July 2002. Surface hourly and pressure every 3 h. Select p=@850 for 850 hPa. r1h spans 01 to 24 UTC."),
        Model::new("rsm-daily","Regional Spectral Model daily grids","JMA",DAILY,PRODUCTS,daily)
            .aliases(&["rsm","jma-rsm"]).cycles(&[0]).lead(0,1).archived()
            .note("RISH daily NetCDF from July 2002 through 20 November 2007. Analyses and short forecasts. r1h spans 01 to 24 UTC."),
        Model::new("gsm","Global Spectral Model","JMA",RISH,&["global","surface","pressure"],resolve)
            .aliases(&["jma-gsm"]).lead(264,1)
            .note("Global leads every 6 hours. Japan surface and pressure products contain multiple leads per file."),
        Model::new("msm","Mesoscale Model Japan","JMA",RISH,&["surface","pressure"],resolve)
            .aliases(&["jma-msm"]).cycles(THREE).lead(78,1)
            .note("Files contain a range of hours. Extended forecasts at 00 and 12 UTC."),
        Model::new("cwm","Coastal Wave Model Japan","JMA",RISH,&["wave","Pcws"],resolve)
            .aliases(&["jma-cwm"]).lead(0,1).note("All leads per file."),
        Model::new("gwm","Global Wave Model","JMA",RISH,&["wave","Pcws","Pwcmp"],resolve)
            .aliases(&["jma-gwm"]).lead(264,1).note("Files contain multiple leads."),
    ]
}
fn resolve(q: &Query) -> Result<Vec<Source>> {
    let run = q.run.format("%Y%m%d%H0000");
    let day = q.run.format("%Y/%m/%d");
    let (p, f) = (q.product.as_str(), q.hour);
    let extended = q.run.hour().is_multiple_of(12);
    let press = p == "pressure";
    let layer = if press { "L-pall" } else { "Lsurf" };
    let product = match q.model.as_str() {
        "gsm" if p == "global" => {
            ensure!(f.is_multiple_of(6), "global GSM has 6-hour leads");
            format!("GSM_GPV_Rgl_FD{:02}{:02}", f / 24, f % 24)
        }
        "gsm" => {
            let idx = [24, 48, 72, 96, 120, 132, 168, 216, 264]
                .iter()
                .position(|&h| f <= h)
                .context("invalid lead")?;
            let ranges = if press {
                [
                    "0000-0100",
                    "0103-0200",
                    "0203-0300",
                    "0303-0400",
                    "0403-0500",
                    "0503-0512",
                    "0518-0700",
                    "0706-0900",
                    "0906-1100",
                ]
            } else {
                [
                    "0000-0100",
                    "0101-0200",
                    "0201-0300",
                    "0301-0400",
                    "0401-0500",
                    "0501-0512",
                    "0515-0700",
                    "0703-0900",
                    "0903-1100",
                ]
            };
            format!("GSM_GPV_Rjp_Gll0p1deg_{layer}_FD{}", ranges[idx])
        }
        "msm" => {
            ensure!(
                f <= 39 || extended,
                "MSM leads after 39 h require 00 or 12 UTC"
            );
            let idx = [15, 33, 39, 51, 78]
                .iter()
                .position(|&h| f <= h)
                .context("invalid lead")?;
            let ranges = if press {
                ["00-15", "18-33", "36-39", "42-51", "54-78"]
            } else {
                ["00-15", "16-33", "34-39", "40-51", "52-78"]
            };
            format!("MSM_GPV_Rjp_{layer}_FH{}", ranges[idx])
        }
        "cwm" | "gwm" => {
            let group = if p == "wave" {
                String::new()
            } else {
                format!("_{p}")
            };
            if q.model == "cwm" {
                format!("CWM_GPV_Rjp_Gll0p05deg{group}_FD0000-0300")
            } else {
                let period = if f <= 132 { "0000-0512" } else { "0518-1100" };
                format!("GWM_GPV_Rgl_Gll0p25deg{group}_FD{period}")
            }
        }
        _ => bail!("unknown JMA model"),
    };
    Ok(vec![Source::new(
        "rish",
        format!("{RISH}/{day}/Z__C_RJTD_{run}_{product}_grib2.bin"),
    )])
}
