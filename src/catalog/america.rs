use super::*;

pub(super) const ROOT: &str = "https://nomads.ncep.noaa.gov/pub/data/nccf/com";
const DOCS: &str = "https://www.nco.ncep.noaa.gov/pmb/products/";
const AREAS: List = &["conus", "ak", "hi", "pr"];
pub(super) const TIME_FIELDS: List = &[
    "chi200", "chi850", "cprat", "csdlf", "csdsf", "csusf", "dlwsfc", "dswsfc", "gflux", "icecon",
    "icethk", "ipv450", "ipv550", "ipv650", "lhtfl", "nddsf", "ocndt10c", "ocndt15c", "ocndt2",
    "ocndt20c", "ocndt25c", "ocndt28c", "ocndt5c", "ocnheat", "ocnmld", "ocnsal15", "ocnsal5",
    "ocnsild", "ocnslh", "ocnsst", "ocnt15", "ocntchp", "ocnu15", "ocnu5", "ocnv15", "ocnv5",
    "ocnvv55", "prate", "pressfc", "prmsl", "psi200", "psi850", "pwat", "q2m", "q500", "q700",
    "q850", "q925", "runoff", "shtfl", "snohf", "soilm1", "soilm2", "soilm3", "soilm4", "soilt1",
    "t1000", "t2", "t200", "t250", "t50", "t500", "t700", "t850", "tcdcclm", "tmax", "tmin",
    "tmp2m", "tmphy1", "tmpsfc", "ulwsfc", "ulwtoa", "uswsfc", "uswtoa", "vddsf", "vvel500",
    "weasd", "wnd1000", "wnd10m", "wnd200", "wnd250", "wnd500", "wnd700", "wnd850", "wnd925",
    "wndstrs", "z1000", "z200", "z500", "z700", "z850",
];

fn us(id: &'static str, name: &'static str, products: List) -> Model {
    Model::new(id, name, "NOAA", DOCS, products, resolve)
}

