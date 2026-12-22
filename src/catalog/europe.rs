use super::*;

const DWD: &str = "https://opendata.dwd.de/weather/nwp/v1/m";
const WAVES: &str = "https://opendata.dwd.de/weather/maritime/wave_models";
const WAVE_FIELDS: List = &[
    "swh", "mwd", "tm10", "dd_10m", "sp_10m", "shts", "mdts", "mpts", "ppts", "shww", "mdww",
    "mpww", "ppww",
];
const ECMWF: &str = "https://www.ecmwf.int/en/forecasts/datasets/open-data";
const MET: &str = "https://thredds.met.no/thredds";
const UK: &str = "https://registry.opendata.aws/met-office-global-deterministic/";

pub(super) fn models() -> Vec<Model> {
    let mut v=vec![
        Model::new("ifs","Integrated Forecasting System 0.25°","ECMWF",ECMWF,&["oper","wave","enfo","waef","enfo-ep","waef-ep"],ecmwf).lead(360,3).aliases(&["ecmwf","hres","ifs-025"]).note("Deterministic oper and wave automatically select historical scda and scwv at 06 and 18 UTC. Ensemble enfo and waef. Filter ensemble records using number=N:. For ensemble statistics use -ep products with -f 240 or 360."),
        Model::new("ifs-04","Integrated Forecasting System 0.4 degree archive","ECMWF",ECMWF,
            &["oper","wave","enfo","waef","enfo-ep","waef-ep"],ecmwf)
            .aliases(&["ifs-0p4","ifs-0p4-beta"]).archived().lead(360,3)
            .note("January 2023 to February 2025. The deterministic runs end at 90 h for 06/18 UTC or 240 h for 00/12 UTC. Select oper or wave for the historical short-cutoff streams."),
        Model::new("ifs-01","Integrated Forecasting System 0.1°","ECMWF",ECMWF,&["oper-sfc","oper-pl","wave-sfc","enfo-sfc","enfo-pl","waef-sfc","enfo-ep-sfc","enfo-ep-pl","waef-ep-sfc"],ecmwf)
            .lead(360,3).aliases(&["ifs01","ifs-0p1","ecmwf-01"])
            .note("sfc selects surface fields, pl selects pressure levels. Ensemble statistics are in multi-step ep files ending at 240 or 360 hours. Use the index to select fields before downloading."),
        Model::new("aifs","AI Forecasting System Single","ECMWF",ECMWF,&["oper","wave"],ecmwf).lead(360,6).aliases(&["aifs-single","aifs_single"])
            .note("Older oper cycles resolve to the experimental AIFS archive. The public aifs-single GRIB files start at 2025022506."),
        Model::new("aifs-ens","AI Forecasting System Ensemble","ECMWF",ECMWF,&["enfo-cf","enfo-pf","waef-cf","waef-pf","enfo-ep","waef-ep"],ecmwf).lead(360,6).aliases(&["aifs_ens"]).note("cf is control. pf contains perturbed members. ep contains statistics with -f 240 or 360."),
        Model::new("arome-arctic","AROME Arctic","MET Norway",MET,&["det","det_vc","lagged_6_h_tracking"],norway).cycles(THREE).lead(0,1),
        Model::new("met-nordic","Nordic post-processed fields","MET Norway",MET,&["forecast","analysis"],norway).cycles(&[]).lead(0,1),
    ];
    for (id, title, end, step) in [
        ("cwam", "Coastal Wave Model North Sea and Baltic Sea", 78, 1),
        ("ewam", "European Wave Model", 78, 1),
        ("gwam", "Global Wave Model", 174, 3),
    ] {
        v.push(Model::new(id,title,"DWD",WAVES,WAVE_FIELDS,dwd_waves)
            .cycles(TWICE).lead(end,step)
            .note("One bzip2-compressed GRIB2 field per product and lead. Default swh is significant wave height. Short retention."));
    }
    let swiss = |id, name, products| {
        Model::new(id,name,"MeteoSwiss","https://opendatadocs.meteoswiss.ch/e-forecast-data/e2-e3-numerical-weather-forecasting-model",products,swiss)
        .options(&["variable"]).note("STAC search with temporary GRIB2 links. Default variable T_2M.")
    };
    v.extend([
        swiss("icon-ch1", "ICON Switzerland 1 km", &["ctrl", "perturbed"])
            .cycles(THREE)
            .lead(33, 1),
        swiss("icon-ch2", "ICON Switzerland 2 km", &["ctrl", "perturbed"])
            .cycles(SYNOPTIC)
            .lead(120, 1),
        swiss("kenda-ch1", "KENDA Switzerland analysis", &["ctrl"])
            .cycles(&[])
            .lead(0, 1),
    ]);
    for (id, name, hours) in [
        ("icon", "ICON Global", 180),
        ("icon-eu", "ICON Europe", 120),
        ("icon-d2", "ICON Germany", 48),
        ("icon-eps", "ICON Global Ensemble", 180),
        ("icon-eu-eps", "ICON Europe Ensemble", 120),
        ("icon-d2-eps", "ICON Germany Ensemble", 48),
        ("icon-d2-ruc", "ICON Germany Rapid Update", 14),
        ("icon-d2-ruc-eps", "ICON Germany Rapid Update Ensemble", 14),
        ("icon-art", "ICON Aerosols", 120),
        ("icon-art-eps", "ICON Aerosol Ensemble", 120),
        ("icon-art-eu", "ICON Europe Aerosols", 120),
        ("icon-art-eu-eps", "ICON Europe Aerosol Ensemble", 120),
        ("aicon", "AI-based ICON", 120),
    ] {
        let cycles = if id.contains("ruc") {
            &[][..]
        } else if id.starts_with("icon-d2") || id == "icon-eu" {
            THREE
        } else {
            SYNOPTIC
        };
        let options: List = if id.ends_with("-eps") {
            &["variable", "level", "member"]
        } else {
            &["variable", "level"]
        };
        v.push(Model::new(id,name,"DWD",DWD,&["grib2"],dwd).cycles(cycles).lead(hours,1).options(options)
            .note("Default T_2M. For pressure levels specify e.g. --variable T --level 850. Availability varies with parameter and cycle."));
    }
    for (id, name, product, cycles, max) in [
        (
            "ukv",
            "UK deterministic 2 km",
            "uk-deterministic-2km",
            &[][..],
            120,
        ),
        (
            "ukmo",
            "Global deterministic 10 km",
            "global-deterministic-10km",
            SYNOPTIC,
            168,
        ),
        ("mogreps-uk", "UK ensemble", "uk-ensemble", &[][..], 120),
        (
            "mogreps-g",
            "Global ensemble",
            "global-ensemble",
            SYNOPTIC,
            192,
        ),
    ] {
        let products: List = match product {
            "uk-ensemble" => &["uk-ensemble"],
            "global-ensemble" => &["global-ensemble"],
            "uk-deterministic-2km" => &["uk-deterministic-2km"],
            _ => &["global-deterministic-10km"],
        };
        v.push(
            Model::new(id, name, "Met Office", UK, products, uk)
                .cycles(cycles)
                .lead(max, 1)
                .options(&["variable"])
                .note("NetCDF. Default variable temperature_at_screen_level."),
        );
    }
    v
}

