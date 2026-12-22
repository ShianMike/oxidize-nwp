use super::*;

pub(crate) const STORE: &str = "https://www.ncei.noaa.gov/oa/prod-model/";
const NAM: &str =
    "https://www.ncei.noaa.gov/products/weather-climate-models/north-american-mesoscale";
const GEFS: &str = "https://registry.opendata.aws/noaa-gefs-reforecast/";
const WAVE: &str = "https://registry.opendata.aws/noaa-wave-ensemble-reforecast/";
const RAP: &str = "https://www.ncei.noaa.gov/products/weather-climate-models/rapid-refresh-update";

pub(super) fn models() -> Vec<Model> {
    let mut list=vec![
        Model::new("gfs-ncei","GFS historical analyses and forecasts","NCEI","https://www.ncei.noaa.gov/products/weather-climate-models/global-forecast",
            &["0p50-anl","1p00-anl","1p00-fcst","0p50-fcst"],gfs)
            .archived().lead(384,3)
            .note("Analyses include 0, 3 and 6 h. The forecast collections have limited dates, e.g. 2023010100. Use discover ncei-store for availability."),
        Model::new("nam-ncei","North American Mesoscale archive","NCEI",NAM,&["218","218anl"],nam)
            .archived().lead(84,1)
            .note("12 km grid. Forecasts hourly through hour 36, then every three hours. Analysis hours 0, 1, 2, 3 and 6. Some historical files lack inventories. Try 2025010100."),
        Model::new("gefs-ncei","Global Ensemble Forecast System archive","NCEI","https://www.ncei.noaa.gov/oa/prod-model/index.html",
            &["a-1p00","b-1p00","a-2p50","b-2p50"],gefs)
            .archived().lead(384,6).options(&["member"])
            .note("Members 0..20. The 2.5 degree B grid uses 00 and 12 UTC, starting at hour 90. Try 2020090100. Coverage is sparse before May 2020 and ends in September 2020."),
        Model::new("eta-ncei","North American Eta","NCEI",NAM,&["meso-eta_212","meso-eta_211","meso-eta_215","meso-eta_218","early-eta_212"],eta)
            .archived().lead(60,3)
            .note("June 2003 to May 2005. Try 2004010100. Grid 211 uses six-hour leads. Early Eta and grid 211 use 00/12 UTC only. GRIB1 bulletins without inventories."),
        Model::new("era5","ECMWF Reanalysis 5","NSF NCAR","https://registry.opendata.aws/nsf-ncar-era5/",&["sfc","pl"],era5)
            .cycles(&[0]).lead(0,1).archived().options(&["variable"])
            .note("Surface files are monthly, pressure files daily. Native parameter codes, e.g. 128_167_2t (sfc) or 128_130_t (pl)."),
        Model::new("fourcastnet","FourCastNet GFS","NOAA","https://registry.opendata.aws/noaa-nws-fourcastnetgfs/",&["0p25"],fourcastnet)
            .aliases(&["fcngfs"]).archived().lead(240,6).note("Experimental archive, try 2025010100."),
        Model::new("gefs-reforecast","GEFS v12 reforecast","NOAA",GEFS,&["1-10","10-16","10-35"],reforecast)
            .aliases(&["gefs_reforecast"]).cycles(&[0]).lead(0,1).archived().options(&["member","variable"])
            .note("2000–2020, 00 UTC. Default tmp_2m, control. Select hours within the file by regex. Extended leads and members vary by date."),
        Model::new("gefs-wave-reforecast","GEFS v12 wave reforecast","NOAA",WAVE,&["global.0p25"],reforecast)
            .aliases(&["gefs_wave_reforecast"]).cycles(&[0]).lead(0,1).archived().options(&["member"])
            .note("2000–2019, 00 UTC. All leads per file. Use 0 for control."),
        Model::new("rap-ncei","Rapid Refresh historical","NCEI",RAP,&["130","252","130anl","252anl"],rapid)
            .aliases(&["rap_historical","rap_ncei"]).archived().cycles(&[]).lead(51,1)
            .note("130 is 13 km, 252 is 20 km. Analyses use leads 0 and 1. Try 2025010100."),
        Model::new("ruc","Rapid Update Cycle","NCEI",RAP,&["130anl","252anl","130","211","236","252"],rapid)
            .archived().cycles(&[]).lead(12,1).note("Historical analyses (130anl and 252anl) at 0 and 1 h. Forecasts for 211 and 236 in 2002-05 to 2005-07, 252 from 2009-11 and 130 from 2011-06 through 2012-05. Some cycles and leads are missing."),
    ];
    for (id, name) in [
        ("aurora", "Aurora"),
        ("pangu", "Pangu-Weather"),
        ("graphcast", "GraphCast"),
        ("fourcastnet-v2", "FourCastNet v2"),
    ] {
        list.push(
            Model::new(
                id,
                name,
                "NOAA / CIRA",
                "https://registry.opendata.aws/aiwp/",
                &["gfs", "ifs"],
                aiwp,
            )
            .cycles(TWICE)
            .lead(0, 1)
            .note(
                "Initial conditions from GFS or IFS. NetCDF file includes 0–240 h in 6-hour steps.",
            ),
        );
    }
    list.push(Model::new("fourcastnet-v1","FourCastNet v1 GFS reforecast","NOAA / CIRA","https://registry.opendata.aws/aiwp/",&["gfs"],aiwp)
        .aliases(&["fcn-v1"]).lead(0,1).archived()
        .note("September 2020 through October 2023. Try 2021010100. Some dates only have 00 and 12 UTC. All leads in one NetCDF file."));
    list
}

