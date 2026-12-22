//! Opt-in, declarative catalogs. A process can install one complete document.
//! The built-in model IDs remain reserved. Registration never contacts a server.
use super::{Format, List, Model, Query, Source, builtin};
use anyhow::{Context, Result, ensure};
use reqwest::Url;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, HashSet},
    fs::File,
    io::Read,
    path::Path,
    sync::{LazyLock, OnceLock},
};

const MAX_BYTES: u64 = 1_048_576;
static CATALOG: OnceLock<Document> = OnceLock::new();

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    version: u8,
    models: Vec<Definition>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Definition {
    id: String,
    name: String,
    provider: String,
    docs: String,
    #[serde(default)]
    aliases: Vec<String>,
    products: Vec<String>,
    cycles: Vec<u32>,
    #[serde(default)]
    first_hour: u16,
    max_hour: u16,
    step: u16,
    #[serde(default)]
    options: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    notes: String,
    #[serde(default)]
    archive: bool,
    bounds: Option<[f64; 4]>,
    mirrors: Vec<Mirror>,
    #[serde(skip)]
    labels: OnceLock<Labels>,
}

// Borrow the owned strings in the installed document. No leaked allocations
// or references to temporary JSON buffers are needed for the static Model API.
struct Labels {
    products: Vec<&'static str>,
    aliases: Vec<&'static str>,
    options: Vec<&'static str>,
    variables: Vec<&'static str>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Mirror {
    name: String,
    url: String,
    index: Option<String>,
    format: Option<Format>,
}

fn token(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && s != "."
        && !s.contains("..")
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

fn values(items: &[String]) -> Result<()> {
    ensure!(
        !items.is_empty()
            && items.len() <= 2048
            && items.iter().all(|s| token(s))
            && items.iter().collect::<HashSet<_>>().len() == items.len(),
        "expected 1..2048 unique product or option codes"
    );
    Ok(())
}

fn endpoint(template: &str) -> Result<()> {
    let tail = template
        .strip_prefix("https://")
        .context("expected an HTTPS URL")?;
    let host = tail.split(['/', '?', '#']).next().unwrap_or_default();
    ensure!(
        !host.is_empty()
            && !host.contains(['{', '}', '@', '\\'])
            && !template.contains(['#', '\\'])
            && template.len() <= 4096
            && !template
                .chars()
                .any(|c| c.is_control() || c.is_whitespace()),
        "use a fixed HTTPS host without credentials, spaces or fragments"
    );
    let url = Url::parse(template)?;
    ensure!(
        url.host_str().is_some() && url.username().is_empty() && url.password().is_none(),
        "invalid catalog URL"
    );
    Ok(())
}

impl Mirror {
    fn expand(&self, q: &Query) -> Result<Source> {
        let mut source =
            Source::new(&self.name, &self.url).format(self.format.unwrap_or(Format::Grib));
        source.index = self.index.clone();
        for text in std::iter::once(&mut source.url).chain(source.index.iter_mut()) {
            for (key, value) in [
                ("{product}", &q.product),
                ("{member}", &q.member),
                ("{region}", &q.region),
                ("{variable}", &q.variable),
                ("{level}", &q.level),
            ] {
                if text.contains(key) {
                    ensure!(!value.is_empty(), "missing declared values for {key}");
                    *text = text.replace(key, value);
                }
            }
        }
        source.at(q.run, q.hour)
    }
}

impl Definition {
    fn fill(&self, q: &mut Query) -> Result<()> {
        for (key, value) in [
            ("member", &mut q.member),
            ("region", &mut q.region),
            ("variable", &mut q.variable),
            ("level", &mut q.level),
        ] {
            if let Some(codes) = self.options.get(key) {
                if value.is_empty() {
                    value.clone_from(&codes[0]);
                }
                ensure!(
                    codes.contains(value),
                    "unknown --{key} value for {}",
                    self.id
                );
            }
        }
        Ok(())
    }

    fn validate(&self, ids: &mut HashSet<String>) -> Result<()> {
        for name in std::iter::once(&self.id).chain(&self.aliases) {
            ensure!(
                token(name)
                    && name.as_bytes()[0].is_ascii_alphanumeric()
                    && ids.insert(name.to_ascii_lowercase()),
                "invalid or duplicate model ID or alias {name:?}"
            );
        }
        ensure!(
            self.id == self.id.to_ascii_lowercase(),
            "use a lowercase model ID"
        );
        ensure!(
            !self.name.trim().is_empty()
                && !self.provider.trim().is_empty()
                && [&self.name, &self.provider, &self.notes]
                    .iter()
                    .all(|v| !v.chars().any(char::is_control)),
            "expected printable model labels"
        );
        endpoint(&self.docs)?;
        ensure!(
            !self.docs.contains(['{', '}']),
            "documentation URL cannot be a template"
        );
        values(&self.products)?;
        ensure!(
            self.cycles.iter().all(|&h| h < 24) && self.cycles.windows(2).all(|p| p[0] < p[1]),
            "cycles must be increasing, unique UTC hours"
        );
        ensure!(
            self.step > 0
                && self.first_hour <= self.max_hour
                && self.first_hour.is_multiple_of(self.step)
                && self.max_hour.is_multiple_of(self.step),
            "invalid lead range or step"
        );
        if let Some([west, south, east, north]) = self.bounds {
            ensure!(
                (-180.0..=180.).contains(&west)
                    && (-180.0..=180.).contains(&east)
                    && (-90.0..=90.).contains(&south)
                    && (south..=90.).contains(&north),
                "invalid bounds, use west, south, east, north"
            );
        }
        for (key, codes) in &self.options {
            ensure!(
                matches!(key.as_str(), "level" | "region" | "member" | "variable"),
                "unknown option {key}"
            );
            values(codes)?;
        }
        ensure!(
            (1..=8).contains(&self.mirrors.len()),
            "supply one to eight mirrors"
        );
        let mut names = HashSet::new();
        let mut q = Query::new(&self.id, chrono::DateTime::UNIX_EPOCH, self.first_hour)
            .product(&self.products[0]);
        self.fill(&mut q)?;
        for mirror in &self.mirrors {
            ensure!(
                token(&mirror.name) && names.insert(&mirror.name),
                "invalid or duplicate mirror name"
            );
            endpoint(&mirror.url)?;
            if let Some(index) = &mirror.index {
                endpoint(index)?;
                ensure!(
                    matches!(mirror.format, None | Some(Format::Grib)),
                    "only GRIB mirrors accept a field index"
                );
            }
            if self.products.len() > 1 {
                ensure!(
                    mirror.url.contains("{product}"),
                    "multiple products require a product token"
                );
            }
            for key in self.options.keys() {
                ensure!(
                    mirror.url.contains(&format!("{{{key}}}")),
                    "missing {key} token in data URL"
                );
            }
            mirror.expand(&q)?;
        }
        Ok(())
    }

    fn labels(&'static self) -> &'static Labels {
        self.labels.get_or_init(|| Labels {
            products: self.products.iter().map(String::as_str).collect(),
            aliases: self.aliases.iter().map(String::as_str).collect(),
            options: self.options.keys().map(String::as_str).collect(),
            variables: self
                .options
                .get("variable")
                .into_iter()
                .flatten()
                .map(String::as_str)
                .collect(),
        })
    }

    fn model(&'static self) -> Model {
        let labels = self.labels();
        let mut m = Model::new(
            &self.id,
            &self.name,
            &self.provider,
            &self.docs,
            &labels.products,
            resolve,
        )
        .aliases(&labels.aliases)
        .options(&labels.options)
        .cycles(&self.cycles)
        .first(self.first_hour)
        .lead(self.max_hour, self.step)
        .note(&self.notes);
        m.archive = self.archive;
        m
    }
}

fn definition(id: &str) -> Option<&'static Definition> {
    CATALOG.get()?.models.iter().find(|m| m.id == id)
}

fn resolve(q: &Query) -> Result<Vec<Source>> {
    let m = definition(&q.model).context("missing custom model definition")?;
    m.mirrors.iter().map(|s| s.expand(q)).collect()
}

pub(super) fn defaults(q: &mut Query) -> Result<()> {
    if let Some(def) = definition(&q.model) {
        def.fill(q)?;
    }
    Ok(())
}

pub(super) fn variables(id: &str) -> Option<List> {
    definition(id).map(|def| def.labels().variables.as_slice())
}

#[cfg(feature = "grid")]
pub(crate) fn covers(id: &str, lat: f64, lon: f64) -> bool {
    let Some([west, south, east, north]) = definition(id).and_then(|d| d.bounds) else {
        return false;
    };
    let contains = |x| {
        if west <= east {
            (west..=east).contains(&x)
        } else {
            x >= west || x <= east
        }
    };
    (south..=north).contains(&lat) && (contains(lon) || lon == -180. && contains(180.))
}

pub(super) fn all() -> &'static [Model] {
    static MERGED: LazyLock<Vec<Model>> = LazyLock::new(|| {
        let mut models = builtin().to_vec();
        models.extend(
            CATALOG
                .get()
                .expect("catalog installed")
                .models
                .iter()
                .map(Definition::model),
        );
        models.sort_unstable_by_key(|m| m.id);
        models
    });
    if CATALOG.get().is_some() {
        &MERGED
    } else {
        builtin()
    }
}

