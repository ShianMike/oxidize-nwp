//! Brazil's public CPTEC directories use separate initialization and valid
//! times, including when a forecast rolls over to another month or year.
use super::*;
use chrono::Months;

const ROOT: &str = "https://dataserver.cptec.inpe.br/dataserver_modelos";
const OCEAN: List = &[
    "besm_tos",
    "ice",
    "ocean_month",
    "ocean_static",
    "srflx",
    "tempsalt",
    "ucur",
    "vcur",
];

pub(super) fn models() -> Vec<Model> {
    let entry = |id: &'static str, name: &'static str, products: List| {
        Model::new(id, name, "CPTEC/INPE", ROOT, products, resolve).cycles(&[0])
    };
    vec![
        entry("bam", "Brazilian Atmospheric Model", &["TQ0666L064"])
            .aliases(&["cptec-bam"]).lead(264,6)
            .note("GRIB1 with a wgrib inventory. Search the native parameter names."),
        entry("besm","Brazilian Earth System Model ocean",OCEAN)
            .lead(0,1).note("NetCDF. All available times in each file."),
        entry("besm-atmos","Brazilian Earth System Model atmosphere", &["GPOSETA","GPOSNMC"])
            .first(6).lead(397*24,6).note("GrADS sequential records. GPOSETA every 6 h, GPOSNMC daily from 24 h. Up to 13 calendar months."),
        entry("brams","BRAMS South America 8 km",&["ams_08km"])
            .lead(192,1).note("GRIB2 with a text inventory."),
        entry("brams-15","BRAMS South America 15 km",&["previsao"])
            .lead(72,3).note("GrADS profile grids."),
        entry("brams-gases","BRAMS atmospheric gases 15 km",&["gases"])
            .lead(24,3).archived().note("GrADS profile grids. Try 2026070100."),
        entry("eta","Eta South America",&["ams_08km","ams_40km","ons_40km"])
            .lead(264,1).note("8 km GRIB2, 40 km GRIB1."),
        entry("eta-rjsp","Eta Rio de Janeiro and São Paulo 1 km",&["rjsp_01km"])
            .lead(72,1).archived().note("Try 2026070100."),
        entry("merge-era","MERGE-ERA daily precipitation",&["daily"])
            .lead(0,1).archived().note("Daily GRIB2 archive. Try 2020010100."),
        entry("monan","MONAN global 10 km",&["10km"])
            .cycles(TWICE).lead(264,3).note("NetCDF diagnostics. 12 UTC ends at 120 h."),
        entry("smna","CPTEC SMNA global archive",&["TQ0299L064"])
            .lead(264,6).archived().note("GRIB1. Try 2026070100."),
        entry("wrf-cptec","WRF South America 7 km",&["ams_07km"])
            .aliases(&["cptec-wrf","wrf"]).lead(180,1).note("GRIB2 with a text inventory."),
        entry("ww3-cptec","WAVEWATCH III global 0.25°",&["gl_0p25"])
            .aliases(&["cptec-ww3"]).lead(120,3).note("All leads in one GrADS file. Use grads for remote point reads."),
        entry("cptec-soil","Global soil moisture",&["GPNR"])
            .cycles(TWICE).lead(0,1).note("GrADS sequential records."),
    ]
}