fn aiwp(q: &Query) -> Result<Vec<Source>> {
    let name = match q.model.as_str() {
        "aurora" => "AURO_v100",
        "pangu" => "PANG_v100",
        "graphcast" => "GRAP_v100",
        "fourcastnet-v2" => "FOUR_v200",
        "fourcastnet-v1" => {
            let stamp = q.run.format("%Y%m%d%H").to_string();
            ensure!(
                ("2020093000"..="2023103112").contains(&stamp.as_str()),
                "FourCastNet v1 archive spans 2020093000 to 2023103112 UTC"
            );
            "FOUR_v100"
        }
        _ => bail!("unknown AI model"),
    };
    let id = format!("{name}_{}", q.product.to_uppercase());
    let dir = q.run.format("%Y/%m%d");
    let run = q.run.format("%Y%m%d%H");
    Ok(vec![
        Source::new(
            "aws",
            format!(
                "https://noaa-oar-mlwp-data.s3.amazonaws.com/{id}/{dir}/{id}_{run}_f000_f240_06.nc"
            ),
        )
        .format(Format::Netcdf),
    ])
}

fn era5(q: &Query) -> Result<Vec<Source>> {
    use chrono::Datelike;
    let p = &q.product;
    let ym = q.run.format("%Y%m");
    let (start, end, default) = if p == "sfc" {
        let start = q.run.date_naive().with_day(1).context("invalid month")?;
        let end = start
            .checked_add_months(chrono::Months::new(1))
            .and_then(|d| d.pred_opt())
            .context("invalid month end")?;
        (start, end, "128_167_2t")
    } else {
        (q.run.date_naive(), q.run.date_naive(), "128_130_t")
    };
    let v = if q.variable.is_empty() {
        default
    } else {
        &q.variable
    };
    let grid = if matches!(v, "128_131_u" | "128_132_v") {
        "ll025uv"
    } else {
        "ll025sc"
    };
    let span = format!("{}00_{}23", start.format("%Y%m%d"), end.format("%Y%m%d"));
    let url = format!(
        "https://nsf-ncar-era5.s3.amazonaws.com/e5.oper.an.{p}/{ym}/e5.oper.an.{p}.{v}.{grid}.{span}.nc"
    );
    Ok(vec![Source::new("aws", url).format(Format::Netcdf)])
}