/// Install a trusted local JSON file alongside the built-in models. The file
/// must be version 1 and at most one MiB. A process can install one catalog.
/// Invalid documents leave the registry unchanged. No network I/O is performed.
pub fn load_catalog(path: impl AsRef<Path>) -> Result<usize> {
    let file = File::open(path.as_ref()).context("opening model catalog")?;
    ensure!(file.metadata()?.is_file(), "catalog must be a regular file");
    let mut data = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut data)?;
    register_catalog(&data)
}

/// Install a complete version 1 catalog from UTF-8 JSON. See [load_catalog].
pub fn register_catalog(data: &[u8]) -> Result<usize> {
    ensure!(
        data.len() as u64 <= MAX_BYTES,
        "model catalog exceeds one MiB"
    );
    let doc: Document = serde_json::from_slice(data).context("invalid model catalog JSON")?;
    let n = doc.models.len();
    ensure!(
        doc.version == 1 && (1..=256).contains(&n),
        "expected version 1 and 1..256 models"
    );
    let mut ids = builtin()
        .iter()
        .flat_map(|m| std::iter::once(m.id).chain(m.aliases.iter().copied()))
        .map(str::to_ascii_lowercase)
        .collect::<HashSet<_>>();
    for def in &doc.models {
        def.validate(&mut ids)
            .with_context(|| format!("invalid definition for {:?}", def.id))?;
    }
    ensure!(
        CATALOG.set(doc).is_ok(),
        "a custom catalog is already installed in this process"
    );
    Ok(n)
}
