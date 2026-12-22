//! Australian Bureau of Meteorology APS3, seasonal and wave archives at NCI.
use super::*;
use std::collections::BTreeMap;

const ROOT: &str = "https://thredds.nci.org.au/thredds/fileServer";
const DOCS: &str =
    "https://thredds.nci.org.au/thredds/catalog/catalogs/wr45/ops_aps3/ops_aps3.html";
const BOM: &str = "Bureau of Meteorology";
const GLOBAL: List = &["forecast", "analysis", "analysis-pl", "analysis-ml"];
const CITY: List = &[
    "forecast",
    "analysis",
    "analysis-pl",
    "analysis-ml",
    "forecast-10min",
    "forecast-10min-ml",
];
const CONTROL: List = &["control", "perturbed"];
const ENSEMBLE: List = &["control", "perturbed", "control-10min", "perturbed-10min"];

// One variable per file. Catalog lists are from the 2023-01-01 00 UTC
// directories. The limited-area models share lists except for North Queensland.
static FIELDS: LazyLock<BTreeMap<&'static str, Vec<&'static str>>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("access.json")).expect("invalid ACCESS field list")
});

const REGIONAL: &[(&str, &str)] = &[
    ("access-ad", "ACCESS-C Adelaide"),
    ("access-bn", "ACCESS-C Brisbane"),
    ("access-dn", "ACCESS-C Darwin"),
    ("access-nq", "ACCESS-C North Queensland"),
    ("access-ph", "ACCESS-C Perth"),
    ("access-sy", "ACCESS-C Sydney"),
    ("access-vt", "ACCESS-C Victoria and Tasmania"),
    ("access-bne", "ACCESS-CE Brisbane ensemble"),
    ("access-nqe", "ACCESS-CE North Queensland ensemble"),
    ("access-phe", "ACCESS-CE Perth ensemble"),
    ("access-sye", "ACCESS-CE Sydney ensemble"),
    ("access-vte", "ACCESS-CE Victoria and Tasmania ensemble"),
];

pub(super) fn models() -> Vec<Model> {
    let model = |id, title, products| {
        Model::new(id, title, BOM, DOCS, products, resolve)
            .lead(0, 1)
            .options(&["variable"])
            .archived()
    };
    let mut list=vec![
        model("access-g","ACCESS-G global",GLOBAL).aliases(&["access-global"])
            .note("APS3 archive. Four cycles daily. Forecast hours share one surface file per variable. Try 2023010100."),
        model("access-g-4003","ACCESS-G global archive 4003",GLOBAL)
            .note("Reduced field selection. Three-hourly forecast steps in one file. Try 2023010100."),
        model("access-ge","ACCESS-GE global ensemble",CONTROL).options(&["variable","member"])
            .note("Control or perturbations 1–17 at 00/12 UTC and 18–34 at 06/18 UTC. Try 2023010100.")
    ];
    for &(id, name) in REGIONAL {
        list.push(if id.ends_with('e') {
            model(id,name,ENSEMBLE).options(&["variable","member"])
              .note("Control or perturbations 1–11 at 00/12 UTC and 18–28 at 06/18 UTC. Hourly and ten-minute files. Try 2023010100.")
        } else {
            model(id,name,CITY).cycles(&[])
              .note("Hourly analyses and forecasts initialized at 00, 06, 12 and 18 UTC. Select steps within a file. Try 2023010100.")
        });
    }
    list.extend(seasonal_models());
    list.extend(wave_models());
    list
}

pub(super) fn variables(id: &str, p: &str) -> List {
    let family = group(id).unwrap_or(match id {
        "access-ge" => "global-ens",
        "access-g" => "global",
        "access-g-4003" => "4003",
        "access-nq" if p == "forecast-10min" => "nq",
        _ if id.ends_with('e') => "regional-ens",
        _ => "regional",
    });
    let p = match p {
        "control" | "perturbed" => "surface",
        "control-10min" | "perturbed-10min" => "10min",
        _ => p,
    };
    FIELDS
        .get(format!("{family}/{p}").as_str())
        .map_or(&[], Vec::as_slice)
}

pub(super) fn regional(id: &str) -> bool {
    REGIONAL.iter().any(|&(name, _)| name == id)
}

pub(super) fn product(id: &str, member: &str) -> Option<&'static str> {
    (id.ends_with('e')
        && (regional(id) || id == "access-ge")
        && !member.is_empty()
        && member.parse::<u16>().ok() != Some(0))
    .then_some("perturbed")
}

