//! Met Éireann's hourly 2 km GRIB2 files, one parameter per object.
use super::*;

pub(crate) const ROOT: &str = "https://opendata2.met.ie/nwp/";
const LOCAL: List = &[
    "t2m", "td2m", "t0m", "tmax2m", "tmin2m", "rain", "tp", "cb", "lgt", "vis", "wdir10m", "ws10m",
    "fg10m",
];
const WIDE: List = &[
    "ws10m", "wdir10m", "fg10m", "q2m", "r2m", "tcc", "hcc", "mcc", "lcc", "pres", "prate", "rain",
    "z",
];

pub(super) fn models() -> Vec<Model> {
    let model = |id, name, products| {
        Model::new(id, name, "Met Éireann", ROOT, products, resolve)
            .cycles(&[])
            .lead(60, 1)
    };
    vec![
        model("harmonie-ie", "HARMONIE-AROME Ireland 2 km", LOCAL)
            .options(&["member"])
            .note("Control 0 every hour. Members 1–5 at 00 UTC, 6–10 at 01, through 26–30 at 05. Repeats every six hours. Only the control has tmax2m and tmin2m. Rain and total precipitation are accumulations."),
        model("harmonie-ie-wide", "HARMONIE-AROME Northeast Atlantic and Europe 2 km", WIDE)
            .note("Control only. The rain product is instantaneous on this grid."),
    ]
}

fn resolve(q: &Query) -> Result<Vec<Source>> {
    let member = q.member_id(0, 30)?;
    ensure!(
        member == 0 || !matches!(q.product.as_str(), "tmax2m" | "tmin2m"),
        "{} is available only on the control run (member 0)",
        q.product
    );
    let first = (q.run.hour() % 6) as u16 * 5 + 1;
    ensure!(
        member == 0 || (first..=first + 4).contains(&member),
        "at {} UTC choose member 0 or {first} through {}",
        q.cycle(),
        first + 4
    );
    let local = q.model == "harmonie-ie";
    let grid = if local {
        "49.8765_349.019_229x386x2000m"
    } else {
        "39.639_334.553_1909x1609x2000m"
    };
    let field = match q.product.as_str() {
        "t2m" => "instant_t_sfc_2",
        "td2m" => "instant_td_sfc_2",
        "t0m" => "instant_t_sfc_0",
        "rain" if local => "accum_rain_sfc_0",
        "tp" => "accum_tp_sfc_0",
        "cb" => "instant_cb_sfc_0",
        "lgt" => "instant_lgt_sfc_0",
        "vis" => "instant_vis_sfc_0",
        "wdir10m" => "instant_wdir_sfc_10",
        "ws10m" => "instant_ws_sfc_10",
        "fg10m" => "max_fg_sfc_10",
        "tmax2m" => "max_tmax_sfc_2",
        "tmin2m" => "min_tmin_sfc_2",
        "q2m" => "instant_q_sfc_2",
        "r2m" => "instant_r_sfc_2",
        "tcc" => "instant_tcc_sfc_2",
        "hcc" => "instant_hcc_sfc_0",
        "mcc" => "instant_mcc_sfc_0",
        "lcc" => "instant_lcc_sfc_0",
        "pres" => "instant_pres_sfc_0",
        "prate" => "instant_prate_sfc_0",
        "rain" => "instant_rain_sfc_0",
        "z" => "instant_z_sfc_0",
        _ => unreachable!(),
    };
    let run = q.run.format("%Y%m%d%H");
    let mut src = Source::new(
        "metie",
        format!(
            "{ROOT}{run}/mbr{member:03}/fc{run}00_{}_{field}_geo_{grid}.grib2",
            q.hour
        ),
    );
    src.single_message = true;
    src.expected_run = Some(q.run);
    Ok(vec![src])
}
