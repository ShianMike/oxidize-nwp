//! NOAA Air Resources Laboratory meteorological files. Archive
//! dates identify a container. Forecast leads select a file segment.
use super::*;
use chrono::Datelike;

pub(crate) const BUCKET: &str = "https://noaa-oar-arl-hysplit-pds.s3.amazonaws.com/";
pub(crate) const READY: &str = "https://www.ready.noaa.gov/data/";
const MIRROR: &str = "https://hysplit2.arl.noaa.gov/data/";
const ARCHIVE: &str = "https://www.ready.noaa.gov/archives.php";
const CURRENT: &str = "https://www.ready.noaa.gov/data/forecast/";

pub(super) fn models() -> Vec<Model> {
    let archive = |id, name, products| {
        Model::new(id, name, "NOAA ARL", ARCHIVE, products, resolve)
            .cycles(&[0])
            .lead(0, 1)
            .archived()
    };
    let forecast =
        |id, name, products| Model::new(id, name, "NOAA ARL", CURRENT, products, resolve);
    let mut precip = archive(
        "jma-precip-2011",
        "Japan precipitation analysis March 2011",
        &["precip"],
    )
    .cycles(&[])
    .note("Half-hourly GRIB2 analysis files, 11–31 March 2011. Use e.g. 201103110030.");
    precip.cycle_minutes = 30;
    vec![
        archive("armr-arl","Argentina ARMR sample",&["regional"]).cycles(&[12])
            .note("One 17-record regional case beginning 2008072912. The stored grid increment is rounded to 0.33 degrees."),
        archive("wrf-nardda","NARDDA WRF hourly subset",&["27km"]).cycles(&[]).aliases(&["nardda"])
            .note("Hourly from 1980. Compressed classic NetCDF. Use nc with a byte limit and native WRF dimensions."),
        archive("msm-2011","Japan Mesoscale Model March analyses",&["land","sst","hybrid"]).cycles(THREE)
            .note("11–31 March 2011. Three-hourly GRIB2. Use sparse reads for the large hybrid-level files."),
        precip,
        archive("ngm-arl","Nested Grid Model", &["ngm"]).aliases(&["ngm"])
            .note("1991–1997. Select a day for the semi-monthly file. Native sigma levels."),
        archive("edas-arl","Eta Data Assimilation System",&["40km","80km"]).aliases(&["edas"])
            .note("Semi-monthly. 40 km from December 2003 to January 2019. 80 km from 1997 to 2004."),
        archive("fnl-arl","Final hemispheric analyses",&["nh","sh"])
            .note("Semi-monthly polar grids, 1996–2006. Choose nh or sh."),
        archive("gdas-arl","Global Data Assimilation System",&["1p00","0p50"])
            .note("One-degree weekly files from December 2004. Half-degree daily files from September 2007 to June 2019."),
        archive("gfs-arl","Global Forecast System daily composites",&["0p25","0p25-v1"])
            .note("Current archive begins in June 2019. Use 0p25-v1 for earlier files, e.g. 2017010100."),
        archive("hrrr-arl","High Resolution Rapid Refresh composites",&["conus","conus-v1"]).cycles(SYNOPTIC)
            .note("Six-hour blocks with hourly grids. Use conus-v1 for 2015–2019 files."),
        archive("nam-arl","North American Mesoscale composites",&["12km","conus","ak","hi"])
            .note("Daily. Three-hour pressure grids for 12km, hourly model levels for the other domains."),
        archive("narr-arl","North American Regional Reanalysis",&["narr"])
            .note("1979–2019. A day selects its monthly file."),
        archive("reanalysis-arl","NCEP/NCAR Reanalysis",&["global"])
            .note("Monthly global grids from 1948. Select an exact UTC time with arl --time."),
        archive("rrfs-arl","Rapid Refresh Forecast System composites",&["conus","ak","hi","pr"]).cycles(SYNOPTIC)
            .note("From September 2026. Six-hour files for CONUS and Alaska. Daily files at 00 UTC for Hawaii and Puerto Rico."),
        archive("wrf27-arl","WRF 27 km retrospective",&["avg","inst"]).aliases(&["wrf27km"])
            .note("Daily files from 1980. Averaged and instantaneous fields."),
        archive("mm5-arl","MM5 METREX experiment",&["4km"]).aliases(&["mm5"])
            .note("1984 monthly files with half-hourly fields. Try 1984010100."),
        archive("cfsr-arl","CFSR October 1994 subset",&["global"])
            .note("Five daily files, 23–27 October 1994 only."),
        archive("wrf-costex","WRF COSTEX experiment",&["d03"]).cycles(&[18,14])
            .note("Three runs. Use 2010101818, 2010102118 or 2010102314."),
        archive("wrf-captex","WRF CAPTEX experiment",&["pbl1a"]).cycles(&[7,12,6])
            .note("Six September–October 1983 cases, e.g. 1983091807. Use native --cell column,row for this grid."),
        forecast("gfs-ready","GFS packed forecasts",&["0p25","1p00"]).lead(384,3)
            .note("Quarter degree in 24-hour files through hour 357. One degree every three hours through 240 then six hours through 384."),
        forecast("gefs-ready","GEFS packed ensemble forecasts",&["0p50"]).lead(360,3).options(&["member"])
            .note("Control 0 or perturbations 1–30. Three-hour steps to 240 hours, then six-hour steps."),
        forecast("hrrr-ready","HRRR packed forecasts",&["sigma","pressure"]).cycles(&[]).lead(18,1)
            .note("Hourly runs through hour 18. Sigma files grouped into six-hour blocks."),
        forecast("rrfs-ready","RRFS packed forecasts",&["conus","ak","hi","pr","na","firewx"]).lead(84,1)
            .note("CONUS, Alaska, Hawaii and Puerto Rico through hour 48. North America through 84. Moving fire weather nest hours 1–36."),
        forecast("refs-ready","Rapid Refresh ensemble packed forecasts",&["conus","ak","hi","pr"]).lead(35,1).options(&["member"])
            .note("Members 1–5. Hourly through 35 hours. CONUS and Alaska segments begin at hours 0, 6, 17 and 30."),
    ]
}