fn distribution(q: &Query) -> Result<String> {
    let suffix = if q.product.ends_with("-10min") {
        "/fcmm/sfc"
    } else {
        "/sfc"
    };
    let source = if q.product.starts_with("control") {
        ensure!(
            q.member.is_empty() || q.member.parse::<u16>() == Ok(0),
            "control accepts only member 0"
        );
        "cf".to_owned()
    } else {
        // The second pair of cycles continues the provider's numbering.
        let first = if q.run.hour().is_multiple_of(12) {
            1
        } else {
            18
        };
        let last = first + if q.model == "access-ge" { 16 } else { 10 };
        let n = if q.member.is_empty() {
            first
        } else {
            q.member.parse::<u16>()?
        };
        ensure!(
            (first..=last).contains(&n),
            "perturbed members at {} UTC are {first}..{last}",
            q.cycle()
        );
        format!("pf/{n:03}")
    };
    Ok(source + suffix)
}

fn resolve(q: &Query) -> Result<Vec<Source>> {
    let (id, p) = (q.model.as_str(), q.product.as_str());
    let (start, end) = match id {
        "access-g" | "access-ge" => (20200925, 20250630),
        "access-g-4003" => (20221107, 20250325),
        "access-nq" | "access-phe" => (20220506, 20230920),
        "access-nqe" => (20220525, 20230920),
        "access-sy" => (20200925, 20240517),
        _ if id.ends_with('e') => (20201030, 20230920),
        _ => (20200925, 20230920),
    };
    let day = q.date().parse::<u32>()?;
    ensure!(
        (start..=end).contains(&day) && !(id == "access-sy" && (20230921..20240515).contains(&day)),
        "outside the {id} APS3 archive ({start} to {end}, gaps possible)"
    );
    let folder = match p {
        "forecast" => "fc/sfc".into(),
        "analysis" => "an/sfc".into(),
        "analysis-pl" => "an/pl".into(),
        "analysis-ml" => "an/ml".into(),
        "forecast-10min" => "fcmm/sfc".into(),
        "forecast-10min-ml" => "fcmm/ml".into(),
        "control" | "perturbed" | "control-10min" | "perturbed-10min" => distribution(q)?,
        _ => bail!("unknown ACCESS product"),
    };
    let default = match p {
        "forecast-10min-ml" => "pressure",
        "analysis-pl" | "analysis-ml" => "air_temp",
        _ => "temp_scrn",
    };
    let var = central::code(q, default)?;
    ensure!(
        var != "dewpt_scrn_proxy" || p != "analysis" || q.run.hour().is_multiple_of(6),
        "dewpt_scrn_proxy is only available at synoptic hours"
    );
    let (model, version) = if id == "access-g-4003" {
        ("access-g", 4003)
    } else {
        (id, 1)
    };
    let stamp = q.run.format("%Y%m%d/%H00");
    let url = format!("{ROOT}/wr45/ops_aps3/{model}/{version}/{stamp}/{folder}/{var}.nc");
    Ok(vec![Source::new("nci", url).format(Format::Netcdf)])
}

// ACCESS-S2 uses different launch calendars for short and long forecasts.
// A date on the 14th or 15th is valid for the short runs, including members
// 1–3. Only the longer integrations have monthly averages.
const S2_DOCS: &str =
    "https://thredds.nci.org.au/thredds/catalog/catalogs/ux62/access-s2/access-s2.html";
fn seasonal_models() -> Vec<Model> {
    let times: List = &["monthly", "daily"];
    let model = |id, name, products| {
        Model::new(id, name, BOM, S2_DOCS, products, seasonal)
            .cycles(&[0])
            .lead(0, 1)
            .options(&["variable", "member"])
            .archived()
    };
    vec![
        model("access-s2","ACCESS-S2 atmospheric hindcasts",&["monthly","daily","hourly"])
        .aliases(&["access-s2-atmos"])
        .note("1981–2018 and a 2019–October 2020 extension. Hourly directory contains subdaily series. Check actual times. Default tas. Try 2005010100."),
        model("access-s2-calibrated","ACCESS-S2 calibrated hindcasts over Australia",times)
        .note("5 km grids over Australia, 1981–2018. Default pr. Try 2005010100."),
        model("access-s2-ocean","ACCESS-S2 ocean hindcasts",times)
        .note("Default sst file contains temp. Use --variable S for salinity or T for full ocean temperature and select deptht. Try 2005010100."),
        model("access-s2-ice","ACCESS-S2 sea ice hindcasts",times)
        .note("Default aice. Files use time, nj and ni axes. Try 2005010100.")
    ]
}

fn group(id: &str) -> Option<&'static str> {
    Some(match id {
        "access-s2" => "atmos",
        "access-s2-ocean" => "ocean",
        "access-s2-ice" => "ice",
        "access-s2-calibrated" => "calibrated",
        _ => return None,
    })
}

