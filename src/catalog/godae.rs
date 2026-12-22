//! US Navy NAVGEM single-field archive. Level keys are decimal integers
//! in tenths of the published physical unit. Prefixes vary by field family.
use super::*;

pub(crate) const ROOT: &str =
    "https://nrlgodae1.nrlmry.navy.mil/ftp/outgoing/fnmoc/models/navgem_0.5/";
const SURFACE: List = &[
    "pres",
    "aero_asym_lw",
    "aero_asym_mw",
    "aero_asym_nir",
    "aero_asym_uv",
    "aero_asym_vis",
    "aero_concen_du",
    "aero_concen_sa",
    "aero_concen_sm",
    "aero_concen_su",
    "aero_extinct_lw",
    "aero_extinct_mw",
    "aero_extinct_nir",
    "aero_extinct_part",
    "aero_extinct_uv",
    "aero_extinct_vis",
    "aero_optdep",
    "aero_optdep_du",
    "aero_optdep_sa",
    "aero_optdep_sm",
    "aero_optdep_su",
    "aero_scatter_nir",
    "aero_scatter_uv",
    "aero_scatter_vis",
    "aero_vis_rng",
    "cape",
    "cld_wtr",
    "conv_prcp",
    "conv_prcp_03",
    "conv_prcp_06",
    "conv_prcp_12",
    "dwpt_dprs",
    "grnd_sea_temp",
    "grnd_wet",
    "ice_cvrg",
    "ir_flux",
    "ltnt_heat_flux",
    "prcp_h20",
    "rain_rate",
    "snsb_heat_flux",
    "snsb_ltnt_heat_flux",
    "snw_dpth",
    "sol_rad",
    "stab_prcp",
    "stab_prcp_03",
    "stab_prcp_06",
    "stab_prcp_12",
    "terr_ht",
    "ttl_heat_flux",
    "ttl_prcp",
    "ttl_prcp_03",
    "ttl_prcp_06",
    "ttl_prcp_12",
    "visib",
    "vpr_pres",
    "wnd_strs_ucmp",
    "wnd_strs_vcmp",
];
const PRESSURE: List = &[
    "air_temp",
    "abs_vort",
    "aero_concen_du",
    "aero_concen_sa",
    "aero_concen_sm",
    "aero_concen_su",
    "dwpt_dprs",
    "geop_ht",
    "rltv_hum",
    "rltv_vort",
    "vpr_pres",
    "wnd_ucmp",
    "wnd_vcmp",
    "wnd_vert_vel",
];
const LEVELS: &[u32] = &[
    4, 5, 7, 10, 20, 30, 40, 50, 70, 100, 200, 300, 500, 700, 1000, 1500, 2000, 2500, 3000, 3500,
    4000, 4500, 5000, 5500, 6000, 6500, 7000, 7500, 8000, 8500, 9000, 9250, 9500, 9750, 10000,
    10132,
];
pub(super) fn model_spec() -> Model {
    const PRODUCTS: List = &[
        "2m",
        "10m",
        "19.5m",
        "pressure",
        "surface",
        "msl",
        "freezing",
        "max-wind",
        "tropopause",
        "column",
        "low-cloud",
        "middle-cloud",
        "high-cloud",
        "visibility",
        "toa",
    ];
    const NOTES: &str = "One global 0.5 degree field per file. Pressure in hPa (default 500), visibility in metres (default 1000). Three-hour steps plus hourly 10 m winds through hour 9. Older cycles have fewer fields. Use discover godae YEAR/YYYYMMDDHH/.";
    Model::new(
        "navgem-godae",
        "NAVGEM half-degree field archive",
        "US Navy",
        ROOT,
        PRODUCTS,
        resolve,
    )
    .aliases(&["navgem_godae"])
    .cycles(TWICE)
    .lead(180, 1)
    .options(&["variable", "level"])
    .note(NOTES)
}

pub(super) fn variables(p: &str) -> List {
    match p {
        "2m" => &["air_temp", "rltv_hum"],
        "10m" => &["wnd_ucmp", "wnd_vcmp"],
        "19.5m" => &["wnd_ucmp", "wnd_vcmp", "peak_wnd_spd"],
        "pressure" => PRESSURE,
        "surface" => SURFACE,
        "msl" => &["pres_msl"],
        "freezing" => &["frz_ht"],
        "max-wind" => &["air_temp", "geop_ht", "pres", "wnd_ucmp", "wnd_vcmp"],
        "tropopause" => &["air_temp", "geop_ht", "pres"],
        "column" | "low-cloud" | "middle-cloud" | "high-cloud" => &["ttl_cld_cvr"],
        "visibility" => &["aero_vis_rng"],
        "toa" => &["ir_flux_up"],
        _ => &[],
    }
}

