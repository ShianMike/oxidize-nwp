use super::*;

const MF: &str = "https://meteofrance-pnt.s3.rbx.io.cloud.ovh.net/pnt";
const ARPEGE: List = &["SP1", "SP2", "HP1", "HP2", "IP1", "IP2", "IP3", "IP4"];
const AROME: List = &[
    "SP1", "SP2", "SP3", "HP1", "HP2", "HP3", "IP1", "IP2", "IP3", "IP4", "IP5",
];

pub(super) fn models() -> Vec<Model> {
    let mf = |id, name, products| {
        Model::new(
            id,
            name,
            "Météo-France",
            "https://meteo.data.gouv.fr/",
            products,
            resolve,
        )
    };
    vec![
        mf("arpege", "ARPEGE Global 0.25°", ARPEGE)
            .lead(102, 1)
            .aliases(&["arpege-world"])
            .note("The returned file contains the block of hours covering the requested lead."),
        mf("arpege-europe", "ARPEGE Europe 0.1°", ARPEGE)
            .lead(102, 1)
            .note("The returned file contains a block of up to 13 forecast hours."),
        mf("arome", "AROME France 0.025°", AROME)
            .lead(51, 1)
            .aliases(&["arome-france"])
            .note("Files contain multiple forecast hours."),
        mf(
            "arome-hd",
            "AROME France 0.01°",
            &["SP1", "SP2", "SP3", "HP1"],
        )
        .lead(51, 1)
        .aliases(&["arome-france-hd"]),
        mf("arome-ifs", "AROME IFS France 0.025°", AROME)
            .lead(51, 1)
            .aliases(&["aromeifs"])
            .note("Files contain multiple forecast hours."),
        mf("arome-om", "AROME Overseas 0.025°", AROME)
            .lead(48, 1)
            .options(&["region"])
            .note("Regions ANTIL, GUYANE, INDIEN, NCALED, POLYN."),
        mf("mfwam", "Météo-France Wave", &["01", "0025"])
            .first(1)
            .lead(102, 1),
        mf("ww3", "WaveWatch III", &["MARO", "MARP", "WARP"])
            .lead(0, 1)
            .note("NetCDF with all leads."),
        mf(
            "hycom2d",
            "HYCOM storm surge",
            &["MARO", "MARP", "WARO", "WARP"],
        )
        .lead(51, 1),
        mf("phealth", "Public health UV forecast", &["GLOBE025"])
            .lead(0, 1)
            .note("All forecast hours 1–102 in one file."),
    ]
}
fn resolve(q: &Query) -> Result<Vec<Source>> {
    let run = q.run.format("%Y-%m-%dT%H:00:00Z");
    let (p, f) = (q.product.as_str(), q.hour);
    let (model, res, pack, period) = match q.model.as_str() {
        "arpege" | "arpege-europe" => {
            let world = q.model == "arpege";
            let step = if world { 24 } else { 12 };
            let start = (f.saturating_sub(1) / step * step).min(if world { 72 } else { 96 });
            let end = if world && start == 72 {
                102
            } else {
                (start + step).min(102)
            };
            (
                "arpege".into(),
                if world { "025" } else { "01" },
                p,
                format!("{:03}H{end:03}H", start + u16::from(start > 0)),
            )
        }
        "arome" | "arome-ifs" => {
            let start = f.saturating_sub(1) / 6 * 6;
            let name = if q.model == "arome" {
                "arome"
            } else {
                "aromeifs"
            };
            (
                name.into(),
                "0025",
                p,
                format!(
                    "{:02}H{:02}H",
                    start + u16::from(start > 0),
                    (start + 6).min(51)
                ),
            )
        }
        "arome-hd" => ("arome".into(), "001", p, format!("{f:02}H")),
        "arome-om" => {
            let r = q.area(&["ANTIL", "GUYANE", "INDIEN", "NCALED", "POLYN"])?;
            (format!("arome-om/{r}"), "0025", p, format!("{f:03}H"))
        }
        "mfwam" => {
            ensure!(p != "0025" || f <= 51, "0025 ends at 51 hours");
            ("vague-surcote/MFWAM".into(), p, "SP1", format!("{f:03}H"))
        }
        "hycom2d" => (
            format!("vague-surcote/HYCOM2D-{p}"),
            "004",
            "SP1",
            format!("{f:03}H"),
        ),
        "ww3" => (
            format!("vague-surcote/WW3-{p}"),
            "001",
            "SP1",
            "000H999H".into(),
        ),
        "phealth" => ("phealth".into(), p, "UVQ", "001H102H".into()),
        _ => bail!("unknown Météo-France model"),
    };
    let fmt = if q.model == "ww3" {
        Format::Netcdf
    } else {
        Format::Grib
    };
    let filename = format!(
        "{}__{res}__{pack}__{period}__{run}.{}",
        model.replace('/', "-"),
        fmt.extension()
    );
    Ok(vec![
        Source::new("mf", format!("{MF}/{run}/{model}/{res}/{pack}/{filename}")).format(fmt),
    ])
}
