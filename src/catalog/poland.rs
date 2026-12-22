//! IMGW-PIB operational GRIB1 products. The public store has short retention.
use super::*;

const ROOT: &str = "https://danepubliczne.imgw.pl/pl/datastore/getfiledown/Oper/";

pub(super) fn models() -> Vec<Model> {
    vec![
        Model::new("alaro-pl", "ALARO Poland", "IMGW-PIB",
            "https://danepubliczne.imgw.pl/pl/datastore?product=ALARO_pub",
            &["grid"], resolve).lead(99, 3),
        Model::new("arome-pl", "AROME Poland", "IMGW-PIB",
            "https://danepubliczne.imgw.pl/pl/datastore?product=AROME_pub",
            &["grid"], resolve).lead(42, 1),
        Model::new("cosmo-pl", "COSMO 2k8 Poland", "IMGW-PIB",
            "https://danepubliczne.imgw.pl/pl/datastore?product=COSMO%20HVD%2000%2F00",
            &["00","01","00c","01c"], resolve).lead(60, 1)
            .note("00 and 01 select IMGW output directories. The c suffix selects the corresponding constant fields at lead 0."),
    ]
}

fn resolve(q: &Query) -> Result<Vec<Source>> {
    let (day, cycle, h) = (q.date(), q.cycle(), q.hour);
    let path = if q.model == "cosmo-pl" {
        let variant = &q.product;
        let folder = variant.trim_end_matches('c');
        let suffix = if folder == variant {
            ""
        } else {
            ensure!(
                h == 0,
                "COSMO constant fields are only available at lead zero"
            );
            "c"
        };
        let valid = q.valid_time()?.format("%Y%m%d%H%M").to_string();
        let stamp = format!("{:02}{:02}0000", h / 24, h % 24);
        format!("COSMO/COSMO_HVD_{cycle}/{folder}/{day}{cycle}00_{valid}_lfff{stamp}{suffix}")
    } else {
        let model = if q.model == "alaro-pl" {
            "ALARO"
        } else {
            "AROME"
        };
        format!("ALADIN/{model}_pub/fc{day}_{cycle}+{h:03}gl")
    };
    let mut source = Source::new("imgw", format!("{ROOT}{path}"));
    source.expected_run = Some(q.run);
    Ok(vec![source])
}
