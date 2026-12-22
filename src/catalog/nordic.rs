//! MET Norway archives and rolling Nordic forecasts.
use super::*;

pub(crate) const ROOT: &str = "https://thredds.met.no/thredds/";
const DOCS: &str = "https://thredds.met.no/thredds/catalog/metno.html";

pub(super) fn models() -> Vec<Model> {
    let file = |id, name, products: List| {
        Model::new(id, name, "MET Norway", DOCS, products, resolve)
            .cycles(THREE)
            .lead(0, 1)
            .note("All time steps in one NetCDF file.")
    };
    let members = |id, name| {
        file(id, name, &["sfc", "pl", "ml", "hl"])
            .cycles(&[])
            .lead(66, 1)
            .options(&["member"])
    };
    let analysis = |id, name| {
        file(id, name, &["analysis"])
            .cycles(&[])
            .archived()
            .note("Hourly Nordic analysis, one file per UTC hour.")
    };
    let history = |id, name| file(id, name, &["det"]).cycles(SYNOPTIC).archived();
    vec![
        file("bris-nordic","BRIS Nordic ensemble",&["hourly","6h"]).aliases(&["bris"])
        .note("Rolling archive. The 6h product runs at 00 and 12 UTC."),
        file("meps","MetCoOp Nordic",&["det","det_vc"]).lead(66,1).options(&["variable","level"])
        .note("OPeNDAP binary grid. Supply a 4D field and zero-based level index. Default air_temperature_2m for det, air_temperature_ml for det_vc."),
        members("meps-member","MetCoOp individual members")
        .options(&["member","variable","level"])
        .note("OPeNDAP, one level by index. Member sets at hour modulo 3 are 0/1/2/9/12, 3/4/7/10/13 and 5/6/8/11/14. Only member 0 has ml and hl."),
        members("arome-arctic-member","AROME Arctic individual members")
        .note("One file per lead. Member is the UTC hour modulo 3. Only member 0 has ml and hl."),
        analysis("met-nordic-ltc","MET Nordic long-term consistent analysis"),
        analysis("met-nordic-v3","MET Nordic analysis v3"),
        analysis("met-nordic-v4","MET Nordic analysis v4"),
        history("arome-norway","AROME Norway 2.5 km").note("Historical archive. Sample run 2013110100."),
        history("arome-metcoop","AROME MetCoOp").note("Historical archive. Sample run 2015010100."),
        history("arome-svalbard","AROME Svalbard").note("Historical archive. Sample run 2013010100."),
    ]
}

fn member_path(q: &Query) -> Result<String> {
    let slot = (q.run.hour() % 3) as usize;
    let (root, stem, choices): (_, _, &[u16]) = if q.model == "meps-member" {
        const MEMBERS: [[u16; 5]; 3] = [[0, 1, 2, 9, 12], [3, 4, 7, 10, 13], [5, 6, 8, 11, 14]];
        ("meps25epsarchive", "meps", &MEMBERS[slot])
    } else {
        (
            "aromearcticarchive",
            "arome_arctic",
            &[0, 1, 2][slot..=slot],
        )
    };
    let member = q.member_id(choices[0], 14)?;
    ensure!(
        choices.contains(&member),
        "choose a member from {choices:?} for {} UTC",
        q.cycle()
    );
    ensure!(
        member == 0 || matches!(q.product.as_str(), "sfc" | "pl"),
        "{} requires member 0 and a three-hourly cycle",
        q.product
    );
    let folder = q.run.format("%Y/%m/%d/%H");
    let stamp = q.run.format("%Y%m%dT%HZ");
    Ok(format!(
        "{root}/{folder}/member_{member:02}/{stem}_{}_{:02}_{stamp}.nc",
        q.product, q.hour
    ))
}

fn resolve(q: &Query) -> Result<Vec<Source>> {
    let folder = q.run.format("%Y/%m/%d");
    let stamp = q.run.format("%Y%m%dT%HZ");
    let p = q.product.as_str();
    let path = match q.model.as_str() {
        "meps-member" | "arome-arctic-member" => member_path(q)?,
        "bris-nordic" => {
            let interval = if p == "6h" {
                ensure!(
                    TWICE.contains(&q.run.hour()),
                    "6h files require 00 or 12 UTC"
                );
                "6h_"
            } else {
                ""
            };
            format!("brisnordiclatest/bris_ens_2_5km_{interval}nordic_{stamp}.nc")
        }
        "meps" => format!("meps25epsarchive/{folder}/meps_{p}_2_5km_{stamp}.nc"),
        "met-nordic-ltc" => {
            format!("metppltcarchivev1/{folder}/met_analysis_ltc_1_0km_nordic_{stamp}.nc")
        }
        "met-nordic-v3" | "met-nordic-v4" => {
            let version = q.model.rsplit('-').next().unwrap();
            format!("metpparchive{version}/{folder}/met_analysis_1_0km_nordic_{stamp}.nc")
        }
        "arome-svalbard" => format!("aromesvalbard/har25_svalbard_{stamp}.nc"),
        "arome-norway" => format!(
            "aromenorwayarchive/{folder}/AROME_Norway25_{}.nc_{}",
            q.cycle(),
            q.date()
        ),
        "arome-metcoop" => format!(
            "aromemetcoopstarc/{folder}/AROME_MetCoOp_{}_fp.nc_{}",
            q.cycle(),
            q.date()
        ),
        _ => bail!("unknown Nordic collection"),
    };
    // This collection advertises only DAP. Constrain time and vertical
    // index, leaving the provider to size the horizontal grid for this run.
    if matches!(q.model.as_str(), "meps" | "meps-member") {
        let (default, levels) = match p {
            "pl" => ("air_temperature_pl", 13),
            "ml" | "det_vc" => ("air_temperature_ml", 65),
            "hl" => ("air_temperature_z", 2),
            _ => ("air_temperature_2m", 1),
        };
        let var = if q.variable.is_empty() {
            default
        } else {
            q.variable.as_str()
        };
        let level = if q.level.is_empty() {
            0
        } else {
            q.level
                .parse::<u16>()
                .context("level must be a zero-based index")?
        };
        ensure!(
            var != default || level < levels,
            "{var} level index must be below {levels}"
        );
        let time = if q.model == "meps" { q.hour } else { 0 };
        let url = format!("{ROOT}dodsC/{path}.dods?{var}%5B{time}%5D%5B{level}%5D");
        return Ok(vec![Source::new("opendap", url).format(Format::Dap)]);
    }
    Ok(vec![
        Source::new("met", format!("{ROOT}fileServer/{path}")).format(Format::Netcdf),
    ])
}
