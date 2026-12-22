//! NSF NCAR public THREDDS files. The fileServer endpoint supplies
//! object lengths and Last-Modified for consistent partial reads.
use super::*;
use chrono::{Datelike, Months};

pub(crate) const ROOT: &str = "https://tds.gdex.ucar.edu/thredds/";
const FNL: &str = "https://gdex.ucar.edu/datasets/d083002/";
const GDAS: &str = "https://gdex.ucar.edu/datasets/d083003/";
const GFS: &str = "https://gdex.ucar.edu/datasets/d084001/";
const FLUX: &str = "https://gdex.ucar.edu/datasets/d084004/";
const CORE: &str = "https://gdex.ucar.edu/datasets/d090004/";
const CFSR: &str = "https://gdex.ucar.edu/datasets/d093000/";
const CDAS: &str = "https://gdex.ucar.edu/datasets/d094000/";
const HRES: &str = "https://gdex.ucar.edu/datasets/d113001/";
const CFSR_FILES: List = &[
    "pgbhnl", "diabf06", "flxf01", "flxf02", "flxf03", "flxf04", "flxf05", "flxf06", "flxl01",
    "flxl02", "flxl03", "flxl04", "flxl05", "flxl06", "ipvhnl", "ipvlnl", "ocnf01", "ocnf02",
    "ocnf03", "ocnf04", "ocnf05", "ocnf06", "ocnh01", "ocnh02", "ocnh03", "ocnh04", "ocnh05",
    "ocnh06", "ocnh09", "pgbh01", "pgbh02", "pgbh03", "pgbh04", "pgbh05", "pgbh06", "pgbl01",
    "pgbl03", "pgbl05", "pgbl06", "pgblnl", "splanl",
];
const CDAS_FILES: List = &[
    "pgrbanl",
    "ipvgrbanl",
    "ipvgrbf",
    "ipvgrbh",
    "ipvgrbl",
    "ocngrbf",
    "ocngrbh",
    "ocngrbl",
    "pgrbf",
    "pgrbh",
    "pgrbl",
    "sfluxgrbf",
    "sfluxgrbl",
    "splgrbanl",
    "splgrbf",
    "splgrbl",
];

pub(super) fn models() -> Vec<Model> {
    let entry = |id, name, doc, products| {
        Model::new(id, name, "NSF NCAR", doc, products, resolve).archived()
    };
    vec![
        entry("fnl","NCEP Final Operational Global Analysis",FNL,&["1p00"]).lead(0,1)
            .aliases(&["fnl-gdex"]).note("One degree, from 1999073018. GRIB1 through 2007120606 and GRIB2 from 2007120612."),
        entry("gdas-fnl","NCEP GDAS Final analysis and short forecasts",GDAS,&["0p25"]).lead(9,3)
            .aliases(&["gdas-gdex"]).note("From 2015070800. Leads 0, 3, 6 and 9 h."),
        entry("gdas-sflux","NCEP GDAS Final surface flux archive",FLUX,&["0p25"]).lead(9,3)
            .note("Surface flux grids, February 2015 to October 2025. Try 2025010100."),
        entry("gfs-gdex","GFS quarter-degree forecast archive",GFS,&["0p25","0p25b"]).lead(384,3)
            .note("Main and auxiliary grids. Three-hour steps to hour 240, then six or twelve hours depending on run and product."),
        entry("core-gdex","NOAA Conventional Observation Reanalysis archive",CORE,&["3hour_pgb","3hour_flx","day_pgb","day_flx","month_pgb","month_flx"])
            .cycles(&[0,3,6,9,12,15,18,21]).lead(0,1)
            .note("From 1950. Daily and monthly files use 00 UTC. Choose the first day for monthly products."),
        entry("cfsr","Climate Forecast System Reanalysis",CFSR,CFSR_FILES).cycles(&[0]).lead(0,1)
            .note("1979–2010. A UTC date selects its five-day tar, with a final block from the 26th through month end. List files with archive."),
        entry("cfsv2-gdex","Climate Forecast System v2 daily archives",CDAS,CDAS_FILES).cycles(&[0]).lead(0,1)
            .note("One tar per day and product from 2011. Use archive to inspect or extract a member."),
        entry("ifs-gdex","ECMWF IFS high-resolution analyses and forecasts",HRES,&["an.pl","an.sfc","fc.sfc","toga.fc.sfc"])
            .lead(0,1).options(&["variable"])
            .note("Daily surface files use 00 UTC, TOGA uses 12 UTC. Pressure analyses use synoptic cycles. Use nc to select time, pressure and forecast hour within a file."),
    ]
}

