//! First-generation BARRA analyses and six-hour files.
use super::*;
use std::collections::BTreeMap;

const DOCS: &str = "https://registry.opendata.aws/australian-bureau-of-meteorology-barra-1/";

#[derive(Deserialize)]
struct Product<'a> {
    #[serde(borrow)]
    codes: Vec<&'a str>,
    #[serde(borrow)]
    plain: Vec<&'a str>,
    #[serde(borrow)]
    v11: Vec<&'a str>,
}
type Archive = BTreeMap<&'static str, BTreeMap<&'static str, Product<'static>>>;
static CATALOG: LazyLock<Archive> =
    LazyLock::new(|| serde_json::from_str(include_str!("barra1.json")).expect("BARRA catalog"));

pub(super) fn models() -> Vec<Model> {
    let entry = |id, name, products: List| {
        Model::new(id, name, "Bureau of Meteorology", DOCS, products, resolve)
            .lead(0, 1)
            .archived()
            .options(&["variable"])
            .note("1990–2019. Select times inside each file. Use an-* for analyses.")
    };
    const LOCAL: List = &["spec", "slv", "prs", "static"];
    vec![
        entry(
            "barra-r",
            "BARRA-R Australasian regional reanalysis",
            &[
                "spec", "slv", "prs", "mdl", "cld", "an-spec", "an-slv", "an-prs", "an-mdl",
                "an-cld", "static",
            ],
        ),
        entry("barra-sy", "BARRA-SY Sydney 1.5 km", LOCAL),
        entry("barra-ta", "BARRA-TA Tasmania 1.5 km", LOCAL),
        entry("barra-ad", "BARRA-AD Adelaide 1.5 km", LOCAL),
        entry("barra-ph", "BARRA-PH Perth 1.5 km", LOCAL),
    ]
}

pub(super) fn grid(id: &str) -> Option<&'static str> {
    Some(match id {
        "barra-r" => "R",
        "barra-sy" => "SY",
        "barra-ta" => "TA",
        "barra-ad" => "AD",
        "barra-ph" => "PH",
        _ => return None,
    })
}
pub(super) fn variables(id: &str, p: &str) -> List {
    grid(id)
        .and_then(|d| CATALOG.get(d)?.get(p))
        .map_or(&[], |x| x.codes.as_slice())
}

fn resolve(q: &Query) -> Result<Vec<Source>> {
    let d = grid(&q.model).context("unknown BARRA area")?;
    let p = q.product.as_str();
    let fields = CATALOG
        .get(d)
        .and_then(|items| items.get(p))
        .context("unknown BARRA product")?;
    let var = if q.variable.is_empty() {
        match p.trim_start_matches("an-") {
            "spec" => "temp_scrn",
            "slv" => "av_temp_scrn",
            "cld" => "area_cld_frac",
            "static" => "topog",
            _ => "air_temp",
        }
    } else {
        q.variable.as_str()
    };
    ensure!(
        fields.codes.contains(&var),
        "unknown variable {var:?} for {} {p}, see 'oxinwp show {}'",
        q.model,
        q.model
    );
    let root = format!("{}BARRA/BARRA_{d}/v1", australia::ROOT);
    let source = |version: &str, url: String| {
        Source::new(format!("bom-{version}"), url).format(Format::Netcdf)
    };
    if p == "static" {
        let code = if d == "R" { "an" } else { "fc" };
        let level = if matches!(var, "height_rho" | "height_theta") {
            "mdl"
        } else {
            "slv"
        };
        return Ok(vec![source(
            "v1",
            format!("{root}/static/{var}-{code}-{level}-PT0H-BARRA_{d}-v1.nc"),
        )]);
    }
    let date = q.date();
    ensure!(
        ("19900101"..="20191231").contains(&date.as_str()),
        "BARRA covers 1990 through 2019"
    );
    let (dir, code, level, hour) = if let Some(k) = p.strip_prefix("an-") {
        ("analysis", "an", k, 0)
    } else {
        ("forecast", "fc", p, 1)
    };
    let ym = q.run.format("%Y/%m");
    let stamp = q.run.format("%Y%m%dT%H00Z");
    let stem = format!("{root}/{dir}/{level}/{var}/{ym}/{var}-{code}-{level}-PT{hour}H-BARRA_{d}");
    let suffix = if fields.plain.contains(&var) {
        "nc"
    } else {
        "sub.nc"
    };
    // Both revisions occur in the same month. Prefer the revision seen
    // for the reference cycle, then try the alternate at the same time.
    let versions = if fields.v11.contains(&var) {
        ["v1.1", "v1"]
    } else {
        ["v1", "v1.1"]
    };
    Ok(versions
        .map(|v| source(v, format!("{stem}-{v}-{stamp}.{suffix}")))
        .into())
}
