//! Versioned Bureau of Meteorology reanalysis monthly NetCDF files.
use super::*;
use std::collections::BTreeMap;

pub(crate) const ROOT: &str = "https://bom-opendata-climate.s3.ap-southeast-2.amazonaws.com/";
const DOCS: &str = "https://registry.opendata.aws/australian-bureau-of-meteorology-barra-2/";

struct Fields {
    names: Vec<&'static str>,
    revisions: BTreeMap<&'static str, &'static str>,
}
type Groups =
    BTreeMap<&'static str, BTreeMap<&'static str, BTreeMap<&'static str, Vec<&'static str>>>>;

// tools/barra2.py collects the revision of each variable separately. Multiple
// revisions can coexist under one product, in particular for convection.
type Catalog = BTreeMap<&'static str, BTreeMap<&'static str, Fields>>;
static CODES: LazyLock<Catalog> = LazyLock::new(|| {
    let groups: Groups =
        serde_json::from_str(include_str!("barra2.json")).expect("invalid BARRA2 catalog");
    let mut fields = Catalog::new();
    for (domain, products) in groups {
        for (product, versions) in products {
            let mut revisions = BTreeMap::new();
            for (version, codes) in versions {
                for name in codes {
                    assert!(
                        revisions.insert(name, version).is_none(),
                        "duplicate BARRA2 variable"
                    );
                }
            }
            fields.entry(domain).or_default().insert(
                product,
                Fields {
                    names: revisions.keys().copied().collect(),
                    revisions,
                },
            );
        }
    }
    fields
});

fn domain(id: &str) -> Option<&'static str> {
    Some(match id {
        "barra-r2" => "AUS-11",
        "barra-re2" => "AUS-22",
        "barra-c2" => "AUST-04",
        "barra-r2-convective" => "AUST-11",
        "barra-re2-convective" => "AUST-22",
        _ => return None,
    })
}

pub(super) fn variables(id: &str, product: &str) -> List {
    domain(id)
        .and_then(|d| CODES.get(d)?.get(product))
        .map_or(&[], |fields| fields.names.as_slice())
}

pub(super) fn models() -> Vec<Model> {
    let archive = |id, name, products: List| {
        Model::new(id,name,"Bureau of Meteorology",DOCS,products,resolve)
        .cycles(&[0]).lead(0,1).options(&["variable"]).archived()
        .note("One file per month and variable. Use a UTC midnight within the month and --variable CODE. fx is time independent.")
    };
    const REGULAR: List = &["1hr", "3hr", "day", "mon", "fx"];
    vec![
        archive(
            "barra-r2",
            "BARRA-R2 Australasian regional reanalysis",
            REGULAR,
        ),
        archive("barra-re2", "BARRA-RE2 ensemble reanalysis", REGULAR),
        archive(
            "barra-c2",
            "BARRA-C2 Australian convection-permitting reanalysis",
            &["1hr", "20min", "3hr", "day", "mon", "fx"],
        ),
        archive(
            "barra-r2-convective",
            "BARRA-R2 Australian convective diagnostics",
            &["1hr", "day", "mon", "fx"],
        ),
        archive(
            "barra-re2-convective",
            "BARRA-RE2 Australian convective diagnostics",
            &["3hr"],
        ),
    ]
}

fn resolve(q: &Query) -> Result<Vec<Source>> {
    let dom = domain(&q.model).context("unknown BARRA2 grid")?;
    let (run, model) = match dom {
        "AUST-04" => ("hres", "BARRA-C2"),
        "AUS-22" | "AUST-22" => ("eda", "BARRA-RE2"),
        _ => ("hres", "BARRA-R2"),
    };
    let p = q.product.as_str();
    let fields = CODES
        .get(dom)
        .and_then(|items| items.get(p))
        .context("unknown BARRA2 product")?;
    let name = if !q.variable.is_empty() {
        q.variable.as_str()
    } else {
        match (dom, p) {
            (_, "fx") => "orog",
            ("AUST-11", _) => "CAPE",
            ("AUST-22", _) => "BWD06",
            (_, "3hr") => "ta50",
            _ => "tas",
        }
    };
    let (name, version) = fields.revisions.get_key_value(name).with_context(|| {
        format!(
            "unknown variable {name:?} for {} {p}, see 'oxinwp show {}' for case-sensitive codes",
            q.model, q.model
        )
    })?;
    let prefix = format!(
        "BARRA2/output/reanalysis/{dom}/BOM/ERA5/historical/{run}/{model}/v1/{p}/{name}/{version}"
    );
    let mut filename = format!("{name}_{dom}_ERA5_historical_{run}_BOM_{model}_v1");
    if p != "fx" {
        let ym = q.run.format("%Y%m").to_string();
        ensure!(ym.as_str() >= "197901", "BARRA2 starts in January 1979");
        filename.push_str(&format!("_{p}_{ym}-{ym}"));
    }
    Ok(vec![
        Source::new("bom", format!("{ROOT}{prefix}/{filename}.nc")).format(Format::Netcdf),
    ])
}