pub(super) fn variables(product: &str) -> List {
    match product {
        "an.pl" => &[
            "128_130_t",
            "128_060_pv",
            "128_129_z",
            "128_131_u",
            "128_132_v",
            "128_133_q",
            "128_135_w",
            "128_138_vo",
            "128_155_d",
            "128_157_r",
            "128_203_o3",
        ],
        "an.sfc" => &[
            "128_167_2t",
            "128_015_aluvp",
            "128_016_aluvd",
            "128_017_alnip",
            "128_018_alnid",
            "128_027_cvl",
            "128_028_cvh",
            "128_029_tvl",
            "128_030_tvh",
            "128_031_ci",
            "128_032_asn",
            "128_033_rsn",
            "128_034_sstk",
            "128_035_istl1",
            "128_036_istl2",
            "128_037_istl3",
            "128_038_istl4",
            "128_039_swvl1",
            "128_040_swvl2",
            "128_041_swvl3",
            "128_042_swvl4",
            "128_043_slt",
            "128_066_lailv",
            "128_067_laihv",
            "128_074_sdfor",
            "128_129_z",
            "128_134_sp",
            "128_136_tcw",
            "128_137_tcwv",
            "128_139_stl1",
            "128_141_sd",
            "128_148_chnk",
            "128_151_msl",
            "128_160_sdor",
            "128_161_isor",
            "128_162_anor",
            "128_163_slor",
            "128_164_tcc",
            "128_165_10u",
            "128_166_10v",
            "128_168_2d",
            "128_170_stl2",
            "128_172_lsm",
            "128_173_sr",
            "128_174_al",
            "128_183_stl3",
            "128_186_lcc",
            "128_187_mcc",
            "128_188_hcc",
            "128_198_src",
            "128_206_tco3",
            "128_234_lsrh",
            "128_235_skt",
            "128_236_stl4",
            "128_238_tsn",
            "228_246_100u",
            "228_247_100v",
        ],
        "fc.sfc" => &[
            "128_167_2t",
            "128_031_ci",
            "128_032_asn",
            "128_033_rsn",
            "128_034_sstk",
            "128_035_istl1",
            "128_036_istl2",
            "128_037_istl3",
            "128_038_istl4",
            "128_039_swvl1",
            "128_040_swvl2",
            "128_041_swvl3",
            "128_042_swvl4",
            "128_044_es",
            "128_045_smlt",
            "128_049_10fg",
            "128_050_lspf",
            "128_057_uvb",
            "128_058_par",
            "128_078_tclw",
            "128_079_tciw",
            "128_121_mx2t6",
            "128_122_mn2t6",
            "128_123_10fg6",
            "128_129_z",
            "128_134_sp",
            "128_136_tcw",
            "128_137_tcwv",
            "128_139_stl1",
            "128_141_sd",
            "128_142_lsp",
            "128_143_cp",
            "128_144_sf",
            "128_145_bld",
            "128_146_sshf",
            "128_147_slhf",
            "128_148_chnk",
            "128_151_msl",
            "128_159_blh",
            "128_164_tcc",
            "128_165_10u",
            "128_166_10v",
            "128_168_2d",
            "128_169_ssrd",
            "128_170_stl2",
            "128_172_lsm",
            "128_175_strd",
            "128_176_ssr",
            "128_177_str",
            "128_178_tsr",
            "128_179_ttr",
            "128_180_ewss",
            "128_181_nsss",
            "128_182_e",
            "128_183_stl3",
            "128_186_lcc",
            "128_187_mcc",
            "128_188_hcc",
            "128_189_sund",
            "128_195_lgws",
            "128_196_mgws",
            "128_197_gwd",
            "128_198_src",
            "128_201_mx2t",
            "128_202_mn2t",
            "128_205_ro",
            "128_206_tco3",
            "128_208_tsrc",
            "128_209_ttrc",
            "128_210_ssrc",
            "128_211_strc",
            "128_212_si",
            "128_213_vimd",
            "128_228_tp",
            "128_229_iews",
            "128_230_inss",
            "128_231_ishf",
            "128_232_ie",
            "128_235_skt",
            "128_236_stl4",
            "128_238_tsn",
            "128_243_fal",
            "128_244_fsr",
            "128_245_flsr",
            "228_003_zust",
            "228_131_u10n",
            "228_132_v10n",
            "228_246_100u",
            "228_247_100v",
        ],
        "toga.fc.sfc" => &[
            "128_228_tp",
            "128_142_lsp",
            "128_143_cp",
            "128_144_sf",
            "128_145_bld",
            "128_146_sshf",
            "128_147_slhf",
            "128_169_ssrd",
            "128_175_strd",
            "128_176_ssr",
            "128_177_str",
            "128_178_tsr",
            "128_179_ttr",
            "128_180_ewss",
            "128_181_nsss",
            "128_182_e",
            "128_195_lgws",
            "128_196_mgws",
        ],
        _ => &[],
    }
}