fn seasonal(q: &Query) -> Result<Vec<Source>> {
    use chrono::Datelike;
    let g = group(&q.model).context("unknown ACCESS-S2 model")?;
    let (component, default) = match g {
        "ocean" => ("raw_model/ocean", "sst"),
        "ice" => ("raw_model/ice", "aice"),
        "calibrated" => ("calibrated/atmos", "pr"),
        _ => ("raw_model/atmos", "tas"),
    };
    let date = q.run.date_naive();
    let extension = date.year() >= 2019;
    ensure!(
        date.year() >= 1981 && q.date().as_str() <= "20201026" && !(g == "calibrated" && extension),
        "outside the ACCESS-S2 hindcast archive (1981–2018, raw extension through 26 October 2020)"
    );
    let p = q.product.as_str();
    let monthly = p == "monthly";
    let m = if q.member.is_empty() {
        1
    } else {
        q.member
            .strip_prefix('e')
            .unwrap_or(&q.member)
            .parse::<u8>()?
    };
    let last = if monthly || extension { 3 } else { 9 };
    ensure!(
        (1..=last).contains(&m),
        "select ACCESS-S2 member 1..{last} for this date and product"
    );
    let d = date.day();
    let end = date
        .with_day(1)
        .unwrap()
        .checked_add_months(chrono::Months::new(1))
        .unwrap()
        .pred_opt()
        .unwrap()
        .day();
    let short = matches!(d, 1 | 14 | 15 | 16) || d + 1 >= end;
    let long = matches!(d, 1 | 6 | 11 | 16 | 21) || d + 7 >= end;
    let allowed = if extension {
        matches!(d, 1 | 6 | 11 | 16 | 21 | 26)
    } else if m > 3 {
        short
    } else {
        long || (!monthly && short)
    };
    ensure!(
        allowed,
        "no ACCESS-S2 {p} initialization on {date} for member {m}"
    );
    let code = central::code(q, default)?;
    let extra = if extension {
        ensure!(
            FIELDS
                .get(format!("extension-{g}/{p}").as_str())
                .is_some_and(|v| v.contains(&code)),
            "{code} is unavailable in the ACCESS-S2 extension"
        );
        "extension/"
    } else {
        ""
    };
    let freq = match p {
        "daily" => "d",
        "monthly" => "m",
        "hourly" => "h",
        _ => bail!("unknown ACCESS-S2 frequency"),
    };
    let suffix = match g {
        "ice" => "i",
        "ocean" => "o",
        "calibrated" => "aq5",
        _ => "a",
    };
    let stamp = q.date();
    let file = format!("{freq}{suffix}_{code}_{stamp}_e{m:02}.nc");
    let url =
        format!("{ROOT}/ux62/access-s2/{extra}hindcast/{component}/{code}/{p}/e{m:02}/{file}");
    Ok(vec![Source::new("nci", url).format(Format::Netcdf)])
}

const WAVE_DOCS: &str = "https://thredds.nci.org.au/thredds/catalog/rr6/waves/catalog.html";

fn wave_models() -> [Model; 2] {
    let model = |id, title, products| {
        Model::new(id, title, BOM, WAVE_DOCS, products, wave)
            .lead(0, 1)
            .cycles(TWICE)
            .archived()
    };
    [
        model("auswave-g", "AUSWAVE regional grids and spectra", &[
            "AIS.grid", "AUSA.grid", "FJ01.grid", "AIS.spec", "AUBR.spec", "AUBY.spec",
            "AUG4.spec", "AUNW.spec", "AUQD.spec", "AUSA.nest", "FJ01.spec", "POM1.spec", "WAXA.spec"
        ]).note("Preliminary research data. Select hs on a regular grid or efth by station. Try 2024120900."),
        model("auswave-nat", "AUSWAVE national mesh and spectra", &["NAT.msh", "NAT.spec"])
            .note("Preliminary research data. Select hs by node or efth by station. Try 2024120900."),
    ]
}

// Try the finer nested grid first. A group spanning Fiji and the wider
// Pacific can still use a single AIS file. The Pacific grid crosses 180°.
pub(crate) fn wave_grid(sites: &[(f64, f64)]) -> Option<&'static str> {
    [
        ("FJ01.grid", -21., 174., -15., 180.),
        ("AUSA.grid", -41., 129., -31., 142.),
        ("AIS.grid", -55., 165., 10., 265.),
    ]
    .into_iter()
    .find_map(|(name, s, w, n, e)| {
        sites
            .iter()
            .all(|&(lat, lon)| (s..=n).contains(&lat) && (w..=e).contains(&lon.rem_euclid(360.)))
            .then_some(name)
    })
}

fn wave(q: &Query) -> Result<Vec<Source>> {
    let date = q.date();
    ensure!(
        ("20230101"..="20241209").contains(&date.as_str()),
        "outside the AUSWAVE archive (20230101 to 20241209, gaps possible)"
    );
    let cycle = q.cycle();
    let name = &q.product;
    let url = format!("{ROOT}/rr6/waves/{date}/{cycle}00/{name}.{date}T{cycle}00Z.nc");
    Ok(vec![Source::new("nci", url).format(Format::Netcdf)])
}
