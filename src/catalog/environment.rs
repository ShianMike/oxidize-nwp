use super::*;

const NOMADS: &str = "https://nomads.ncep.noaa.gov/pub/data/nccf/com";
const WATER: List = &["channel_rt", "land", "reservoir", "terrain_rt"];

pub(super) fn models() -> Vec<Model> {
    let product = |id, name, products| {
        Model::new(
            id,
            name,
            "NOAA",
            "https://www.nco.ncep.noaa.gov/pmb/products/",
            products,
            resolve,
        )
    };
    vec![
        product("core", "Conventional Observation Reanalysis", &["anl", "f003"])
            .cycles(THREE).lead(3,3)
            .note("Ensemble mean. Use the reference hour printed on the file. Forecasts use 00, 06, 12 or 18 UTC."),
        product("dafs", "Domestic Aviation Forecast System", &["gtg.conus", "ifi.conus", "ifi.ak"])
            .cycles(&[]).lead(18,1)
            .note("Turbulence guidance starts at 0 h. In-flight icing starts at 1 h."),
        product("gtgn", "Graphical Turbulence Guidance Nowcast", &["00","15","30","45"])
            .cycles(&[]).lead(0,1).note("Product gives the minute of the hour."),
        product("rtofs", "Real-Time Ocean Forecast System", &["prog","diag","ice"])
            .cycles(&[0]).lead(192,1)
            .note("Global 2D surface NetCDF. Hourly to 72 h, then 3-hourly."),
        product("stofs", "Global Surge and Tide Operational Forecast System", &["conus.east","conus.west","alaska","guam","hawaii","northpacific","puertori"])
            .lead(180,1).note("Two-dimensional water levels by region."),
        product("petss", "Probabilistic Extra-Tropical Storm Surge", &["mean","min","max","e10","e20","e30","e40","e50","e90"])
            .lead(0,1).options(&["region"])
            .note("Hourly incremental storm tide, all leads. Regions con2p5km, con625m, ala3km, pr625m."),
        product("nwm", "National Water Model short range", WATER)
            .cycles(&[]).first(1).lead(18,1).aliases(&["nwm-short"]).note("CONUS NetCDF."),
        product("nwm-analysis", "National Water Model analysis", WATER)
            .cycles(&[]).lead(0,1).note("CONUS assimilation, current time."),
        product("nwm-medium", "National Water Model medium range", WATER)
            .first(1).lead(240,1).options(&["member"])
            .note("CONUS members 1..6. Member 1 up to 240 h, others to 204 h. Land and terrain every 3 h."),
        product("nwm-long", "National Water Model long range", &["channel_rt","land","reservoir"])
            .first(6).lead(720,6).options(&["member"]).note("CONUS members 1..4. Land daily."),
    ]
}

fn resolve(q: &Query) -> Result<Vec<Source>> {
    let (m, p, d, c, f) = (
        q.model.as_str(),
        q.product.as_str(),
        q.date(),
        q.cycle(),
        q.hour,
    );
    let base = |system: &str, path: String| {
        Source::new("nomads", format!("{NOMADS}/{system}/prod/{path}"))
    };
    let s = match m {
        "core" => {
            let synoptic = q.run.hour().is_multiple_of(6);
            ensure!(
                (p == "anl" && f == 0) || (p == "f003" && f == 3 && synoptic),
                "choose anl at hour 0 or f003 at hour 3 on a synoptic cycle"
            );
            let dir = q
                .run
                .checked_sub_signed(Duration::hours(if synoptic { 6 } else { 3 }))
                .context("reference time out of bounds")?;
            base(
                m,
                format!(
                    "core.{}/post/nceppost/core.t{c}z.pgb.ensmean.{p}.grib2",
                    dir.format("%Y%m%d/%H")
                ),
            )
            .idx()
        }
        "dafs" => {
            let (field, region) = p.split_once('.').context("invalid aviation product")?;
            base(
                m,
                format!("dafs.{d}/dafs.t{c}z.{field}.3km.{region}.f{f:03}.grib2"),
            )
            .idx()
        }
        "gtgn" => base(m, format!("gtgn.{d}/{c}/gtgn.t{c}{p}z.3km.grib2")),
        "rtofs" => {
            ensure!(
                f <= 72 || f.is_multiple_of(3),
                "RTOFS uses 3-hour steps beyond hour 72"
            );
            base(m, format!("rtofs.{d}/rtofs_glo_2ds_f{f:03}_{p}.nc")).format(Format::Netcdf)
        }
        "stofs" => base(
            m,
            format!("stofs_2d_glo.{d}/stofs_2d_glo.t{c}z.{p}.f{f:03}.grib2"),
        )
        .format(Format::FortranGrib),
        "petss" => {
            let region = q.area(&["con2p5km", "con625m", "ala3km", "pr625m"])?;
            base(
                m,
                format!("petss.{d}/petss.t{c}z.stormtide_{p}_1hr_inc_dat.{region}.grib2"),
            )
            .format(Format::FortranGrib)
        }
        "nwm" | "nwm-analysis" | "nwm-medium" | "nwm-long" => {
            let (kind, number) = match m {
                "nwm-analysis" => ("analysis_assim", None),
                "nwm-medium" => {
                    let n = q.member_id(1, 6)?;
                    ensure!(n == 1 || f <= 204, "NWM members 2..6 end at 204 h");
                    ensure!(
                        !matches!(p, "land" | "terrain_rt") || f.is_multiple_of(3),
                        "use 3-hour steps"
                    );
                    ("medium_range", Some(n))
                }
                "nwm-long" => {
                    ensure!(
                        p != "land" || f.is_multiple_of(24),
                        "land uses 24-hour steps"
                    );
                    ("long_range", Some(q.member_id(1, 4)?))
                }
                _ => ("short_range", None),
            };
            let (dir, field) = number.map_or_else(
                || (kind.to_owned(), p.to_owned()),
                |n| (format!("{kind}_mem{n}"), format!("{p}_{n}")),
            );
            let lead = if m == "nwm-analysis" {
                "tm00".to_owned()
            } else {
                format!("f{f:03}")
            };
            let path = format!("nwm.{d}/{dir}/nwm.t{c}z.{kind}.{field}.{lead}.conus.nc");
            return Ok(vec![
                Source::new(
                    "aws",
                    format!("https://noaa-nwm-pds.s3.amazonaws.com/{path}"),
                )
                .format(Format::Netcdf),
                base("nwm", path).format(Format::Netcdf),
            ]);
        }
        _ => bail!("unknown environmental forecast"),
    };
    Ok(vec![s])
}
