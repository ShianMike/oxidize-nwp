//! Opt-in live checks. Supply a recent UTC midnight, e.g. 2026-12-18.
//! Requests a small header per candidate. Pass --all-products to check
//! all products, or give model IDs to limit checks. Add --indexes to check
//! only sources advertising an inventory and parse each index. Use --serial
//! for one transfer at a time with a one-second pause. No retries.
use anyhow::Result;
use chrono::{Duration, NaiveDate, Timelike};
use futures_util::{StreamExt, stream};
use oxidize_nwp::{Client, Query, models};

#[tokio::main]
async fn main() -> Result<()> {
    let day = std::env::args()
        .nth(1)
        .expect("provide YYYY-MM-DD")
        .parse::<NaiveDate>()?;
    let all = std::env::args().any(|arg| arg == "--all-products");
    let indexed = std::env::args().any(|arg| arg == "--indexes");
    let serial = std::env::args().any(|arg| arg == "--serial");
    let concurrency = if serial { 1 } else { 3 };
    let ids: Vec<_> = std::env::args()
        .skip(2)
        .filter(|v| v != "--all-products" && v != "--indexes" && v != "--serial")
        .collect();
    for id in &ids {
        anyhow::ensure!(models().iter().any(|m| m.id == id), "unknown ID {id}");
    }
    let client = Client::new(concurrency)?.retries(0);
    let jobs = stream::iter(
        models()
            .iter()
            .filter(|m| ids.is_empty() || ids.iter().any(|v| v == m.id))
            .flat_map(|m| {
                m.products
                    .iter()
                    .take(if all { m.products.len() } else { 1 })
                    .map(move |p| (m, *p))
            }),
    )
    .map(|(m, product)| {
        let client = client.clone();
        async move {
            let mut run = day
                .and_hms_opt(*m.cycles.first().unwrap_or(&0), 0, 0)
                .unwrap()
                .and_utc();
            if m.archive {
                run = match m.id {
                    "pmlgefs" => "2025-12-15T00:00:00Z",
                    "auswave-g" | "auswave-nat" => "2024-12-09T00:00:00Z",
                    id if id.starts_with("access-s2") => "2005-01-01T00:00:00Z",
                    id if id.starts_with("access-") => "2023-01-01T00:00:00Z",
                    "rsm-daily" => "2005-01-01T00:00:00Z",
                    "arome-norway" => "2013-11-01T00:00:00Z",
                    "nora10" | "nora3-sealevel" | "nora10ei" | "nora10ei-wind"
                    | "nora10ei-annual" => "2010-01-01T00:00:00Z",
                    "norac-wave" => "2019-01-01T00:00:00Z",
                    "nora3-atmos" if product == "hourly-v1" => "2019-01-01T00:00:00Z",
                    "nora3-ocean" => "2018-01-01T00:00:00Z",
                    "norshelf" => "2026-01-01T00:00:00Z",
                    "arome-metcoop" => "2015-01-01T00:00:00Z",
                    "arome-svalbard" => "2013-01-01T00:00:00Z",
                    "met-nordic-v3" => "2023-01-01T00:00:00Z",
                    "barra-r" | "barra-ad" | "barra-ph" | "barra-sy" | "barra-ta" => {
                        "2010-01-01T00:00:00Z"
                    }
                    _ => "2025-01-01T00:00:00Z",
                }
                .parse()
                .unwrap();
            }
            if m.id == "nwps" {
                let office = product.split('-').next().unwrap();
                run = run
                    .with_hour(if matches!(office, "aer" | "afg" | "alu") {
                        6
                    } else {
                        12
                    })
                    .unwrap();
            }
            if m.id == "stage4" && product.ends_with("24h") {
                run = run.with_hour(12).unwrap();
            }
            if m.id.starts_with("nldas") {
                run = day.and_hms_opt(0, 0, 0).unwrap().and_utc() - Duration::days(4);
            }
            // Research products span different campaigns and publication years.
            let sample = match (m.id, product) {
                ("navgem-godae", "freezing") => Some("2026-12-20T00:00:00Z"),
                ("navgem-godae", _) => Some("2025-01-01T00:00:00Z"),
                ("ndfd", "oceanic") => Some("2025-01-01T01:08:00Z"),
                ("ndfd", "oceanic-extended") => Some("2025-01-01T04:10:00Z"),
                ("ndfd", p) if p.ends_with("-extended") => Some("2025-01-01T05:33:00Z"),
                ("ndfd", p) if p.ends_with("14d") => Some("2025-01-01T21:33:00Z"),
                ("ndfd", p) if p.ends_with("30d") || p.ends_with("90d") => {
                    Some("2025-01-16T17:33:00Z")
                }
                ("ndfd", _) => Some("2025-01-01T00:47:00Z"),
                ("ruc", "211" | "236") => Some("2005-05-01T00:00:00Z"),
                ("ruc", "130" | "252") => Some("2012-01-01T00:00:00Z"),
                ("ruc", _) => Some("2010-01-01T00:00:00Z"),
                (
                    "cpc-cmc1" | "cpc-cmc2" | "cpc-flor" | "cpc-ccsm4",
                    "grib-mean" | "grib-mean-anomaly",
                ) => Some("2016-05-08T00:00:00Z"),
                (id, "grib-mean" | "grib-mean-anomaly") if id.starts_with("cpc-") => {
                    Some("2012-01-08T00:00:00Z")
                }
                ("sref-ensemble", _) => Some("2026-10-29T03:00:00Z"),
                ("href-ensemble", _) => Some("2026-10-17T00:00:00Z"),
                ("cansips" | "mmsf", _) => Some("2026-12-01T00:00:00Z"),
                ("cansips-hindcast", _) => Some("2010-01-01T00:00:00Z"),
                ("cpc-gfdl", "grib-member") => Some("2016-05-08T00:00:00Z"),
                ("cpc-flor", "grib-member") => Some("2016-07-08T00:00:00Z"),
                ("cpc-cfsv2", "grib-member") => Some("2019-05-08T00:00:00Z"),
                ("cpc-ccsm4", "grib-member") => Some("2019-06-08T00:00:00Z"),
                ("cpc-gem5", "climatology") => Some("2023-12-08T00:00:00Z"),
                ("cpc-geos5v2", "forecast") => Some("2026-08-08T00:00:00Z"),
                (id, "forecast") if id.starts_with("cpc-") => Some("2026-12-08T00:00:00Z"),
                ("cpc-cancm4i" | "cpc-gemnemo" | "cpc-flor" | "cpc-gfdl", _) => {
                    Some("2020-02-08T00:00:00Z")
                }
                ("cpc-gem5", _) => Some("2023-12-08T00:00:00Z"),
                (id, _) if id.starts_with("cpc-") => Some("2025-01-08T00:00:00Z"),
                ("armr-arl", _) => Some("2008-07-29T12:00:00Z"),
                ("wrf-nardda", _) => Some("2025-01-01T00:00:00Z"),
                ("msm-2011" | "jma-precip-2011", _) => Some("2011-03-11T00:00:00Z"),
                ("ngm-arl", _) => Some("1995-01-01T00:00:00Z"),
                ("edas-arl", "80km") => Some("2001-01-01T00:00:00Z"),
                ("edas-arl", _) | ("gdas-arl", "0p50") | ("narr-arl", _) => {
                    Some("2015-01-01T00:00:00Z")
                }
                ("fnl-arl", _) => Some("2000-01-01T00:00:00Z"),
                ("gfs-arl", "0p25-v1") => Some("2017-01-01T00:00:00Z"),
                ("hrrr-arl", "conus-v1") => Some("2018-01-01T00:00:00Z"),
                ("rrfs-arl", _) => Some("2026-12-01T00:00:00Z"),
                ("wrf27-arl", _) => Some("2001-01-01T00:00:00Z"),
                ("mm5-arl", _) => Some("1984-01-01T00:00:00Z"),
                ("cfsr-arl", _) => Some("1994-10-23T00:00:00Z"),
                ("wrf-costex", _) => Some("2010-10-18T18:00:00Z"),
                ("wrf-captex", _) => Some("1983-09-18T07:00:00Z"),
                ("nam-arl" | "hrrr-arl" | "gfs-arl" | "gdas-arl" | "reanalysis-arl", _) => {
                    Some("2025-01-01T00:00:00Z")
                }
                ("cfsr", _) => Some("2009-01-01T00:00:00Z"),
                ("fnl" | "gdas-sflux" | "gdas-fnl" | "gfs-gdex" | "cfsv2-gdex", _) => {
                    Some("2025-01-01T00:00:00Z")
                }
                ("core-gdex", _) => Some("2024-01-01T00:00:00Z"),
                ("ifs-gdex", "toga.fc.sfc") => Some("2025-01-01T12:00:00Z"),
                ("ifs-gdex", _) => Some("2025-01-01T00:00:00Z"),
                ("nmme-cancm3", _) => Some("2019-01-01T00:00:00Z"),
                ("nmme-geos5", _) => Some("2025-01-01T09:00:00Z"),
                ("nmme-cfsv2", _) => Some("2025-02-01T00:00:00Z"),
                ("nmme-cancm4" | "nmme-gemnemo" | "nmme-ccsm4", _) => Some("2024-01-01T00:00:00Z"),
                ("eta-ncei", _) => Some("2004-01-01T00:00:00Z"),
                ("gefs-ncei", _) => Some("2020-09-01T00:00:00Z"),
                ("nam-ncei", _) => Some("2025-01-01T00:00:00Z"),
                ("gfs-ncei", "0p50-fcst") => Some("2023-01-01T00:00:00Z"),
                ("rrfs-retro", _) => Some("2024-05-20T00:00:00Z"),
                ("gfs-ncei", "1p00-fcst") => Some("2023-01-01T00:00:00Z"),
                ("href-members", "fv3nest" | "fv3sar" | "hiresw_conusnmmb" | "hrrr_esrl") => {
                    Some("2019-05-20T00:00:00Z")
                }
                ("nssl-mpas", "mpasht2" | "mpasrn" | "mpasrn3") => Some("2026-01-01T00:00:00Z"),
                ("nssl-mpas", _) => Some("2024-05-15T00:00:00Z"),
                ("nssl-wrf", "1km") => Some("2025-01-01T06:00:00Z"),
                ("nssl-wrf", "3km") | ("nssl-fv3", _) => Some("2023-01-01T00:00:00Z"),
                ("nssl-wrf", _) => Some("2026-01-01T00:00:00Z"),
                _ => None,
            };
            if let Some(date) = sample {
                run = date.parse().unwrap();
            }
            if matches!(m.id, "hirlam" | "fourcastnet-v1") {
                run = "2021-01-01T00:00:00Z".parse().unwrap();
            }
            if m.archive && m.provider == "CPTEC/INPE" {
                run = if m.id == "merge-era" {
                    "2020-01-01T00:00:00Z"
                } else {
                    "2026-07-01T00:00:00Z"
                }
                .parse()
                .unwrap();
            }
            if m.id == "nogaps" || m.id.ends_with("reforecast") || m.id.starts_with("20cr-") {
                run = "2005-01-01T00:00:00Z".parse().unwrap();
            }
            if (m.provider == "DWD" && !m.archive && m.id != "warnmos-long")
                || m.provider == "MeteoSwiss"
            {
                run = run.with_hour(12).unwrap();
            }
            if m.id == "cosmo-rea6" {
                run = "2018-01-01T00:00:00Z".parse().unwrap();
            }
            if m.id == "italy-seasonal" {
                run = day.and_hms_opt(0, 0, 0).unwrap().and_utc();
            }
            if m.id == "geos-s2s" {
                run = day.and_hms_opt(0, 0, 0).unwrap().and_utc();
                if day.to_string() == "2026-12-18" {
                    run = match product {
                        "atm-river" => "2026-11-27T00:00:00Z",
                        "subc" => "2026-12-12T00:00:00Z",
                        "pm25" => "2026-11-01T00:00:00Z",
                        _ => "2026-12-01T00:00:00Z",
                    }
                    .parse()
                    .unwrap();
                }
            }
            if day.to_string() == "2026-12-18" {
                // Some producers publish irregularly or hold only earlier runs.
                match m.id {
                    "geos-cf-ana" => run = "2026-12-17T00:00:00Z".parse().unwrap(),
                    "eagle" | "eagle-ens" => run = "2026-12-16T00:00:00Z".parse().unwrap(),
                    "ukmo-wis" | "wipps-it" | "cma-geps" | "cma-dust" => {
                        run = "2026-12-19T00:00:00Z".parse().unwrap()
                    }
                    "wrf-italy" | "moloch-aim" => run = "2026-12-16T00:00:00Z".parse().unwrap(),
                    "italy-subseasonal" => run = "2026-12-08T00:00:00Z".parse().unwrap(),
                    _ => {}
                }
            }
            if m.id == "hafs" {
                run = "2026-12-15T00:00:00Z".parse().unwrap();
            }
            let mut q = Query::new(m.id, run, m.first_lead(product)).product(product);
            if matches!(m.id, "wrf-cyprus" | "meander" | "focus-hu" | "inca-si") {
                match client.latest(&q, chrono::Utc::now(), 4, None, false).await {
                    Ok((latest, _)) => q = latest,
                    Err(e) => {
                        println!("{} {product} FAIL {e}", m.id);
                        return Some(false);
                    }
                }
            }
            if m.id == "hafs" {
                q.storm = "05s".into();
                if product == "hfsb" {
                    q.run = "2026-11-25T00:00:00Z".parse().unwrap();
                    q.storm = "96c".into();
                }
            }
            if product == "10-35" {
                q.run = "2005-01-05T00:00:00Z".parse().unwrap();
            }
            let mut status = String::new();
            let sources = q.resolve().unwrap();
            if indexed && !sources.iter().any(|s| s.index.is_some()) {
                return None;
            }
            for s in sources {
                if indexed {
                    if s.index.is_none() {
                        continue;
                    }
                    match client.inventory(std::slice::from_ref(&s)).await {
                        Ok((_, inv)) => {
                            status = format!("OK {} {} fields", s.name, inv.fields.len());
                            break;
                        }
                        Err(e) => status += &format!("{} {e:#} ", s.name),
                    }
                    continue;
                }
                match client.probe(&s).await {
                    Ok(a) => {
                        status = format!(
                            "OK {} {} bytes, ranges={}",
                            s.name,
                            a.bytes.unwrap_or(0),
                            a.ranges
                        );
                        break;
                    }
                    Err(e) => {
                        status += &format!("{} {e:#} ", s.name);
                    }
                }
            }
            tokio::time::sleep(
                Duration::milliseconds(if serial { 1000 } else { 400 })
                    .to_std()
                    .unwrap(),
            )
            .await;
            println!(
                "{:21} {product:22} {} f{:03} {status}",
                m.id,
                q.run.format(if q.run.minute() == 0 {
                    "%Y%m%d%H"
                } else {
                    "%Y%m%d%H%M"
                }),
                q.hour
            );
            Some(status.starts_with("OK"))
        }
    })
    .buffer_unordered(concurrency)
    .filter_map(std::future::ready)
    .collect::<Vec<_>>()
    .await;
    println!(
        "{}/{} probes succeeded",
        jobs.iter().filter(|x| **x).count(),
        jobs.len()
    );
    anyhow::ensure!(
        !jobs.is_empty() && jobs.iter().all(|v| *v),
        "empty selection or some probes failed"
    );
    Ok(())
}