pub(super) fn models() -> Vec<Model> {
    vec![
        us("dustcs","HYSPLIT dust guidance",&["sfc","pbl","sfc-227","pbl-227"])
            .cycles(&[6,12]).lead(0,1).note("Hourly fields in one GRIB2 file. Use -227 for grid 227."),
        us("nsst","Real-time global sea surface temperature",&["0.083","0.083-awips","0.5"])
            .cycles(&[0]).lead(0,1).aliases(&["rtgssthr"]),
        us("seaice-analysis","NCEP sea ice analysis",&["grb","5min","engice","north12psg","northpsg","south12psg","southpsg"])
            .cycles(&[0]).lead(0,1),
        us(
            "gfs",
            "Global Forecast System",
            &[
                "pgrb2.0p25",
                "pgrb2.0p50",
                "pgrb2.1p00",
                "pgrb2b.0p25",
                "pgrb2b.0p50",
                "pgrb2b.1p00",
                "pgrb2full.0p50",
                "sfluxgrb",
                "goessimpgrb2.0p25",
                "pgrb2.0p25.anl",
                "pgrb2.0p50.anl",
                "pgrb2.1p00.anl",
                "atm",
                "sfc",
            ],
        )
        .note("Quarter-degree hourly through 120 h, then 3-hourly. atm and sfc are NetCDF."),
        us(
            "gdas",
            "Global Data Assimilation System",
            &["pgrb2.0p25", "pgrb2.1p00", "pgrb2.1p00.anl", "atm", "sfc", "sfluxgrb"],
        )
        .lead(9, 3),
        us("enkfgdas", "GDAS ensemble surface forecasts", &["sfc"])
            .aliases(&["enkf-gdas"]).lead(9,3).first(3).options(&["member"])
            .note("NetCDF surface fields. Members 1 through 80 at leads 3, 6 and 9 hours."),
        us(
            "gfs-wave",
            "GFS Wave",
            &[
                "global.0p25",
                "global.0p16",
                "arctic.9km",
                "atlocn.0p16",
                "epacif.0p16",
                "gsouth.0p25",
                "wcoast.0p16",
            ],
        )
        .aliases(&["gfswave", "gfs_wave"]),
        us(
            "gdas-wave",
            "GDAS Wave",
            &[
                "global.0p25",
                "global.0p16",
                "arctic.9km",
                "atlocn.0p16",
                "epacif.0p16",
                "gsouth.0p25",
                "wcoast.0p16",
            ],
        )
        .aliases(&["gdas_wave", "gdaswave"])
        .lead(9, 1),
        us(
            "gefs",
            "Global Ensemble Forecast System",
            &["atmos.5", "atmos.5b", "atmos.25"],
        )
        .lead(840, 3)
        .options(&["member"])
        .note("Use 0 (control), 1..30, avg or spr. Long leads depend on cycle and product. Half-degree pressure fields are split between atmos.5 and atmos.5b. Use grib --profile --gefs-pair for a single member across both files."),
        us("gefs-wave", "GEFS Wave", &["global.0p25"])
            .aliases(&["gefs_wave", "gefswave"])
            .lead(384, 3)
            .options(&["member"])
            .note("Use 0 (control), 1..30, avg or spr."),
        us("gefs-chem", "GEFS Aerosols", &["a2d_0p25", "a3d_0p50"])
            .aliases(&["gefs_chem", "gefs-aerosol"])
            .lead(120, 3),
        us(
            "naefs",
            "North American Ensemble Forecast System",
            &["avg", "spr", "mode", "10pt", "50pt", "90pt"],
        )
        .lead(384, 3)
        .first(3)
        .note("Bias-corrected half-degree ensemble statistics."),
        us(
            "aigfs",
            "Artificial Intelligence Global Forecast System",
            &["sfc", "pres"],
        )
        .lead(384, 6),
        us(
            "aigefs",
            "AI Global Ensemble Forecast System",
            &["sfc", "pres"],
        )
        .lead(384, 6)
        .options(&["member"])
        .note("Use 0 (control), 1..30, avg or spr."),
        us(
            "hgefs",
            "Hybrid Global Ensemble Forecast System",
            &["sfc.avg", "pres.avg", "sfc.spr", "pres.spr"],
        )
        .lead(384, 6),
        us(
            "hrrr",
            "High-Resolution Rapid Refresh",
            &["sfc", "prs", "nat", "subh"],
        )
        .cycles(&[])
        .lead(48, 1)
        .note("CONUS. Extended runs at 00, 06, 12 and 18 UTC."),
        us(
            "hrrr-ak",
            "High-Resolution Rapid Refresh Alaska",
            &["sfc", "prs", "nat", "subh"],
        )
        .aliases(&["hrrrak", "hrrr_alaska", "hrrr-alaska"])
        .cycles(THREE)
        .lead(48, 1),
        us(
            "rap",
            "Rapid Refresh",
            &[
                "awp130pgrb",
                "awp130bgrb",
                "awp252pgrb",
                "awp252bgrb",
                "awp236pgrb",
                "awp200",
                "awp242",
                "awp243",
                "awip32",
                "wrfprs",
                "wrfnat",
                "wrfmsl",
            ],
        )
        .cycles(&[])
        .lead(51, 1),
        us(
            "nam",
            "North American Mesoscale",
            &[
                "awphys",
                "awip12",
                "awip32",
                "conusnest.hires",
                "alaskanest.hires",
                "hawaiinest.hires",
                "priconest.hires",
                "firewxnest.hires", "afwaca", "afwahi", "awak3d", "awip20", "awip3d",
                "awipak", "awiphi", "awp211", "awp242", "bgrd3d", "bgrdsf", "goes218",
                "goes221", "goes243", "grbgrd",
            ],
        )
        .lead(84, 1)
        .archived_through("2026-11-03T06:00:00Z".parse().unwrap())
        .note("AWS archive through the 2026-11-03 06Z run (NOAA SCN 26-47). Fire weather to 36 h, other nests to 60 h. Lead spacing depends on product."),
        us(
            "hiresw",
            "High Resolution Window Guam",
            &["arw_2p5km", "fv3_2p5km", "arw_5km", "fv3_5km"],
        )
        .cycles(TWICE)
        .lead(48, 1),
        us(
            "rrfs",
            "Rapid Refresh Forecast System",
            &["2dfld", "prslev", "subh"],
        )
        .cycles(&[])
        .lead(84, 1)
        .options(&["region"])
        .note("Regions conus, ak, hi, pr, na. North America has no subh."),
        Model::new("rrfs-retro", "RRFS retrospective forecasts", "NOAA",
            "https://registry.opendata.aws/noaa-rrfs/", &["prslev"], resolve)
            .archived().lead(84,1).options(&["region"])
            .note("July 2023, 8 January to 8 February 2024 and 2 to 31 May 2024. Regions conus, ak, hi and pr. Partial first days."),
        us("rrfs-firewx", "RRFS fire weather nest 1.5 km", &["2dfld","prslev"])
            .lead(36,1)
            .note("Movable Lambert grid. Check coverage for the requested run."),
        us("rrfs-awips", "RRFS North America AWIPS subset 3 km", &["2dfld"])
            .lead(84,3)
            .note("Every three hours through 60 h, then six-hourly."),
        us("rrfs-ens", "RRFS ensemble members", &["2dfld", "prslev"])
            .aliases(&["rrfsens"])
            .lead(60, 1)
            .options(&["member", "region"])
            .note("Members 1..5, regions conus, ak, hi, pr."),
        us(
            "refs",
            "Regional Ensemble Forecast System",
            &[
                "mean", "avrg", "eas", "ffri", "lpmm", "pmmn", "prob", "sprd",
            ],
        )
        .first(1)
        .lead(60, 1)
        .options(&["region"])
        .note("Regions conus, ak, hi, pr. ffri is CONUS only."),
        us("nbm", "National Blend of Models", &["core", "qmd"])
            .aliases(&["blend"])
            .cycles(&[])
            .lead(264, 1)
            .first(1)
            .options(&["region"])
            .note("Regions co, ak, hi, pr, gu, oc, global. Availability depends on cycle."),
        us("rtma", "Real-Time Mesoscale Analysis", &["anl", "err", "ges", "pcp"])
            .aliases(&["rtma2p5"])
            .cycles(&[])
            .lead(0, 1)
            .options(&["region"])
            .note("Regions conus, ak, hi, pr, gu. Precipitation is CONUS only."),
        us("rtma-ru", "Rapid Update RTMA", &["anl", "ges"])
            .aliases(&["rtma_ru", "rtma2p5_ru"])
            .cycles(&[])
            .lead(0, 1)
            .options(&["level"])
            .note("Set --level to minute 00, 15, 30 or 45."),
        us("urma", "Unrestricted Mesoscale Analysis", &["anl", "err", "ges", "pcp_01", "pcp_01_mask", "pcp_06", "pcp_06_mask"])
            .aliases(&["urma2p5"])
            .cycles(&[])
            .lead(0, 1)
            .options(&["region"])
            .note("Regions conus, ak, hi, pr. CONUS precipitation uses the expanded grid by default. Six-hour products end at synoptic times."),
        us(
            "hafs",
            "Hurricane Analysis and Forecast System",
            &["hfsa", "hfsb"],
        )
        .aliases(&["hurricane"])
        .lead(126, 3)
        .options(&["storm", "region"])
        .note(
            "Requires --storm such as 05s. Regions storm.atm, parent.atm, storm.sat, parent.sat.",
        ),
        us(
            "cfs",
            "Climate Forecast System v2",
            &["pgb", "flx", "ocn", "ipv", "spl"],
        )
        .aliases(&["cfsv2"])
        .lead(6600, 6)
        .options(&["member"])
        .note("6-hourly forecast, members 1..4. Horizon varies by member."),
        us("cfs-time", "Climate Forecast System v2 time series", &["daily"])
            .lead(0,1)
            .options(&["member","variable"])
            .note("One file per variable and member (1..4). Default tmp2m. The daily file contains multiple times, e.g. six-hour leads for tmp2m. Select times in the inventory."),
        us("cfs-monthly", "Climate Forecast System v2 monthly means", &["pgbf","flxf","ipvf","ocnf","ocnh"])
            .lead(7344, 6)
            .options(&["member","level"])
            .note("Lead selects a UTC calendar month, from initialization month through +9 months. Optional --level 00Z, 06Z, 12Z or 18Z selects a time of day."),
        us(
            "aqm",
            "Air Quality Model",
            &[
                "ave_1hr_o3",
                "ave_1hr_pm25",
                "ave_8hr_o3",
                "ave_1hr_o3_bc",
                "ave_1hr_pm25_bc",
            ],
        )
        .cycles(&[6, 12])
        .lead(0, 1)
        .options(&["region"])
        .note("All lead times per file. Grids 227, 196 or 198."),
        us(
            "glwu",
            "Great Lakes Wave Unstructured",
            &[
                "grlc_2p5km",
                "grlc_2p5km_lc",
                "grlc_2p5km_sr",
                "grlc_2p5km_lc_sr",
                "grlr_500m",
                "grlr_500m_lc",
            ],
        )
        .lead(0, 1)
        .cycles(&[1, 7, 13, 19])
        .note("All lead times per file."),
        Model::new(
            "navgem",
            "Navy Global Environmental Model",
            "US Navy",
            DOCS,
            &["global"],
            resolve,
        )
        .lead(180, 3)
        .aliases(&["navgem_nomads"]),
        Model::new(
            "nogaps",
            "Navy Operational Global Atmospheric Prediction",
            "US Navy",
            NCEI,
            &[
                "058_240", "058_056", "008_240", "028_240", "041_240", "078_240", "110_240",
            ],
            resolve,
        )
        .lead(0, 1)
        .aliases(&["nogaps_ncei"])
        .archived()
        .note("Archived GRIB1 analyses, e.g. 2005010100. Product availability varies."),
        Model::new(
            "fens-wave",
            "Fleet Numerical Ensemble Wave",
            "US Navy",
            DOCS,
            &["global"],
            resolve,
        )
        .cycles(TWICE)
        .options(&["member"])
        .lead(384, 3)
        .note("Members 0..20."),
    ]
}