fn swiss(q: &Query) -> Result<Vec<Source>> {
    let kind = if q.model == "kenda-ch1" {
        "analysis"
    } else {
        "forecasting"
    };
    let var = if q.variable.is_empty() {
        "T_2M".into()
    } else {
        q.variable.to_ascii_uppercase()
    };
    let mut src = Source::new("meteoswiss", "https://data.geo.admin.ch/api/stac/v1/search");
    src.stac = Some(serde_json::json!({
        "collections":[format!("ch.meteoschweiz.ogd-{kind}-{}",q.model)],
        "forecast:reference_datetime":q.run.to_rfc3339_opts(chrono::SecondsFormat::Secs,true),
        "forecast:variable":var,
        "forecast:perturbed":q.product=="perturbed",
        "forecast:horizon":format!("P{}DT{:02}H00M00S",q.hour/24,q.hour%24)
    }));
    Ok(vec![src])
}

fn ecmwf(q: &Query) -> Result<Vec<Source>> {
    let (d, c, f, p) = (q.date(), q.cycle(), q.hour, q.product.as_str());
    let stamp = q.run_id();
    let run = stamp.as_str();
    ensure!(
        f <= 144 || f.is_multiple_of(6),
        "use 6-hour steps beyond 144 h"
    );
    let (model, resolution, p, level) = match q.model.as_str() {
        "ifs-01" => {
            let (product, level) = p.rsplit_once('-').context("missing IFS level type")?;
            ("ifs", "0p1", product, format!("-{level}"))
        }
        "ifs-04" => {
            ensure!(
                ("2023011800"..="2025022500").contains(&run),
                "the public 0.4 degree archive spans January 2023 through February 2025"
            );
            ("ifs", "0p4-beta", p, String::new())
        }
        "ifs" => {
            ensure!(
                run >= "2024013106",
                "0.25 degree data starts 2024013106, try ifs-04 for earlier runs"
            );
            ("ifs", "0p25", p, String::new())
        }
        "aifs" if run < "2025022506" => {
            ensure!(
                run >= "2024022806" && p == "oper",
                "the experimental AIFS archive starts 2024022806 with oper only"
            );
            ("aifs", "0p25", p, String::new())
        }
        "aifs" => ("aifs-single", "0p25", p, String::new()),
        id => (id, "0p25", p, String::new()),
    };
    let short = matches!(c.as_str(), "06" | "18");
    if model == "ifs" {
        let old_deterministic =
            matches!(p, "oper" | "wave") && (resolution == "0p4-beta" || run < "2024111206");
        let max = match (short, old_deterministic) {
            (true, true) => 90,
            (true, false) => 144,
            (false, true) => 240,
            (false, false) => 360,
        };
        ensure!(
            f <= max,
            "this IFS product and initialization end at {max} h"
        );
    }
    let (mut stream, kind) = match p {
        "enfo" | "waef" => (p, "ef"),
        _ => p.split_once('-').unwrap_or((p, "fc")),
    };
    ensure!(
        kind != "ep" || matches!(f, 240 | 360),
        "ensemble statistics files end at 240 or 360 hours"
    );
    // The dates below follow object keys. In particular the 06/18 UTC
    // streams changed in the public archive before the published cutoff.
    if model == "ifs" && short && run < "2026051206" {
        stream = match stream {
            "oper" => "scda",
            "wave" => "scwv",
            other => other,
        };
    }
    let folder = if model == "ifs" && run < "2024022806" {
        resolution.to_owned()
    } else {
        format!("{model}/{resolution}")
    };
    let path = format!("{d}/{c}z/{folder}/{stream}/{d}{c}0000-{f}h-{stream}-{kind}{level}");
    let mut bases = [
        ("ecmwf", "https://data.ecmwf.int/forecasts"),
        (
            "aws",
            "https://ecmwf-forecasts.s3.eu-central-1.amazonaws.com",
        ),
        ("google", "https://storage.googleapis.com/ecmwf-open-data"),
        (
            "azure",
            "https://ai4edataeuwest.blob.core.windows.net/ecmwf",
        ),
    ];
    if run < "2026051206" {
        bases.rotate_left(1);
    }
    Ok(bases
        .into_iter()
        .map(|(name, base)| {
            Source::new(name, format!("{base}/{path}.grib2")).index(format!("{base}/{path}.index"))
        })
        .collect())
}

