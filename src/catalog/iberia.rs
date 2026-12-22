//! Dated files at MeteoGalicia and SOCIB. Most are time stacks.
use super::*;

pub(crate) const GAL: &str = "https://thredds.meteogalicia.gal/thredds/";
pub(crate) const SOCIB: &str = "https://thredds.socib.es/thredds/";
const GUIDE: &str =
    "https://www.meteogalicia.gal/datosred/infoweb/numerico/thredds/Manual_uso_Thredds.pdf";
const ISLANDS: &str = "https://thredds.socib.es/thredds/catalog/catalog.html";

pub(super) fn models() -> Vec<Model> {
    let gal = |id, name, products: List| {
        Model::new(id, name, "MeteoGalicia", GUIDE, products, galicia)
            .cycles(&[0])
            .lead(0, 1)
            .note("All time steps in one file. Use nc --select to select indices.")
    };
    let med = |id, name, products: List| {
        Model::new(id, name, "SOCIB", ISLANDS, products, socib)
            .cycles(&[0])
            .lead(0, 1)
            .note("Western Mediterranean. One NetCDF per run.")
    };
    vec![
        gal("wrf-galicia","WRF-ARW deterministic", &["04km","12km","36km","grib-04km","grib-12km","grib-36km","raw-04km","raw-12km","raw-36km"])
            .cycles(TWICE).aliases(&["wrf-meteogalicia"])
            .note("NetCDF surface files by default. grib-* selects multi-message GRIB1. raw-* selects native WRF output."),
        gal("wrf-galicia-ens","WRF-ARW ensemble",&["04km","12km"]),
        gal("wrf-galicia-1km","WRF-ARW nested history",&["d02","d01"])
            .archived().note("Two nested domains in the 1 km archive. Use 2025010100 for a sample."),
        gal("ww3-galicia","WAVEWATCH III Atlantic and Iberia",&["galicia","iberico","atn"]).cycles(TWICE),
        gal("swan-galicia","SWAN Galicia",&["galicia"]),
        gal("swan-rias","SWAN Rías Baixas and Ártabro",&["baixas","artabro"]).cycles(&[12]),
        gal("roms-galicia","Regional Ocean Modeling System",&["romsNovo","roms"]),
        gal("mohid-galicia","MOHID coastal waters",&["artabro","riasbaixas","arousa","vigo","noiamuros","portocoruna","portolangosteira"]),
        gal("swat-galicia","SWAT river flow and hydrology",&["hourlyflow","daily"]),
        gal("chimere-galicia","CHIMERE atmospheric chemistry",&["gal","ibe"]),
        med("wmop","Western Mediterranean Ocean Prediction",&["surface","3d"]).aliases(&["socib-wmop"]),
        med("sapo","Balearic Islands wave forecasts (SWAN)",&["ib","mallorca","menorca","pitiuses"]).cycles(TWICE).aliases(&["socib-sapo"]),
    ]
}

fn galicia(q: &Query) -> Result<Vec<Source>> {
    let date = q.date();
    let stamp = format!("{date}_{}00", q.cycle());
    let p = q.product.as_str();
    let mut format = Format::Netcdf;
    let path = match q.model.as_str() {
        "wrf-galicia" | "wrf-galicia-ens" => {
            let (variant, scale) = p.split_once('-').unwrap_or(("surface", p));
            let domain = match scale {
                "36km" => "d01",
                "12km" => "d02",
                "04km" => "d03",
                _ => bail!("unknown WRF domain"),
            };
            match variant {
                "grib" => {
                    format = Format::Grib;
                    format!("grib_{scale}/fmrc/files/{date}/wrf_arw_det_{scale}_{stamp}.grib")
                }
                "raw" => format!(
                    "modelos/wrf/rawoutput/wrf_{}/{date}/wrfout_{domain}_{stamp}.nc",
                    scale.trim_start_matches('0')
                ),
                _ if q.model.ends_with("-ens") => {
                    format!("wrf_ens_2d_{scale}/fmrc/files/{date}/wrf_arw_ens_{domain}_{stamp}.nc4")
                }
                _ => format!(
                    "wrf_2d_{scale}/fmrc/files/{date}/wrf_arw_det_history_{domain}_{stamp}.nc4"
                ),
            }
        }
        "wrf-galicia-1km" => {
            ensure!(
                date.as_str() >= "20210903",
                "1 km history starts in September 2021"
            );
            format!("modelos/WRF_ARW_1KM_HIST/{date}/wrf_arw_det_history_{p}_{stamp}.nc4")
        }
        "ww3-galicia" => format!("ww3_{p}/fmrc/files/{date}/ww3_{p}_{stamp}.nc"),
        "swan-galicia" => format!("modelos/SWAN/Galicia/{date}/swan_galicia_{stamp}.nc"),
        "swan-rias" => format!("modelos/SWAN/{p}/{date}/swan_{p}_{stamp}.nc4"),
        "roms-galicia" => format!("{p}/fmrc/files/{date}/roms_002_{stamp}.nc4"),
        "mohid-galicia" => {
            let (folder, stem) = match p {
                "artabro" => (p, "MOHID_Artabro"),
                "riasbaixas" => ("Riasbaixas", "MOHID_Riasbaixas"),
                "arousa" => (p, "MOHID_Arousa"),
                "vigo" => (p, "MOHID_Vigo"),
                "noiamuros" => (p, "MOHID_NoiaMuros"),
                "portocoruna" => (p, "MOHIDP_CorunaP"),
                "portolangosteira" => (p, "MOHIDP_LangosteiraP"),
                _ => bail!("unknown MOHID domain"),
            };
            format!("mohid_{folder}/fmrc/files/{date}/{stem}_{stamp}.nc4")
        }
        "swat-galicia" => format!("modelos/SWAT/{date}/swat_{p}_{stamp}.nc"),
        "chimere-galicia" => {
            let region = if p == "gal" { "gal3" } else { "gal15r" };
            format!("chimere_2d_{p}/fmrc/files/{date}/chimere_surface_{region}_{date}_00.nc")
        }
        _ => bail!("unknown MeteoGalicia archive"),
    };
    Ok(vec![
        Source::new("galicia", format!("{GAL}fileServer/{path}")).format(format),
    ])
}

fn socib(q: &Query) -> Result<Vec<Source>> {
    let ym = q.run.format("%Y/%m");
    let d = q.date();
    let p = &q.product;
    let path = match q.model.as_str() {
        "wmop" => format!("hydrodynamics/wmop_{p}/{ym}/roms_wmop_{p}_{d}.nc"),
        "sapo" => format!("wave/sapo_{p}/{ym}/sapo_{p}_swan_{d}{}0000.nc", q.cycle()),
        _ => bail!("unknown SOCIB archive"),
    };
    let (base, custom) = super::guidance_archives::root(
        "OXINWP_SOCIB_ROOT",
        &format!("{SOCIB}fileServer/operational_models/oceanographical/"),
    )?;
    let mut sources = vec![
        Source::new(
            if custom { "mirror" } else { "socib" },
            format!("{base}{path}"),
        )
        .format(Format::Netcdf),
    ];
    if q.model == "wmop" {
        let alternate =
            format!("hydrodynamics/model_run_aggregation/wmop_{p}/files/{ym}/roms_wmop_{p}_{d}.nc");
        sources
            .push(Source::new("socib-files", format!("{base}{alternate}")).format(Format::Netcdf));
    }
    Ok(sources)
}