const NCEI: &str =
    "https://www.ncei.noaa.gov/data/navy-operational-atmostpheric-prediction-system/access";
fn aws(bucket: &str, path: &str) -> Source {
    Source::new("aws", format!("https://{bucket}.s3.amazonaws.com/{path}")).idx()
}
fn nomads(system: &str, path: &str) -> Source {
    Source::new("nomads", format!("{ROOT}/{system}/prod/{path}")).idx()
}
fn mirrors(bucket: &str, system: &str, path: &str) -> Vec<Source> {
    let mut list = vec![aws(bucket, path)];
    let google = match bucket {
        "noaa-gfs-bdp-pds" => Some("global-forecast-system"),
        "noaa-hrrr-bdp-pds" => Some("high-resolution-rapid-refresh"),
        _ => None,
    };
    if let Some(g) = google {
        list.push(
            Source::new(
                "google",
                format!("https://storage.googleapis.com/{g}/{path}"),
            )
            .idx(),
        );
    }
    list.push(nomads(system, path));
    list
}
fn atmos(q: &Query) -> Result<Vec<Source>> {
    let (d, c, f, p, m) = (
        q.date(),
        q.cycle(),
        q.hour,
        q.product.as_str(),
        q.model.as_str(),
    );
    let netcdf = matches!(p, "atm" | "sfc");
    let path = if let Some(id) = m.strip_suffix("-wave") {
        format!("{id}.{d}/{c}/wave/gridded/{id}wave.t{c}z.{p}.f{f:03}.grib2")
    } else {
        let suffix = if m == "gfs" && p == "sfc" && f == 0 {
            "sfcanl.nc".into()
        } else if p == "sfluxgrb" {
            format!("sfluxgrbf{f:03}.grib2")
        } else if netcdf {
            format!("{p}f{f:03}.nc")
        } else if p.ends_with(".anl") {
            ensure!(f == 0, "analyses require forecast hour 0");
            p.to_owned()
        } else {
            if !p.contains("0p25") {
                ensure!(f.is_multiple_of(3), "this grid is 3-hourly");
            }
            format!("{p}.f{f:03}")
        };
        let dir = if q.date().as_str() < "20210323" {
            ""
        } else {
            "atmos/"
        };
        format!("{m}.{d}/{c}/{dir}{m}.t{c}z.{suffix}")
    };
    ensure!(
        f <= 120 || f.is_multiple_of(3),
        "use 3-hour steps beyond 120 h"
    );
    let mut list = mirrors("noaa-gfs-bdp-pds", "gfs", &path);
    if netcdf {
        for s in &mut list {
            s.index = None;
            s.format = Format::Netcdf;
        }
    }
    Ok(list)
}