fn dwd_waves(q: &Query) -> Result<Vec<Source>> {
    let id = &q.model;
    let field = &q.product;
    let run = q.run.format("%Y%m%d%H");
    let url = format!(
        "{WAVES}/{id}/grib/{}/{field}/{}_{}_{run}_{:03}.grib2.bz2",
        q.cycle(),
        id.to_ascii_uppercase(),
        field.to_ascii_uppercase(),
        q.hour
    );
    let mut src = Source::new("dwd", url).format(Format::Bzip2);
    src.single_message = true;
    Ok(vec![src])
}

fn dwd(q: &Query) -> Result<Vec<Source>> {
    let id = &q.model;
    let param = if q.variable.is_empty() {
        "T_2M".into()
    } else {
        q.variable.to_uppercase()
    };
    let level = if q.level.is_empty() {
        String::new()
    } else {
        let hpa = q
            .level
            .parse::<u32>()
            .context("pressure level must be in hPa")?;
        ensure!((1..=1100).contains(&hpa), "invalid pressure");
        format!("lvt1/100/lv1/{}/", hpa * 100)
    };
    let ens = if id.ends_with("-eps") {
        format!("e/{:02}/", q.member_id(1, 40)?)
    } else {
        String::new()
    };
    let run = q.run.format("%Y-%m-%dT%H");
    Ok(vec![Source::new(
        "dwd",
        format!(
            "{DWD}/{id}/p/{param}/{level}r/{run}%3A00/{ens}s/PT{:03}H00M.grib2",
            q.hour
        ),
    )])
}

fn norway(q: &Query) -> Result<Vec<Source>> {
    let (folder, field) = match q.model.as_str() {
        "arome-arctic" => (
            "aromearcticarchive",
            format!("arome_arctic_{}_2_5km", q.product),
        ),
        _ => ("metpparchive", format!("met_{}_1_0km_nordic", q.product)),
    };
    let path = q.run.format("%Y/%m/%d");
    let run = q.run.format("%Y%m%dT%HZ");
    Ok(vec![
        Source::new(
            "met",
            format!("{MET}/fileServer/{folder}/{path}/{field}_{run}.nc"),
        )
        .format(Format::Netcdf),
    ])
}

fn uk(q: &Query) -> Result<Vec<Source>> {
    let product = &q.product;
    let (bucket, dir) = if product.ends_with("ensemble") {
        (
            format!("met-office-{product}-model-data"),
            q.run.format("%Y/%m/%d/T%H00Z").to_string(),
        )
    } else {
        (
            "met-office-atmospheric-model-data".into(),
            q.run.format("%Y%m%dT%H00Z").to_string(),
        )
    };
    let valid = q.valid_time()?.format("%Y%m%dT%H00Z").to_string();
    let var = if q.variable.is_empty() {
        "temperature_at_screen_level"
    } else {
        &q.variable
    };
    Ok(vec![Source::new("aws",format!("https://{bucket}.s3.eu-west-2.amazonaws.com/{product}/{dir}/{valid}-PT{:04}H00M-{var}.nc",q.hour)).format(Format::Netcdf)])
}
