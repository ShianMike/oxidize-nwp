//! DMI's public forecast bucket. The index extension is .grib.index on
//! both GRIB editions. The first timestamp is the cycle and the second
//! is the valid time, even for the previous day's run.
use super::*;

const DOCS: &str = "https://www.dmi.dk/friedata/dokumentation/forecast-data";
pub(crate) const ROOT: &str = "https://dmi-opendata.s3.eu-north-1.amazonaws.com/";

pub(super) fn models() -> Vec<Model> {
    let entry = |id, name, products: List| Model::new(id, name, "DMI", DOCS, products, resolve);
    vec![
        entry("harmonie-dini","HARMONIE Northwestern Europe 2 km",&["SF","PL","ML"])
            .aliases(&["dmi-harmonie","dmi-dini"]).cycles(THREE).lead(60,1)
            .note("DMI surface, pressure levels or model levels. Use the field inventory to limit transfers."),
        entry("harmonie-ig","HARMONIE Iceland and Greenland 2 km",&["SF","PL","ML"])
            .aliases(&["dmi-ig"]).cycles(THREE).lead(72,1),
        entry("harmonie-dini-eps","HARMONIE Northwestern Europe ensemble statistics",&["MEANS","PERCENTILES","PROBABILITIES"])
            .aliases(&["dmi-dini-eps"]).cycles(&[]).lead(54,1)
            .note("Hourly cycles. Probability fields every three forecast hours."),
        entry("dkss","DMI storm surge",&["NSBS","IDW","IF","LB","LF","WS"])
            .aliases(&["dmi-dkss"]).lead(120,1)
            .note("GRIB1. Select the domain by product and consult DMI parameter definitions."),
        entry("dmi-wam","DMI wave forecast",&["NSB","DW","NATLANT"])
            .aliases(&["wam-dmi"]).lead(132,1)
            .note("GRIB1. Domain-specific wave parameters use provider tables."),
    ]
}

fn resolve(q: &Query) -> Result<Vec<Source>> {
    let p = q.product.as_str();
    let key = match q.model.as_str() {
        "harmonie-dini" => format!("HARMONIE_DINI_{p}"),
        "harmonie-ig" => format!("HARMONIE_IG_{p}"),
        "harmonie-dini-eps" => {
            ensure!(
                p != "PROBABILITIES" || q.hour.is_multiple_of(3),
                "DMI probabilities use three-hour leads"
            );
            format!("HARMONIE_DINI_EPS_{p}")
        }
        "dkss" => format!("DKSS_{p}_SF"),
        "dmi-wam" => format!("WAM_{p}_SF"),
        _ => unreachable!(),
    };
    let stamp = "%Y-%m-%dT%H%M%SZ";
    let url = format!(
        "{ROOT}forecastdata/{key}/{key}_{}_{}.grib",
        q.run.format(stamp),
        q.valid_time()?.format(stamp)
    );
    Ok(vec![Source::new("dmi", &url).index(format!("{url}.index"))])
}

#[test]
fn crosses_year_and_rejects_invalid_cadence() {
    let run = "2026-12-31T21:00:00Z".parse().unwrap();
    let q = Query::new("harmonie-ig", run, 6).product("ML");
    let s = q.resolve().unwrap().remove(0);
    assert!(
        s.url
            .ends_with("HARMONIE_IG_ML/HARMONIE_IG_ML_2026-12-31T210000Z_2027-01-01T030000Z.grib")
    );
    assert_eq!(s.index.unwrap(), format!("{}.index", s.url));
    assert!(
        Query::new("harmonie-dini-eps", run, 1)
            .product("PROBABILITIES")
            .resolve()
            .is_err()
    );
    assert!(Query::new("harmonie-dini", run, 61).resolve().is_err());
}