fn gefs(q: &Query) -> Result<Vec<Source>> {
    let (d, c, f, p, m) = (
        q.date(),
        q.cycle(),
        q.hour,
        q.product.as_str(),
        q.model.as_str(),
    );
    let wave = m == "gefs-wave";
    let member = match q.member.as_str() {
        "avg" | "mean" => if wave { "mean" } else { "avg" }.into(),
        "spr" | "spread" => if wave { "spread" } else { "spr" }.into(),
        "c00" => "c00".into(),
        value => {
            let v = value.strip_prefix('p').unwrap_or(value);
            let n = if v.is_empty() {
                0
            } else {
                v.parse::<u16>().context("invalid GEFS member")?
            };
            ensure!(n <= 30, "member must be between 0 and 30");
            if n == 0 {
                "c00".into()
            } else {
                format!("p{n:02}")
            }
        }
    };
    let file = match m {
        "gefs-wave" => format!("wave/gridded/gefs.wave.t{c}z.{member}.{p}.f{f:03}.grib2"),
        "gefs-chem" => format!(
            "chem/{}/gefs.chem.t{c}z.{p}.f{f:03}.grib2",
            if p == "a2d_0p25" {
                "pgrb2ap25"
            } else {
                "pgrb2ap5"
            }
        ),
        _ => {
            ensure!(
                f <= 240 || f.is_multiple_of(6),
                "GEFS leads after hour 240 use 6-hour steps"
            );
            let (dir, grid) = match p {
                "atmos.25" => ("pgrb2sp25", "pgrb2s.0p25"),
                "atmos.5b" => ("pgrb2bp5", "pgrb2b.0p50"),
                _ => ("pgrb2ap5", "pgrb2a.0p50"),
            };
            format!("atmos/{dir}/ge{member}.t{c}z.{grid}.f{f:03}")
        }
    };
    Ok(mirrors(
        "noaa-gefs-pds",
        "gens",
        &format!("gefs.{d}/{c}/{file}"),
    ))
}