fn pressure(v: &str, s: &str) -> Result<u32> {
    let default = if v.starts_with("aero_concen_") {
        8500
    } else {
        5000
    };
    let level = if s.is_empty() {
        default
    } else {
        let (whole, tenth) = s.split_once('.').unwrap_or((s, "0"));
        ensure!(
            !whole.is_empty()
                && whole.bytes().all(|b| b.is_ascii_digit())
                && tenth.len() == 1
                && tenth.as_bytes()[0].is_ascii_digit(),
            "use hPa with up to one decimal place"
        );
        u32::from(whole.parse::<u16>()?) * 10 + u32::from(tenth.as_bytes()[0] - b'0')
    };
    let allowed = match v {
        "abs_vort" => [
            1000, 1500, 2000, 2500, 3000, 4000, 5000, 7000, 8500, 9250, 10000,
        ]
        .contains(&level),
        "rltv_vort" => [5000, 7000, 8500, 10000].contains(&level),
        "rltv_hum" | "wnd_vert_vel" => (100..=10000).contains(&level),
        x if x.starts_with("aero_concen_") => level >= 1000 && level != 7000,
        _ => true,
    };
    ensure!(
        allowed && LEVELS.contains(&level),
        "unsupported NAVGEM pressure level for {v}"
    );
    Ok(level)
}
fn resolve(q: &Query) -> Result<Vec<Source>> {
    let p = q.product.as_str();
    let vars = variables(p);
    let v = if q.variable.is_empty() {
        vars[0]
    } else {
        q.variable.as_str()
    };
    ensure!(
        vars.contains(&v),
        "unknown NAVGEM variable for {p}, see show navgem-godae"
    );
    ensure!(
        q.level.is_empty() || matches!(p, "pressure" | "visibility"),
        "level applies to pressure and visibility only"
    );
    let h = q.hour;
    ensure!(
        h.is_multiple_of(3) || (p == "10m" && h <= 9),
        "use three-hour leads or hourly 10 m winds through hour 9"
    );
    if p == "surface" && v.contains("prcp") {
        let step = if v.ends_with("_12") {
            12
        } else if v.ends_with("_06") {
            6
        } else {
            3
        };
        ensure!(
            h.is_multiple_of(step) && (h > 0 || v == "conv_prcp_06"),
            "invalid precipitation interval"
        );
    }
    let (kind, level) = match p {
        "2m" => (105, 20),
        "10m" => (105, 100),
        "19.5m" => (105, 195),
        "pressure" => (100, pressure(v, &q.level)?),
        "visibility" => {
            let m = if q.level.is_empty() {
                1000
            } else {
                q.level.parse::<u32>()?
            };
            ensure!(
                (1000..=18000).contains(&m) && m.is_multiple_of(1000),
                "use 1000 to 18000 metres in 1000 m steps"
            );
            (250, m * 10)
        }
        "surface" => (1, 0),
        "msl" => (102, 0),
        "freezing" => (4, 2731),
        "max-wind" => (6, 0),
        "tropopause" => (7, 0),
        "column" => (200, 0),
        "low-cloud" => (212, 0),
        "middle-cloud" => (222, 0),
        "high-cloud" => (232, 0),
        "toa" => (8, 0),
        _ => bail!("invalid NAVGEM product"),
    };
    let group = match v {
        "grnd_sea_temp" => "GCOM",
        "grnd_wet" | "terr_ht" => "GLND",
        "ice_cvrg" => "GOCN",
        _ => "GMET",
    };
    let (edition, ext) = if p == "toa" { (2, ".gr2") } else { (1, "") };
    let year = q.run.format("%Y");
    let cycle = q.run.format("%Y%m%d%H");
    let key = format!(
        "US058{group}-GR{edition}mdl.0018_0056_{h:03}00F0RL{cycle}_{kind:04}_{level:06}-000000{v}{ext}"
    );
    let mut source = Source::new("godae", format!("{ROOT}{year}/{cycle}/{key}"));
    source.single_message = true;
    Ok(vec![source])
}

#[test]
fn field_names_match_the_archive_layout() {
    let run = "2025-01-01T00:00:00Z".parse().unwrap();
    let q = Query::new("navgem_godae", run, 0);
    assert!(q.resolve().unwrap()[0].url.ends_with(
        "2025/2025010100/US058GMET-GR1mdl.0018_0056_00000F0RL2025010100_0105_000020-000000air_temp"
    ));
    assert!(
        q.clone()
            .product("pressure")
            .level("0.4")
            .resolve()
            .unwrap()[0]
            .url
            .ends_with("_0100_000004-000000air_temp")
    );
    assert!(
        q.clone()
            .product("pressure")
            .level("500.00")
            .resolve()
            .is_err()
    );
    assert!(
        q.clone()
            .product("pressure")
            .level("0.4")
            .variable("rltv_hum")
            .resolve()
            .is_err()
    );
    assert!(
        q.clone()
            .product("visibility")
            .level("1950")
            .resolve()
            .is_err()
    );
    assert!(
        q.clone()
            .product("surface")
            .variable("ice_cvrg")
            .resolve()
            .unwrap()[0]
            .url
            .contains("US058GOCN-GR1")
    );
    let one = Query::new("navgem-godae", run, 1);
    assert!(one.resolve().is_err());
    assert!(
        one.product("10m").resolve().unwrap()[0]
            .url
            .ends_with("_00100F0RL2025010100_0105_000100-000000wnd_ucmp")
    );
    assert!(
        q.product("toa").resolve().unwrap()[0]
            .url
            .ends_with("ir_flux_up.gr2")
    );
}