fn mirrors(path: &str, format: Format) -> Vec<Source> {
    [("ready", READY), ("arl", MIRROR)]
        .into_iter()
        .map(|(label, root)| Source::new(label, format!("{root}{path}")).format(format))
        .collect()
}

fn sources(path: &str, cloud: bool) -> Vec<Source> {
    if !cloud {
        return mirrors(path, Format::Arl);
    }
    let mut out = vec![Source::new("aws", format!("{BUCKET}{path}")).format(Format::Arl)];
    out.extend(mirrors(&format!("archives/{path}"), Format::Arl));
    out
}

fn resolve(q: &Query) -> Result<Vec<Source>> {
    let p = q.product.as_str();
    if q.model.ends_with("-ready") {
        let name = forecast_file(q)?;
        return Ok(sources(
            &format!("forecast/{}/hysplit.t{}z.{name}", q.date(), q.cycle()),
            false,
        ));
    }
    let d = q.date();
    let y = q.run.year();
    let mo = q.run.month();
    let ym = format!("{y}/{mo:02}");
    let stamp = q.run.format("%b%y").to_string().to_ascii_lowercase();
    let half = if q.run.day() <= 15 { 1 } else { 2 };
    let block = format!("{d}_{}-{:02}", q.cycle(), q.run.hour() + 5);
    let mut cloud = true;
    let range = |start, end| -> Result<()> {
        ensure!(
            (start..=end).contains(&(y * 100 + mo as i32)),
            "outside {} {p} archive months {start} to {end}",
            q.model
        );
        Ok(())
    };
    let path = match q.model.as_str() {
        "armr-arl" => {
            ensure!(
                q.run_id() == "2008072912",
                "ARMR sample begins at 2008072912"
            );
            cloud = false;
            "archives/argentina/MET_20080730.ARL".into()
        }
        "wrf-nardda" => {
            ensure!(y >= 1980, "NARDDA begins in 1980");
            let start = q.run.format("%Y-%m-%d_%H");
            let name =
                format!("archives/NARDDA/wrf-arp-uwor4-{y}/wrfout_d01_{start}_00_00-subset.gz");
            return Ok(mirrors(&name, Format::GzipNetcdf));
        }
        "msm-2011" | "jma-precip-2011" => {
            ensure!(
                ("20110311"..="20110331").contains(&d.as_str()),
                "JMA case dates 20110311 to 20110331 only"
            );
            let stamp = q.run.format("%Y%m%d%H%M");
            let path = match p {
                "land" | "sst" => {
                    let field = if p == "land" {
                        "land-surface"
                    } else {
                        "ocean_sst"
                    };
                    format!(
                        "MSM_Anl_Land_201103110000_201103312100/jma_ma_{field}_{stamp}.grib2.bin"
                    )
                }
                "hybrid" => {
                    format!("MSM_Anl_ModelZS/jma_ma_met_hybrid-coordinate_{stamp}.grib2.bin")
                }
                "precip" => format!(
                    "Precip/{}/Z__C_RJTD_{stamp}00_SRF_GPV_Ggis1km_Prr60lv_ANAL_grib2.bin",
                    q.run.day()
                ),
                _ => bail!("unknown JMA case product"),
            };
            return Ok(mirrors(&format!("archives/JMA/{path}"), Format::Grib));
        }
        "ngm-arl" => {
            range(199101, 199712)?;
            format!("ngm/{y}/ngm.{stamp}.00{half}")
        }
        "edas-arl" if p == "80km" => {
            range(199701, 200412)?;
            format!("edas/{y}/edas.subgrd.{stamp}.00{half}")
        }
        "edas-arl" => {
            range(200312, 201901)?;
            format!("edas40/{y}/edas.{stamp}.00{half}")
        }
        "fnl-arl" => {
            range(199601, 200612)?;
            format!("fnl/{y}/fnl.{p}.{stamp}.00{half}")
        }
        "gdas-arl" if p == "1p00" => {
            range(200412, 999912)?;
            let week = (q.run.day() - 1) / 7 + 1;
            format!("gdas1/{y}/gdas1.{stamp}.w{week}")
        }
        "gdas-arl" => {
            range(200709, 201906)?;
            format!("gdas0p5/{ym}/{d}_gdas0p5")
        }
        "gfs-arl" if p == "0p25-v1" => {
            range(201601, 201912)?;
            cloud = false;
            format!("archives/gfs0p25.v1/{ym}/{d}_gfs0p25")
        }
        "gfs-arl" => {
            range(201906, 999912)?;
            format!("gfs0p25/{ym}/{d}_gfs0p25")
        }
        "hrrr-arl" if p == "conus-v1" => {
            range(201506, 201907)?;
            format!("hrrr.v1/{ym}/hysplit.{d}.{}z.hrrra", q.cycle())
        }
        "hrrr-arl" => {
            range(201906, 999912)?;
            format!("hrrr/{ym}/{block}_hrrr")
        }
        "nam-arl" if p == "12km" => {
            range(200705, 202611)?;
            format!("nam12/{ym}/{d}_nam12")
        }
        "nam-arl" => {
            range(200903, 202611)?;
            let ext = match p {
                "ak" => ".AK",
                "hi" => ".HI",
                _ => "",
            };
            format!("nams/{ym}/{d}_hysplit.t00z.namsa{ext}")
        }
        "narr-arl" => {
            range(197901, 201912)?;
            format!("narr/{y}/NARR{y}{mo:02}")
        }
        "reanalysis-arl" => {
            range(194801, 999912)?;
            format!("reanalysis/{y}/RP{y}{mo:02}.gbl")
        }
        "rrfs-arl" => {
            range(202609, 999912)?;
            let file = if matches!(p, "hi" | "pr") { &d } else { &block };
            format!("rrfs/{ym}/{file}_rrfs.{}", p.to_ascii_uppercase())
        }
        "wrf27-arl" => {
            range(198001, 999912)?;
            format!("wrf27km/{p}/{ym}/wrfout_d01_{d}.ARL")
        }
        "mm5-arl" => {
            range(198401, 198412)?;
            cloud = false;
            format!("archives/mm5/Mm4a_{mo:02}")
        }
        "cfsr-arl" => {
            ensure!(
                ("19941023"..="19941027").contains(&d.as_str()),
                "CFSR sample dates 19941023 to 19941027 only"
            );
            cloud = false;
            format!("archives/cfsr/CFSR{d}.bin")
        }
        "wrf-costex" => {
            let id = match q.run_id().as_str() {
                "2010101818" => 1,
                "2010102118" => 2,
                "2010102314" => 3,
                _ => bail!("unknown COSTEX run"),
            };
            cloud = false;
            format!("archives/wrfarw/WRF_d03_costex{id}.ARL")
        }
        "wrf-captex" => {
            let id = match q.run_id().as_str() {
                "1983091807" => 1,
                "1983092512" => 2,
                "1983100207" => 3,
                "1983101412" => 4,
                "1983102507" => 5,
                "1983102906" => 7,
                _ => bail!("unknown CAPTEX run"),
            };
            cloud = false;
            format!("archives/wrfarw/aer_captex{id}_PBL1A.d02")
        }
        _ => bail!("unknown ARL archive"),
    };
    Ok(sources(&path, cloud))
}