fn resolve(q: &Query) -> Result<Vec<Source>> {
    let p = q.product.as_str();
    let d = q.date();
    let stamp = q.run_id();
    let c = q.cycle();
    let y = q.run.year();
    let ym = q.run.format("%Y%m");
    let h = q.hour;
    let (id, path, format) = match q.model.as_str() {
        "fnl" => {
            ensure!(
                stamp.as_str() >= "1999073018",
                "FNL archive starts at 1999073018"
            );
            let ext = if stamp.as_str() < "2007120612" {
                "grib1"
            } else {
                "grib2"
            };
            let month = q.run.format("%Y.%m");
            (
                "d083002",
                format!("{ext}/{y}/{month}/fnl_{d}_{c}_00.{ext}"),
                Format::Grib,
            )
        }
        "gdas-fnl" => {
            ensure!(
                d.as_str() >= "20150708",
                "quarter-degree FNL starts in July 2015"
            );
            (
                "d083003",
                format!("{y}/{ym}/gdas1.fnl0p25.{stamp}.f{h:02}.grib2"),
                Format::Grib,
            )
        }
        "gdas-sflux" => {
            ensure!(
                ("2015022200"..="2025101412").contains(&stamp.as_str()),
                "outside archived surface flux dates"
            );
            (
                "d084004",
                format!("{y}/{ym}/gdas1.sflux.{stamp}.f{h:02}.grib2"),
                Format::Grib,
            )
        }
        "gfs-gdex" => {
            let aux = p == "0p25b";
            let (id, first) = if aux {
                ("d084003", "20150201")
            } else {
                ("d084001", "20150115")
            };
            ensure!(
                d.as_str() >= first,
                "GFS archive for this product begins on {first}"
            );
            let step = if aux || d.as_str() < "20220829" {
                12
            } else {
                6
            };
            ensure!(
                h <= 240 || h.is_multiple_of(step),
                "this GFS archive uses {step}-hour steps beyond 240 h"
            );
            (
                id,
                format!("{y}/{d}/gfs.{p}.{stamp}.f{h:03}.grib2"),
                Format::Grib,
            )
        }
        "core-gdex" => {
            ensure!(y >= 1950, "CORe starts in 1950");
            let (interval, grid) = p.split_once('_').context("unknown CORe product")?;
            let t = match interval {
                "3hour" => stamp,
                "day" => d,
                "month" => ym.to_string(),
                _ => bail!("invalid interval"),
            };
            ("d090004", format!("{p}/{y}/{grid}.{t}.grb"), Format::Grib)
        }
        "cfsr" => {
            ensure!((1979..=2010).contains(&y), "CFSR spans 1979 to 2010");
            let day = ((q.run.day() - 1) / 5).min(5) * 5 + 1;
            let end = if day == 26 {
                q.run
                    .date_naive()
                    .with_day(1)
                    .and_then(|t| t.checked_add_months(Months::new(1)))
                    .and_then(|t| t.pred_opt())
                    .context("invalid CFSR month")?
                    .day()
            } else {
                day + 4
            };
            (
                "d093000",
                format!("{y}/{p}.gdas.{ym}{day:02}-{ym}{end:02}.tar"),
                Format::Tar,
            )
        }
        "cfsv2-gdex" => {
            ensure!(y >= 2011, "choose cfsr for dates before 2011");
            ("d094000", format!("{y}/cdas1.{d}.{p}.tar"), Format::Tar)
        }
        "ifs-gdex" => {
            ensure!(y >= 2016, "IFS high-resolution archive starts in 2016");
            let code = if q.variable.is_empty() {
                variables(p)[0]
            } else {
                &q.variable
            };
            ensure!(
                variables(p).contains(&code),
                "unknown IFS variable {code} for {p}"
            );
            let domain = if matches!(code, "128_131_u" | "128_132_v") {
                "uv"
            } else {
                "sc"
            };
            let prefix = if p == "toga.fc.sfc" {
                format!("ec.{p}")
            } else {
                format!("ec.oper.{p}")
            };
            let time = if matches!(p, "an.sfc" | "fc.sfc") {
                d
            } else {
                stamp
            };
            (
                "d113001",
                format!("{prefix}/{ym}/{prefix}.{code}.regn1280{domain}.{time}.nc"),
                Format::Netcdf,
            )
        }
        _ => bail!("unknown GDEX dataset"),
    };
    Ok(vec![
        Source::new("gdex", format!("{ROOT}fileServer/files/{id}/{path}")).format(format),
    ])
}
