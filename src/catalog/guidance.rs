//! NOAA numerical guidance and precipitation and land analyses.
use super::*;

const ROOT: &str = "https://nomads.ncep.noaa.gov/pub/data/nccf/com";
const GLMP: &str = "https://vlab.noaa.gov/web/mdl/gridded-lamp";
const LAND: &str = "https://www.emc.ncep.noaa.gov/emc/pages/numerical_forecast_systems/nldas.php";

pub(super) fn models() -> Vec<Model> {
    let entry = |id, name, products| {
        Model::new(
            id,
            name,
            "NOAA",
            "https://www.nco.ncep.noaa.gov/pmb/products/",
            products,
            resolve,
        )
    };
    let lamp =
        |id, name, products| Model::new(id, name, "NOAA", GLMP, products, resolve).cycles(&[]);
    let mut sub = lamp(
        "glmp-subh",
        "Gridded LAMP subhourly CONUS",
        &["15", "30", "45", "00"],
    )
    .lead(6, 1)
    .note(
        "UTC runs every 15 minutes. Product adds minutes to the lead hour. Leads 00:15 to 06:00.",
    );
    sub.cycle_minutes = 15;
    let land = |id, name, products| {
        Model::new(id,name,"NOAA",LAND,products,resolve)
        .cycles(&[]).lead(0,1).note("Delayed hourly files. Supply the file date and hour, typically 4 days ago. Land accumulations end at this hour.")
    };
    vec![
        entry("557ww", "557th Weather Wing global guidance", &["global"])
            .cycles(TWICE).lead(384,6).aliases(&["usaf-557ww"]),
        lamp("glmp","Gridded LAMP hourly guidance",&["conus","alaska"])
            .lead(38,1).note("Use the nominal UTC hour for the HH30 issuance."),
        lamp("glmp-fields","Gridded LAMP CONUS variable bundles",&["forecast","analysis"])
            .options(&["variable"]).lead(0,1).note("One variable across leads or at hour zero. Default t."),
        sub,
        entry("cip","Current Icing Product",&["3km"]).cycles(&[]).lead(0,1),
        entry("stage4","Stage IV precipitation analysis",&[
            "conus.01h","conus.06h","conus.24h","pr.01h","pr.06h","pr.24h","ak.06h","ak.24h"
        ]).aliases(&["st4"]).cycles(&[]).lead(0,1)
           .note("Use the accumulation end in UTC. Six-hour totals end at 00, 06, 12 and 18. Daily totals end at 12."),
        entry("ccpa","Climatology-Calibrated Precipitation Analysis",&["01h","03h","06h"])
            .cycles(&[]).lead(0,1).options(&["variable"])
            .note("Use the accumulation end in UTC. Select the grid with --variable, default 0p125."),
        entry("uvi","UV index guidance",&["uv","uvucs","noontime"])
            .cycles(&[12]).first(1).lead(120,1)
            .note("Noontime files use leads 24, 48, 72 and 96."),
        land("nldas","North American Land Data Assimilation forcing",&["force-a","force-b"]),
        land("nldas-mosaic","NLDAS Mosaic",&["land","streamflow"]),
        land("nldas-noah","NLDAS Noah",&["land","streamflow"]),
        land("nldas-sac","NLDAS Sacramento",&["land","streamflow"]),
        land("nldas-vic","NLDAS Variable Infiltration Capacity",&["land","streamflow"]),
    ]
}

pub(super) fn variables(id: &str, p: &str) -> List {
    match (id, p) {
        ("ccpa", _) => &["0p125", "0p5", "1p0", "hrap", "ndgd2p5", "ndgd5p0"],
        ("glmp-fields", "analysis") => &["t", "td", "cig", "sky", "vis", "wdir", "wgst", "wspd"],
        ("glmp-fields", _) => &[
            "t", "td", "cig", "cigp2", "cigp3", "cigp5", "sky", "vis", "visp2", "visp4", "visp5",
            "wdir", "wgst", "wspd",
        ],
        _ => &[],
    }
}

fn resolve(q: &Query) -> Result<Vec<Source>> {
    let (m, p, d, c, f) = (
        q.model.as_str(),
        q.product.as_str(),
        q.date(),
        q.cycle(),
        q.hour,
    );
    let path = match m {
        "557ww" => {
            return Ok(vec![
                Source::new(
                    "nomads",
                    format!("{ROOT}/557ww/prod/557ww.{d}/GLOBAL.grib2.{d}{c}.{f:04}"),
                )
                .idx(),
            ]);
        }
        "glmp" | "glmp-fields" | "glmp-subh" => {
            let file = match m {
                "glmp" => {
                    let region = if p == "alaska" { "ak" } else { "co" };
                    format!("t{c}30z.hourly.f{f:03}.{region}")
                }
                "glmp-fields" => {
                    let variable = central::code(q, "t")?;
                    let group = if p == "analysis" { "hr00" } else { "fcsts" };
                    format!("t{c}30z.{group}_{variable}.g.co")
                }
                _ => {
                    ensure!(f < 6 || p == "00", "GLMP subhourly leads end at 06:00");
                    format!("t{c}{:02}z.subh.f{f:02}{p}.co", q.run.minute())
                }
            };
            format!("glmp/prod/glmp.{d}/glmp.{file}.grib2")
        }
        "cip" => format!("cip/prod/cip.{d}/cip.t{c}z.3km.grib2"),
        "stage4" => {
            let (region, period) = p.split_once('.').context("invalid Stage IV product")?;
            let h = q.run.hour();
            ensure!(
                match period {
                    "24h" => h == 12,
                    "06h" => h.is_multiple_of(6),
                    _ => true,
                },
                "invalid Stage IV accumulation end for {period}"
            );
            format!("pcpanl/prod/pcpanl.{d}/st4_{region}.{d}{c}.{period}.grb2")
        }
        "ccpa" => {
            let grid = central::code(q, "0p125")?;
            let hours = p.trim_end_matches('h').parse::<u32>()?;
            ensure!(
                q.run.hour().is_multiple_of(hours),
                "invalid CCPA accumulation end for {p}"
            );
            // The 00 UTC directory also holds 19 through 23 UTC on the previous date.
            let end = q
                .run
                .checked_add_signed(Duration::hours(((24 - q.run.hour()) % 6).into()))
                .context("CCPA date overflow")?;
            format!(
                "ccpa/prod/ccpa.{}/ccpa.t{c}z.{p}.{grid}.conus.gb2",
                end.format("%Y%m%d/%H")
            )
        }
        "uvi" => {
            let file = if p == "noontime" {
                ensure!(
                    f <= 96 && f.is_multiple_of(24),
                    "noontime files require leads 24, 48, 72 or 96"
                );
                format!("uv.noontime.t12z.d{}", f / 24)
            } else {
                format!("{p}.t12z.grbf{f:02}")
            };
            format!("uvi/prod/uvi.{d}/{file}.grib2")
        }
        "nldas" => format!("nldas/prod/nldas.{d}/nldas.t12z.{p}.grb2f{c}"),
        _ => {
            let id = m.strip_prefix("nldas-").context("unknown NOAA guidance")?;
            let suffix = if p == "land" { "" } else { "STRM." };
            format!("nldas/prod/nldas.{d}/{id}.t12z.{suffix}grbf{c}")
        }
    };
    Ok(vec![Source::new("nomads", format!("{ROOT}/{path}"))])
}