fn fourcastnet(q: &Query) -> Result<Vec<Source>> {
    let (d, c) = (q.date(), q.cycle());
    Ok(vec![Source::new("aws",format!("https://noaa-nws-fourcastnetgfs-pds.s3.amazonaws.com/fcngfs.{d}/{c}/fcngfs.t{c}z.pgrb2.0p25.f{:03}",q.hour)).idx()])
}
fn reforecast(q: &Query) -> Result<Vec<Source>> {
    let y = q.run.format("%Y").to_string();
    let d = q.date();
    let n = q.member_id(0, 10)?;
    let member = if n == 0 {
        "c00".into()
    } else {
        format!("p{n:02}")
    };
    if q.model == "gefs-wave-reforecast" {
        ensure!(
            ("2000"..="2019").contains(&y.as_str()),
            "choose a year from 2000 to 2019"
        );
        let url = format!(
            "https://noaa-nws-gefswaves-reforecast-pds.s3.amazonaws.com/GEFSv12/reforecast/{y}/{d}/gridded/gefs.wave.{d}.{member}.global.0p25"
        );
        return Ok(vec![
            Source::new("aws", format!("{url}.grib2")).index(format!("{url}.idx")),
        ]);
    }
    ensure!(
        ("2000"..="2020").contains(&y.as_str()),
        "choose a year from 2000 to 2020"
    );
    let v = if q.variable.is_empty() {
        "tmp_2m"
    } else {
        &q.variable
    };
    Ok(vec![Source::new("aws",format!("https://noaa-gefs-retrospective.s3.amazonaws.com/GEFSv12/reforecast/{y}/{d}00/{member}/Days:{}/{v}_{d}00_{member}.grib2",q.product)).idx()])
}

fn gfs(q: &Query) -> Result<Vec<Source>> {
    let analysis = q.product.ends_with("-anl");
    ensure!(
        !analysis || q.hour <= 6,
        "analysis directories contain only the first six hours"
    );
    let (grid, res) = if q.product.starts_with("0p50") {
        (4, "0.5")
    } else {
        (3, "1.0")
    };
    let folder = if analysis { "analysis" } else { "forecast" };
    let d = q.date();
    let stem = format!(
        "{}/{d}/gfs_{grid}_{d}_{}00_{:03}.grb2",
        q.run.format("%Y%m"),
        q.cycle(),
        q.hour
    );
    let mut sources = Vec::new();
    if analysis || grid == 3 {
        let collection = if !analysis {
            "003"
        } else if grid == 4 {
            "g4-anl"
        } else {
            "g3-anl"
        };
        sources.push(Source::new(
            "ncei",
            format!(
                "https://www.ncei.noaa.gov/thredds/fileServer/model-gfs-{collection}-files/{stem}"
            ),
        ));
    }
    let url =
        format!("{STORE}global-forecast-system/access/grid-00{grid}-{res}-degree/{folder}/{stem}");
    sources.push(Source::new("ncei-store", &url).index(format!("{url}.inv")));
    Ok(sources)
}

// NCEI's current and historical collections attach the index suffix
// differently. Historical indexes replace the GRIB extension.
fn archived_grib(stem: String, historical: bool, edition1: bool) -> Vec<Source> {
    let ext = if edition1 { "grb" } else { "grb2" };
    let url = format!("{stem}.{ext}");
    let index = if historical {
        format!("{stem}.inv")
    } else {
        format!("{url}.inv")
    };
    vec![Source::new("ncei-store", url).index(index)]
}

fn nam(q: &Query) -> Result<Vec<Source>> {
    let (d, c, f) = (q.date(), q.cycle(), q.hour);
    let ym = q.run.format("%Y%m");
    let analysis = q.product == "218anl";
    if analysis {
        ensure!(
            matches!(f, 0..=3 | 6),
            "NAM analyses support leads 0, 1, 2, 3 and 6"
        );
    } else {
        ensure!(
            f <= 36 || f.is_multiple_of(3),
            "NAM uses three-hour leads after hour 36"
        );
    }
    let historical = d.as_str() < "20200518";
    let prefix = if historical { "historical/" } else { "" };
    let folder = if analysis { "analysis" } else { "forecast" };
    let file = if analysis && historical {
        "namanl"
    } else {
        "nam"
    };
    let stem = format!(
        "{STORE}north-american-mesoscale-model/access/{prefix}{folder}/{ym}/{d}/{file}_218_{d}_{c}00_{f:03}"
    );
    Ok(archived_grib(
        stem,
        historical,
        analysis && d.as_str() < "20170406",
    ))
}