fn resolve(q: &Query) -> Result<Vec<Source>> {
    let (d, c, f, p, m) = (
        q.date(),
        q.cycle(),
        q.hour,
        q.product.as_str(),
        q.model.as_str(),
    );
    let mut list = match m {
        "dustcs" => {
            let (level, grid) = p.strip_suffix("-227").map_or((p, ""), |s| (s, "_227"));
            vec![Source::new(
                "nomads",
                format!("{ROOT}/hysplit/prod/dustcs.{d}/dustcs.t{c}z.{level}.1hr{grid}.grib2"),
            )]
        }
        "nsst" => vec![nomads(
            "nsst",
            &format!("nsst.{d}/rtgssthr_grb_{}.grib2", p.replace('-', "_")),
        )],
        "seaice-analysis" => {
            let stem = match p {
                "5min" => "seaice.t00z.5min.grb".into(),
                "engice" => "engice.t00z.grb".into(),
                _ => format!("seaice.t00z.{p}"),
            };
            vec![Source::new(
                "nomads",
                format!("{ROOT}/seaice_analysis/prod/seaice_analysis.{d}/{stem}.grib2"),
            )]
        }
        "gfs" | "gfs-wave" | "gdas-wave" | "gdas" => return atmos(q),
        "gefs" | "gefs-wave" | "gefs-chem" => return gefs(q),
        "enkfgdas" => {
            let n = q.member_id(1, 80)?;
            let path = format!("enkfgdas.{d}/{c}/atmos/mem{n:03}/gdas.t{c}z.sfcf{f:03}.nc");
            vec![
                Source::new(
                    "aws",
                    format!("https://noaa-gfs-bdp-pds.s3.amazonaws.com/{path}"),
                )
                .format(Format::Netcdf),
            ]
        }
        "naefs" => vec![nomads(
            "naefs",
            &format!("naefs.{d}/{c}/pgrb2ap5_bc/naefs_ge{p}.t{c}z.pgrb2a.0p50_bcf{f:03}"),
        )],
        "aigfs" | "aigefs" | "hgefs" => {
            let (dir, field) = if m == "hgefs" || matches!(q.member.as_str(), "avg" | "spr") {
                (
                    "ensstat/products".into(),
                    if m == "hgefs" {
                        p.into()
                    } else {
                        format!("{p}.{}", q.member)
                    },
                )
            } else if m == "aigefs" {
                (format!("mem{:03}/model", q.member_id(0, 30)?), p.into())
            } else {
                ("model".into(), p.into())
            };
            let path = format!("{m}.{d}/{c}/{dir}/atmos/grib2/{m}.t{c}z.{field}.f{f:03}.grib2");
            vec![nomads(m, &path)]
        }
        "hrrr" | "hrrr-ak" => {
            let (area, suffix) = if m == "hrrr" {
                ensure!(
                    f <= 18 || q.run.hour().is_multiple_of(6),
                    "extended HRRR requires a 6-hour cycle"
                );
                ("conus", "")
            } else {
                ("alaska", ".ak")
            };
            mirrors(
                "noaa-hrrr-bdp-pds",
                "hrrr",
                &format!("hrrr.{d}/{area}/hrrr.t{c}z.wrf{p}f{f:02}{suffix}.grib2"),
            )
        }
        "rap" => mirrors(
            "noaa-rap-pds",
            "rap",
            &format!("rap.{d}/rap.t{c}z.{p}f{f:02}.grib2"),
        ),
        "nam" => {
            let step = match p {
                "afwaca" | "afwahi" | "awak3d" | "awip20" | "awipak" | "awiphi" | "awp242"
                | "bgrdsf" => 3,
                "awp211" => 6,
                "bgrd3d" => {
                    ensure!(matches!(f, 0 | 6), "bgrd3d only has leads 0 and 6");
                    6
                }
                "firewxnest.hires" => {
                    ensure!(f <= 36, "fire weather nest ends at 36 h");
                    1
                }
                _ if !p.ends_with("hires") && f > 36 => 3,
                _ => 1,
            };
            ensure!(
                f.is_multiple_of(step),
                "NAM {p} requires a {step} h interval for this lead"
            );
            let sep = if p.ends_with("hires") {
                ensure!(f <= 60, "nest maximum is 60 h");
                "f"
            } else {
                ""
            };
            vec![aws(
                "noaa-nam-pds",
                &format!("nam.{d}/nam.t{c}z.{p}{sep}{f:02}.tm00.grib2"),
            )]
        }
        "hiresw" => vec![nomads(
            "hiresw",
            &format!("hiresw.{d}/hiresw.t{c}z.{p}.f{f:02}.guam.grib2"),
        )],
        "rrfs-retro" => {
            let stamp = q.run_id();
            let season = if ("2023070118"..="2023073118").contains(&stamp.as_str()) {
                "summer"
            } else if ("2024010812"..="2024020818").contains(&stamp.as_str()) {
                "winter"
            } else if ("2024050212"..="2024053118").contains(&stamp.as_str()) {
                "spring"
            } else {
                bail!("outside the three archived RRFS periods, see 'oxinwp show rrfs-retro'")
            };
            let area = q.area(AREAS)?;
            vec![aws(
                "noaa-rrfs-pds",
                &format!(
                    "retro_output_final/{season}/rrfs.{d}/{c}/rrfs.t{c}z.prslev.f{f:03}.{area}.grib2"
                ),
            )]
        }
        "rrfs-firewx" => vec![aws(
            "noaa-rrfs-ops-pds",
            &format!("firewx.{d}/{c}/rrfs.t{c}z.{p}.1p5km.f{f:03}.firewx_lcc.grib2"),
        )],
        "rrfs-awips" => {
            ensure!(
                f <= 60 || f.is_multiple_of(6),
                "AWIPS leads after 60 h use six-hour steps"
            );
            vec![aws(
                "noaa-rrfs-ops-pds",
                &format!("rrfs.{d}/{c}/rrfs.t{c}z.2dfld_awipsubset.3km.f{f:03}.na.grib2"),
            )]
        }
        "rrfs" | "rrfs-ens" => {
            let ens = m == "rrfs-ens";
            let area = q.area(if ens {
                AREAS
            } else {
                &["conus", "ak", "hi", "pr", "na"]
            })?;
            let grid = match area {
                "hi" | "pr" => "2p5km",
                "na" => "13km",
                _ => "3km",
            };
            let (dir, kind) = if ens {
                let member = q.member_id(1, 5)?;
                (
                    format!("rrfsens.{d}/{c}/m{member:03}"),
                    format!("m{member:03}.{p}nomads"),
                )
            } else {
                (
                    format!("rrfs.{d}/{c}"),
                    if p == "subh" { "2dfld" } else { p }.to_owned(),
                )
            };
            let sub = if p == "subh" {
                ensure!(area != "na", "no North American subhourly product");
                ".subh"
            } else {
                ""
            };
            mirrors(
                "noaa-rrfs-ops-pds",
                "rrfs",
                &format!("{dir}/rrfs.t{c}z.{kind}.{grid}{sub}.f{f:03}.{area}.grib2"),
            )
        }
        "refs" => {
            let r = q.area(AREAS)?;
            ensure!(
                p != "ffri" || r == "conus",
                "ffri only available over CONUS"
            );
            mirrors(
                "noaa-rrfs-ops-pds",
                m,
                &format!("refs.{d}/{c}/ensprod/refs.t{c}z.{p}.f{f:02}.{r}.grib2"),
            )
        }
        "nbm" => {
            let r = q.area(&["co", "ak", "hi", "pr", "gu", "oc", "global"])?;
            ensure!(
                r != "global" || p == "core",
                "global only available for core"
            );
            mirrors(
                "noaa-nbm-grib2-pds",
                "blend",
                &format!("blend.{d}/{c}/{p}/blend.t{c}z.{p}.f{f:03}.{r}.grib2"),
            )
        }
        "rtma" | "urma" if p.starts_with("pcp") => {
            q.area(&["conus"])?;
            let suffix = if m == "rtma" {
                "pcp.184".to_string()
            } else {
                let clock = if p.starts_with("pcp_06") {
                    ensure!(
                        q.run.hour().is_multiple_of(6),
                        "six-hour URMA precipitation ends at 00, 06, 12 or 18 UTC"
                    );
                    "06"
                } else {
                    "01"
                };
                let grid = if p.ends_with("_mask") { "mask" } else { "wexp" };
                format!("pcp_{clock}h.{grid}")
            };
            mirrors(
                &format!("noaa-{m}-pds"),
                m,
                &format!("{m}2p5.{d}/{m}2p5.{d}{c}.{suffix}.grb2"),
            )
        }
        "rtma" | "urma" => {
            let r = q.area(if m == "rtma" {
                &["conus", "ak", "hi", "pr", "gu"]
            } else {
                AREAS
            })?;
            let id = if r == "conus" {
                format!("{m}2p5")
            } else {
                format!("{r}{m}")
            };
            let grid = if r == "ak" { "_3p0" } else { "" };
            let suffix = if r == "conus" { "_wexp" } else { "" };
            mirrors(
                &format!("noaa-{m}-pds"),
                m,
                &format!("{id}.{d}/{id}.t{c}z.2dvar{p}_ndfd{grid}.grb2{suffix}"),
            )
        }
        "rtma-ru" => {
            let minute = if q.level.is_empty() { "00" } else { &q.level };
            ensure!(
                matches!(minute, "00" | "15" | "30" | "45"),
                "invalid minute"
            );
            mirrors(
                "noaa-rtma-pds",
                "rtma",
                &format!("rtma2p5_ru.{d}/rtma2p5_ru.t{c}{minute}z.2dvar{p}_ndfd.grb2"),
            )
        }
        "hafs" => {
            let s = q.storm.to_ascii_lowercase();
            ensure!(
                s.len() == 3
                    && s[..2].parse::<u8>().is_ok()
                    && s.as_bytes()[2].is_ascii_alphabetic(),
                "specify a storm identifier, e.g. --storm 05s"
            );
            let domain = q.area(&["storm.atm", "parent.atm", "storm.sat", "parent.sat"])?;
            let filename = format!("{s}.{d}{c}.{p}.{domain}.f{f:03}.grb2");
            vec![
                aws("noaa-nws-hafs-pds", &format!("{p}/{d}/{c}/{filename}")),
                nomads("hafs", &format!("{p}.{d}/{c}/{filename}")),
            ]
        }
        "cfs-time" | "cfs-monthly" => {
            let n = q.member_id(1, 4)?;
            let key = if m == "cfs-time" {
                let var = central::code(q, "tmp2m")?;
                format!("time_grib_{n:02}/{var}.{n:02}.{d}{c}.daily.grb2")
            } else {
                use chrono::Datelike;
                let valid = q.valid_time()?;
                ensure!(
                    (valid.year() - q.run.year()) * 12 + valid.month() as i32
                        - q.run.month() as i32
                        <= 9,
                    "CFS monthly ends at month +9"
                );
                let month = valid.format("%Y%m");
                let clock = match q.level.as_str() {
                    "" => String::new(),
                    h @ ("00Z" | "06Z" | "12Z" | "18Z") => format!("{h}."),
                    _ => bail!("select 00Z, 06Z, 12Z or 18Z"),
                };
                format!("monthly_grib_{n:02}/{p}.{n:02}.{d}{c}.{month}.avrg.grib.{clock}grb2")
            };
            mirrors("noaa-cfs-pds", "cfs", &format!("cfs.{d}/{c}/{key}"))
        }
        "cfs" => {
            let n = q.member_id(1, 4)?;
            let valid = q.valid_time()?.format("%Y%m%d%H").to_string();
            let field = if p == "spl" {
                ensure!(f == 0, "spl is an analysis at forecast hour zero");
                "splanl".to_owned()
            } else {
                format!("{p}f{valid}")
            };
            mirrors(
                "noaa-cfs-pds",
                "cfs",
                &format!("cfs.{d}/{c}/6hrly_grib_{n:02}/{field}.{n:02}.{d}{c}.grb2"),
            )
        }
        "aqm" => vec![nomads(
            m,
            &format!(
                "aqm.{d}/{c}/aqm.t{c}z.{p}.{}.grib2",
                q.area(&["227", "196", "198"])?
            ),
        )],
        "glwu" => vec![nomads(m, &format!("glwu.{d}/glwu.{p}.t{c}z.grib2"))],
        "navgem" => {
            ensure!(
                f <= 24 || f.is_multiple_of(6),
                "NAVGEM uses 6-hour steps after 24 h"
            );
            let url = format!("{ROOT}/fnmoc/prod/navgem.{d}/navgem_{d}{c}f{f:03}.grib2");
            vec![Source::new("nomads", url).format(Format::Navy)]
        }
        "nogaps" => {
            let base = format!(
                "{NCEI}/{}/{d}/nogaps-{p}_{d}_{c}00_000",
                q.run.format("%Y%m")
            );
            vec![
                Source::new("ncei", format!("{base}.grb"))
                    .index(format!("{base}.inv"))
                    .format(Format::Wmo),
            ]
        }
        "fens-wave" => {
            let member = q.member_id(0, 20)?;
            let url = format!(
                "{ROOT}/fnmoc/prod/fens_wave.{d}/{c}/ENSEMBLE.halfDegree.OCN.fcst_et{member:03}.{f:03}.{d}{c}"
            );
            vec![Source::new("nomads", url).format(Format::Navy)]
        }
        _ => bail!("unsupported NOAA product"),
    };
    if matches!(m, "aqm" | "naefs") || m == "urma" && !q.region.is_empty() && q.region != "conus" {
        for s in &mut list {
            s.index = None;
        }
    }
    Ok(list)
}