fn resolve(q: &Query) -> Result<Vec<Source>> {
    let dir = q.run.format("%Y/%m/%d/%H");
    let init = q.run.format("%Y%m%d%H");
    let time = q.valid_time()?;
    let valid = time.format("%Y%m%d%H");
    let p = q.product.as_str();
    let source = |path: String| Source::new("cptec", format!("{ROOT}/{path}"));
    let indexed = |path: String, ext: &str| {
        source(format!("{path}.{ext}")).index(format!("{ROOT}/{path}.inv"))
    };
    let result =
        match q.model.as_str() {
            "bam" => indexed(
                format!("bam/{p}/brutos/{dir}/GPOSNMC{init}{valid}P.fct.{p}"),
                "grb",
            ),
            "smna" => source(format!(
                "smna/brutos/{dir}/GPOSCPT{init}{valid}P.fct.{p}.grb"
            )),
            "brams" => indexed(
                format!("brams/{p}/brutos/{dir}/BRAMS_{p}_{init}_{valid}"),
                "grib2",
            ),
            "wrf-cptec" => indexed(
                format!("wrf/{p}/brutos/{dir}/WRF_cpt_07KM_{init}_{valid}"),
                "grib2",
            ),
            "eta" if p == "ams_08km" => {
                source(format!("eta/{p}/brutos/{dir}/Eta_{p}_{init}_{valid}.grib2"))
            }
            "eta" | "eta-rjsp" => {
                let km = if p == "rjsp_01km" { "01km" } else { "40km" };
                source(format!("eta/{p}/brutos/{dir}/eta_{km}_{init}+{valid}.grb"))
            }
            "monan" => {
                ensure!(
                    q.run.hour() == 0 || q.hour <= 120,
                    "12 UTC MONAN ends at hour 120"
                );
                source(format!(
                "monan/{p}/brutos/{dir}/MONAN_DIAG_G_POS_GFS_{init}_{valid}.00.00.x5898242L55.nc"
            ))
            .format(Format::Netcdf)
            }
            "besm" => source(format!("besm/brutos/{dir}/CGCM/OCEAN/{}.{p}.nc", q.date()))
                .format(Format::Netcdf),
            "besm-atmos" => {
                let code = if p == "GPOSNMC" {
                    ensure!(q.hour.is_multiple_of(24), "GPOSNMC files have daily leads");
                    "C"
                } else {
                    "E"
                };
                ensure!(
                    time <= q
                        .run
                        .checked_add_months(Months::new(13))
                        .context("BESM date overflow")?,
                    "lead exceeds 13 calendar months"
                );
                source(format!(
                    "besm/brutos/{dir}/CGCM/ATMOS/TQ0062L042/{p}{init}{valid}{code}.fct.TQ0062L042"
                ))
                .format(Format::Grads)
            }
            "brams-15" | "brams-gases" => {
                let suffix = if p == "gases" { "G" } else { "" };
                source(format!(
                    "brams/ams_15km/brutos/{p}/{dir}/profile_{init}{suffix}-A-{}-g1.gra",
                    time.format("%Y-%m-%d-%H0000")
                ))
                .format(Format::Grads)
            }
            "ww3-cptec" => source(format!("wwatch/ww3_v5.16/{p}/brutos/{dir}/WW_{init}.dat"))
                .format(Format::Grads),
            "cptec-soil" => source(format!("umid_solo/brutos/{dir}/GL_SM.GPNR.{init}.gra"))
                .format(Format::Grads),
            "merge-era" => source(format!(
                "MERGE/MERGE-ERA/{}/MERGE_CPTEC_{}.grib2",
                q.run.format("%Y%m"),
                q.date()
            )),
            _ => unreachable!(),
        };
    Ok(vec![result])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn correct_cycle_limits_and_new_year_paths() {
        let midnight = "2026-12-31T00:00:00Z".parse().unwrap();
        let noon = "2026-12-31T12:00:00Z".parse().unwrap();
        let s = Query::new("wrf-cptec", midnight, 24)
            .resolve()
            .unwrap()
            .remove(0);
        assert!(
            s.url
                .ends_with("/2026/12/31/00/WRF_cpt_07KM_2026123100_2027010100.grib2")
        );
        assert!(s.index.unwrap().ends_with("2027010100.inv"));
        assert!(Query::new("monan", noon, 123).resolve().is_err());
        assert!(Query::new("monan", midnight, 123).resolve().is_ok());
        assert!(
            Query::new("besm-atmos", midnight, 6)
                .product("GPOSNMC")
                .resolve()
                .is_err()
        );
        assert!(Query::new("bam", midnight, 3).resolve().is_err());
    }
}
