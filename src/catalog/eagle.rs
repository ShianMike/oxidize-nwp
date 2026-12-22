//! Experimental NOAA AI guidance. Operational AIGFS uses a separate service.
use super::*;

const DOCS: &str = "https://registry.opendata.aws/noaa-nws-graphcastgfs-pds/";
pub(crate) const ROOT: &str = "https://noaa-nws-graphcastgfs-pds.s3.amazonaws.com/";

pub(super) fn models() -> Vec<Model> {
    let entry =
        |id, name, products| Model::new(id, name, "NOAA", DOCS, products, resolve).lead(384, 6);
    vec![
        entry(
            "eagle",
            "EAGLE experimental deterministic forecast",
            &["sfc", "pres"],
        )
        .aliases(&["eagle-det"])
        .note("Experimental AIGFS feed. Publication can lag operational guidance."),
        entry("eagle-ens", "EAGLE experimental ensemble", &["sfc", "pres"])
            .options(&["member"])
            .note("Experimental AIGEFS members 0..30. Publication may lag by several days."),
        entry(
            "pmlgefs",
            "Prototype machine learning ensemble",
            &["forecast", "input"],
        )
        .archived()
        .options(&["member"])
        .note("Control 0 and members 1..30. Input files require lead 0. Try 2025121500."),
        entry("graphcastgfs", "GraphCast GFS", &["forecasts_13_levels"])
            .archived()
            .note(
                "Experimental archive. Forecast horizon varies by run. Try 2026050100 for day 16.",
            ),
    ]
}

fn resolve(q: &Query) -> Result<Vec<Source>> {
    let (d, c, p, f) = (q.date(), q.cycle(), q.product.as_str(), q.hour);
    let path = match q.model.as_str() {
        "eagle" => format!("aigfs.{d}/{c}/model/atmos/grib2/aigfs.t{c}z.{p}.f{f:03}.grib2"),
        "eagle-ens" => {
            let member = q.member_id(0, 30)?;
            format!(
                "EAGLE_ensemble/aigefs.{d}/{c}/mem{member:03}/model/atmos/grib2/aigefs.t{c}z.{p}.f{f:03}.grib2"
            )
        }
        "pmlgefs" => {
            let n = q.member_id(0, 30)?;
            let member = if n == 0 {
                "c00".to_owned()
            } else {
                format!("p{n:02}")
            };
            let prefix =
                format!("EAGLE_ensemble/pmlgefs.{d}/{c}/forecasts_13_levels_{member}_model_{n}");
            if p == "input" {
                ensure!(f == 0, "input files are only available at initialization");
                let file = format!("source-ge{member}_date-{d}{c}_res-0.25_levels-13_steps-2.nc");
                return Ok(vec![
                    Source::new("aws", format!("{ROOT}{prefix}/input/{file}"))
                        .format(Format::Netcdf),
                ]);
            }
            format!("{prefix}/pmlgefs{member}.t{c}z.pgrb2.0p25.f{f:03}")
        }
        "graphcastgfs" => format!("graphcastgfs.{d}/{c}/{p}/graphcastgfs.t{c}z.pgrb2.0p25.f{f:03}"),
        _ => bail!("unknown NOAA AI model"),
    };
    Ok(vec![Source::new("aws", format!("{ROOT}{path}")).idx()])
}