fn forecast_file(q: &Query) -> Result<String> {
    let p = q.product.as_str();
    let h = q.hour;
    let member = |first: u16, last: u16| -> Result<u16> {
        if q.member.is_empty() {
            return Ok(first);
        }
        let m = q
            .member
            .parse::<u16>()
            .context("expected numeric ensemble member")?;
        ensure!(
            (first..=last).contains(&m),
            "member must be {first} to {last}"
        );
        Ok(m)
    };
    Ok(match q.model.as_str() {
        "gfs-ready" if p == "0p25" => {
            ensure!(h <= 357, "quarter-degree files end at 357 h");
            format!("gfs0p25f{:03}", h / 24 * 24)
        }
        "gfs-ready" => {
            ensure!(
                h <= 240 || h.is_multiple_of(6),
                "six-hour steps after hour 240"
            );
            if h <= 240 {
                "gfsf".into()
            } else {
                "gfslrf".into()
            }
        }
        "gefs-ready" => {
            ensure!(
                h <= 240 || h.is_multiple_of(6),
                "six-hour steps after hour 240"
            );
            let prefix = match h {
                0..=84 => "gefs",
                85..=240 => "gefsmrf",
                _ => "gefslrf",
            };
            let m = member(0, 30)?;
            format!("{prefix}.ge{}{m:02}", if m == 0 { "c" } else { "p" })
        }
        "hrrr-ready" if p == "sigma" => format!("hrrrf{:02}", h / 6 * 6),
        "hrrr-ready" => "hrrrpf".into(),
        "rrfs-ready" => {
            ensure!(
                h <= match p {
                    "na" => 84,
                    "firewx" => 36,
                    _ => 48,
                },
                "lead outside {p} forecast"
            );
            if matches!(p, "conus" | "ak") {
                format!("rrfsf{:02}.{p}", (h / 6 * 6).min(42))
            } else {
                format!("rrfs.{p}")
            }
        }
        "refs-ready" => {
            let m = member(1, 5)?;
            let start = match h {
                0..=5 => 0,
                6..=16 => 6,
                17..=29 => 17,
                _ => 30,
            };
            if matches!(p, "conus" | "ak") {
                format!("refsf{start:02}.{p}.m{m:03}")
            } else {
                format!("rrfs.{p}.m{m:03}")
            }
        }
        _ => bail!("unknown ARL forecast"),
    })
}