fn gefs(q: &Query) -> Result<Vec<Source>> {
    let (d, c, f) = (q.date(), q.cycle(), q.hour);
    let ym = q.run.format("%Y%m");
    let member = q.member_id(0, 20)?;
    let historical = d.as_str() < "20200523";
    let (group, res) = q.product.split_once('-').context("missing grid")?;
    let (grid, dir, first) = match res {
        "1p00" if historical => (3, "historical", "20180701"),
        "1p00" => (3, "1.0-degree-grid", "20200523"),
        "2p50" if group == "b" => (2, "2.5-degree-grid", "20200702"),
        "2p50" => (2, "2.5-degree-grid", "20200627"),
        _ => bail!("unknown GEFS resolution"),
    };
    ensure!(
        (first..="20200923").contains(&d.as_str()),
        "outside GEFS archive dates for this grid"
    );
    let stem = format!(
        "{STORE}global-ensemble-forecast-system/access/{dir}/{ym}/{d}/gens-{group}_{grid}_{d}_{c}00_{f:03}_{member:02}"
    );
    Ok(archived_grib(stem, historical, false))
}

fn eta(q: &Query) -> Result<Vec<Source>> {
    let (d, c, p, f) = (q.date(), q.cycle(), q.product.as_str(), q.hour);
    ensure!(
        ("20030602"..="20050525").contains(&d.as_str()),
        "Eta archive spans 20030602 to 20050525"
    );
    let main = matches!(c.as_str(), "00" | "12");
    ensure!(
        f <= 48 || (main && p != "early-eta_212"),
        "this Eta run ends at hour 48"
    );
    ensure!(
        p != "meso-eta_211" || f.is_multiple_of(6),
        "grid 211 uses six-hour leads"
    );
    let ym = q.run.format("%Y%m");
    let url = format!(
        "{STORE}north-american-mesoscale-model/access/historical/eta/{ym}/{d}/{p}_{d}_{c}00_{f:03}.grb"
    );
    let mut source = Source::new("ncei-store", url).format(Format::Wmo);
    source.expected_run = Some(q.run);
    Ok(vec![source])
}

fn rapid(q: &Query) -> Result<Vec<Source>> {
    let (d, c, p, f) = (q.date(), q.cycle(), q.product.as_str(), q.hour);
    let store = format!("{STORE}rapid-refresh/access/historical");
    if q.model == "ruc" && !p.ends_with("anl") {
        let (first, last) = match p {
            "211" | "236" => ("20020501", "20050705"),
            "252" => ("20091124", "20120501"),
            "130" => ("20110620", "20120501"),
            _ => bail!("unknown RUC forecast grid"),
        };
        ensure!(
            (first..=last).contains(&d.as_str()),
            "RUC grid {p} forecast archive spans {first} to {last}"
        );
        ensure!(
            p != "211" || f.is_multiple_of(3),
            "grid 211 forecasts use three-hour leads"
        );
        let folder = if p == "130" {
            "forecast-130-13km"
        } else {
            "forecast"
        };
        let file = if p == "211" { "ruc" } else { "ruc2" };
        let ym = q.run.format("%Y%m");
        let path = format!("{store}/{folder}/{ym}/{d}/{file}_{p}_{d}_{c}00_{f:03}");
        let ext = if p == "130" { "grb2" } else { "grb" };
        let format = if matches!(p, "211" | "236") {
            Format::Wmo
        } else {
            Format::Grib
        };
        return Ok(vec![
            Source::new("ncei", format!("{path}.{ext}"))
                .index(format!("{path}.inv"))
                .format(format),
        ]);
    }
    let (system, file) = if q.model == "ruc" {
        ("ruc", "ruc2anl")
    } else {
        ("rap", "rap")
    };
    ensure!(
        !p.ends_with("anl") || f <= 1,
        "analysis lead must be 0 or 1"
    );
    let ext = if system == "ruc" && p == "252anl" {
        "grb"
    } else {
        "grb2"
    };
    let grid = p.trim_end_matches("anl");
    let ym = q.run.format("%Y%m");
    let stem = format!("{ym}/{d}/{file}_{grid}_{d}_{c}00_{f:03}");
    let url =
        format!("https://www.ncei.noaa.gov/thredds/fileServer/model-{system}{p}/{stem}.{ext}");
    let mut sources = vec![Source::new("ncei", url)];
    if system == "ruc" {
        sources.push(
            Source::new("ncei-store", format!("{store}/analysis/{stem}.{ext}"))
                .index(format!("{store}/analysis/{stem}.inv")),
        );
    }
    Ok(sources)
}
