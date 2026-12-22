//! Date-based research archives. Product availability varies with field campaigns.
use super::*;

const DOCS: &str = "https://data.nssl.noaa.gov/thredds/catalog/customConfig/FRDD.html";
const ROOT: &str = "https://data.nssl.noaa.gov/thredds/fileServer/FRDD";

pub(super) fn models() -> Vec<Model> {
    let bundle = |id, name, products| {
        Model::new(id,name,"NOAA NSSL",DOCS,products,resolve)
            .lead(0,1).archived()
            .note("One multi-gigabyte tar per run. Use archive to inspect members with small byte ranges. Availability varies by year.")
    };
    vec![
        Model::new("href-members","HREF contributing forecasts, CONUS","NOAA NSSL",
            "https://data.nssl.noaa.gov/thredds/catalog/customConfig/FRDD/HREF.html",
            &["hiresw_conusarw","hiresw_conusfv3","hiresw_conusnssl","hrrr_ncep","nam_conusnest","hiresw_conusnmmb","fv3nest","fv3sar","hrrr_esrl"],resolve)
            .aliases(&["href"]).cycles(&[]).lead(60,1).archived()
            .note("Individual member files by their own initialization, no combined ensemble statistics. Try 2025010100 or 2019052000 for older experiments."),
        bundle("nssl-mpas","NSSL MPAS", &["mpasht2","mpasrn","mpasrn3","mpashn","mpasht","mpasrt"]),
        bundle("nssl-wrf","NSSL WRF", &["wrf","3km","1km"]).cycles(&[0,6]),
        bundle("nssl-fv3","NSSL FV3 limited area", &["fv3sar"]).cycles(&[0]),
    ]
}

fn resolve(q: &Query) -> Result<Vec<Source>> {
    let (p, h) = (q.product.as_str(), q.run.hour());
    let year = q.run.format("%Y");
    let stamp = q.run.format("%y%m%d%H");
    let (folder, suffix) = match q.model.as_str() {
        "href-members" => {
            let (interval, last) = match p {
                "hiresw_conusfv3" => (12, 60),
                "hrrr_ncep" => (1, if h.is_multiple_of(6) { 48 } else { 18 }),
                "nam_conusnest" => (6, 60),
                "hrrr_esrl" => (24, 36),
                "fv3nest" | "fv3sar" => (24, 60),
                _ => (12, 48),
            };
            ensure!(
                h.is_multiple_of(interval) && q.hour <= last,
                "invalid cycle or lead for {p}, every {interval} hours through {last} h"
            );
            let url = format!(
                "{ROOT}/HREF/{year}/{}/{p}_{}f{:03}.grib2",
                q.date(),
                q.run_id(),
                q.hour
            );
            return Ok(vec![Source::new("nssl", url)]);
        }
        "nssl-mpas" => {
            ensure!(
                p == "mpasht2" || h.is_multiple_of(12),
                "this MPAS configuration runs at 00 or 12 UTC"
            );
            ("NSSL-MPAS", format!("_{p}"))
        }
        "nssl-fv3" => ("FV3-NSSL", "_fv3sar".into()),
        "nssl-wrf" => {
            ensure!(
                h == if p == "1km" { 6 } else { 0 },
                "the 1 km nest runs at 06 UTC, other WRF runs at 00 UTC"
            );
            match p {
                "wrf" => ("NSSL-WRF", String::new()),
                "1km" => ("NSSL-WRF-1km", "_1km".into()),
                _ => ("NSSL-WRF-3km", "_3km".into()),
            }
        }
        _ => unreachable!(),
    };
    Ok(vec![
        Source::new(
            "nssl",
            format!("{ROOT}/{folder}/{year}/{stamp}{suffix}.tar"),
        )
        .format(Format::Tar),
    ])
}
