//! Built-in forecast products. Resolution is deterministic and performs no I/O.
use anyhow::{Context, Result, bail, ensure};
use chrono::{DateTime, Duration, Timelike, Utc};
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

pub(crate) mod access;
mod america;
pub(crate) mod archives;
pub(crate) mod argentina;
pub(crate) mod arl;
pub(crate) mod australia;
mod barra;
mod brazil;
mod canada;
pub(crate) mod cpc;
pub(crate) mod custom;
pub(crate) mod gdex;
pub(crate) mod godae;
mod ndfd;
mod nmme;
pub use custom::{load_catalog, register_catalog};
pub(crate) mod central;
pub(crate) mod denmark;
pub(crate) mod eagle;
mod environment;
mod europe;
pub(crate) mod finland;
mod france;
mod guidance;
mod guidance_archives;
pub(crate) mod iberia;
pub(crate) mod ireland;
pub(crate) mod italy;
mod japan;
mod local_dwd;
pub(crate) mod nasa;
pub(crate) mod nordic;
mod norway;
mod nssl;
pub(crate) mod nwps;
pub(crate) mod ofs;
pub(crate) mod pacific;
pub(crate) mod pannonian;
mod poland;
pub(crate) mod psl;
pub(crate) mod reanalysis;
pub(crate) mod wis;

type List = &'static [&'static str];
const SYNOPTIC: &[u32] = &[0, 6, 12, 18];
const TWICE: &[u32] = &[0, 12];
const THREE: &[u32] = &[0, 3, 6, 9, 12, 15, 18, 21];

#[derive(Debug, Clone, Serialize)]
pub struct Model {
    pub id: &'static str,
    pub name: &'static str,
    pub provider: &'static str,
    pub docs: &'static str,
    pub aliases: List,
    /// The first product is the default.
    pub products: List,
    /// UTC hours. Empty for models running every hour or more frequently.
    pub cycles: &'static [u32],
    /// Interval within each permitted hour. 60 means only minute zero.
    pub cycle_minutes: u32,
    pub max_hour: u16,
    pub step: u16,
    pub first_hour: u16,
    pub options: List,
    pub notes: &'static str,
    pub archive: bool,
    /// Last published initialization, inclusive. Forecasts may verify later.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_run: Option<DateTime<Utc>>,
    #[serde(skip)]
    resolver: fn(&Query) -> Result<Vec<Source>>,
}

impl Model {
    fn new(
        id: &'static str,
        name: &'static str,
        provider: &'static str,
        docs: &'static str,
        products: List,
        resolver: fn(&Query) -> Result<Vec<Source>>,
    ) -> Self {
        Self {
            id,
            name,
            provider,
            docs,
            products,
            resolver,
            aliases: &[],
            cycles: SYNOPTIC,
            cycle_minutes: 60,
            max_hour: 384,
            step: 1,
            first_hour: 0,
            options: &[],
            notes: "",
            archive: false,
            last_run: None,
        }
    }
    fn aliases(mut self, aliases: List) -> Self {
        self.aliases = aliases;
        self
    }
    fn cycles(mut self, cycles: &'static [u32]) -> Self {
        self.cycles = cycles;
        self
    }
    fn lead(mut self, max: u16, step: u16) -> Self {
        self.max_hour = max;
        self.step = step;
        self
    }
    fn first(mut self, hour: u16) -> Self {
        self.first_hour = hour;
        self
    }
    fn options(mut self, options: List) -> Self {
        self.options = options;
        self
    }
    fn note(mut self, notes: &'static str) -> Self {
        self.notes = notes;
        self
    }
    fn archived(mut self) -> Self {
        self.archive = true;
        self
    }
    fn archived_through(mut self, last: DateTime<Utc>) -> Self {
        self.last_run = Some(last);
        self.archived()
    }

    pub fn has_cycle(&self, hour: u32) -> bool {
        hour < 24 && (self.cycles.is_empty() || self.cycles.contains(&hour))
    }

    /// Nominal product schedule, independent of archive gaps and forecast lead.
    pub fn scheduled(&self, product: &str, run: DateTime<Utc>) -> bool {
        if self.last_run.is_some_and(|last| run > last)
            || !self.has_cycle(run.hour())
            || !run.minute().is_multiple_of(self.cycle_minutes)
            || run.second() != 0
            || run.nanosecond() != 0
        {
            return false;
        }
        match (self.id, product) {
            (id, _) if self.provider == "NOAA CPC" && id.starts_with("cpc-") => {
                chrono::Datelike::day(&run) == 8
            }
            (id, p) if access::regional(id) => {
                p.starts_with("analysis") || SYNOPTIC.contains(&run.hour())
            }
            ("inca-si", "" | "hourly") => run.minute() == 0,
            ("snow4", "gdn" | "gwn") => run.hour() == 12,
            ("barents-eps-archive", "mean" | "std") => run.hour() == 0,
            (id, _) if self.provider == "MET Norway" => norway::scheduled(id, run),
            ("cansips" | "cansips-hindcast" | "mmsf", _) => chrono::Datelike::day(&run) == 1,
            ("rrfs-arl", "hi" | "pr") => run.hour() == 0,
            ("ifs-gdex", "an.sfc" | "fc.sfc") => run.hour() == 0,
            ("ifs-gdex", "toga.fc.sfc") => run.hour() == 12,
            ("core-gdex", "day_pgb" | "day_flx") => run.hour() == 0,
            ("core-gdex", "month_pgb" | "month_flx") => {
                run.hour() == 0 && chrono::Datelike::day(&run) == 1
            }
            ("gefs-ncei", "b-2p50") | ("eta-ncei", "early-eta_212" | "meso-eta_211") => {
                TWICE.contains(&run.hour())
            }
            (
                "nmme-cancm3" | "nmme-cancm4" | "nmme-geos5" | "nmme-ccsm4" | "nmme-gemnemo"
                | "nmme-cfsv2",
                _,
            ) => nmme::scheduled(self.id, run.date_naive()),
            _ => true,
        }
    }

    /// Some interval products start after initialization.
    pub fn first_lead(&self, product: &str) -> u16 {
        let product = if product.is_empty() {
            self.products[0]
        } else {
            product
        };
        match (self.id, product) {
            ("rrfs-ready", "firewx") => 1,
            ("nora3", "full-sfx") => 6,
            ("geos-fp", p) if p.starts_with("tavg3") => 3,
            ("geos-fp", "inst1_2d_smp_Nx" | "inst1_2d_lfo_Nx") => 1,
            ("geos-fp", p) if p.starts_with("tavg1") => 1,
            ("geos-cf", "ghg") => 3,
            ("geos-cf", "htf") => 0,
            ("geos-cf", _) => 1,
            ("ifs" | "ifs-01" | "ifs-04" | "aifs-ens", p) if p.split('-').any(|s| s == "ep") => 240,
            ("arome-om", "HP3" | "IP4") | ("rrfs", "subh") => 1,
            ("gefs-ncei", "b-2p50") => 90,
            ("ruc", "211") => 3,
            ("cfs", "ocn") => 6,
            ("ukmo-wis", "forecast") => 3,
            ("besm-atmos", "GPOSNMC") => 24,
            ("core", "f003") => 3,
            ("dafs", "ifi.ak" | "ifi.conus") => 1,
            ("nwm-medium", "land" | "terrain_rt") => 3,
            ("nwm-long", "land") => 24,
            ("glmp-subh", "00") => 1,
            ("uvi", "noontime") => 24,
            ("gomofs" | "wcofs", "fields" | "regulargrid") => 3,
            ("cbofs" | "ciofs" | "dbofs" | "tbofs", "fields" | "regulargrid")
            | ("gomofs" | "wcofs", "2ds") => 1,
            _ => self.first_hour,
        }
    }
}

/// All built-in models plus an optional, explicitly installed local catalog.
pub fn models() -> &'static [Model] {
    custom::all()
}

fn builtin() -> &'static [Model] {
    static MODELS: LazyLock<Vec<Model>> = LazyLock::new(|| {
        let mut m = america::models();
        m.push(argentina::model());
        m.extend(archives::models());
        m.extend(nmme::models());
        m.extend(cpc::models());
        m.push(ndfd::model_spec());
        m.push(godae::model_spec());
        m.extend(gdex::models());
        m.extend(arl::models());
        m.extend(access::models());
        m.extend(australia::models());
        m.extend(barra::models());
        m.extend(brazil::models());
        m.extend(denmark::models());
        m.extend(eagle::models());
        m.extend(environment::models());
        m.extend(europe::models());
        m.extend(guidance_archives::models());
        m.extend(local_dwd::models());
        m.extend(finland::models());
        m.extend(pacific::models());
        m.extend(ireland::models());
        m.extend(france::models());
        m.extend(guidance::models());
        m.extend(iberia::models());
        m.extend(italy::models());
        m.extend(nasa::models());
        m.extend(nordic::models());
        m.extend(norway::models());
        m.push(nwps::model());
        m.extend(pannonian::models());
        m.extend(nssl::models());
        m.extend(ofs::models());
        m.extend(poland::models());
        m.extend(psl::models());
        m.extend(reanalysis::models());
        m.extend(wis::models());
        m.extend(japan::models());
        m.extend(canada::models());
        m.extend(central::models());
        m.sort_unstable_by_key(|x| x.id);
        m
    });
    &MODELS
}

pub fn model(id: &str) -> Result<&'static Model> {
    models()
        .iter()
        .find(|m| {
            m.id.eq_ignore_ascii_case(id) || m.aliases.iter().any(|a| a.eq_ignore_ascii_case(id))
        })
        .with_context(|| format!("unknown model {id:?}, use 'oxinwp models' to list model IDs"))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Source {
    pub name: String,
    pub url: String,
    pub index: Option<String>,
    pub format: Format,
    /// STAC search body, when the provider issues temporary asset URLs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stac: Option<serde_json::Value>,
    /// A rolling provider key can refer to different runs over its lifetime.
    /// Check the embedded GRIB reference time and include it in the cache key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_run: Option<DateTime<Utc>>,
    /// Files containing one small physical GRIB message can be read in a
    /// single range request. The reader still checks length and framing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub single_message: bool,
    /// The server produces a bounded selection on demand without HTTP ranges.
    /// The complete selected response counts against the caller's byte limit.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub generated: bool,
    /// Exact member to read from a provider archive. Also part of the cache key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zip_member: Option<ZipMember>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ZipMember {
    /// The entire ZIP holds one grid file.
    Single(String),
    /// Read only this member of a larger archive using HTTP ranges.
    Indexed(String),
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Arl,
    Ndfd,
    Grads,
    Om,
    FortranGrib,
    Dap,
    Navy,
    Wmo,
    Grib,
    Netcdf,
    Gzip,
    GzipNetcdf,
    Bzip2,
    SnowZip,
    ZipNetcdf,
    ZipGrib,
    Tar,
    Other,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Arl => "arl",
            Self::Grads => "dat",
            Self::Om => "om",
            Self::FortranGrib | Self::Ndfd => "grib2",
            Self::Dap => "dods",
            Self::Navy => "grib2",
            Self::Wmo => "grib",
            Self::Grib => "grib2",
            Self::Netcdf => "nc",
            Self::Gzip => "gz",
            Self::GzipNetcdf => "nc.gz",
            Self::Bzip2 => "bz2",
            Self::SnowZip => "asc.zip",
            Self::ZipNetcdf => "nc",
            Self::ZipGrib => "grib",
            Self::Tar => "tar",
            Self::Other => "bin",
        }
    }
}

impl Source {
    /// Stable key including any query parameters redacted from receipts.
    pub fn id(&self) -> String {
        blake3::hash(&serde_json::to_vec(self).expect("source serialization"))
            .to_hex()
            .to_string()
    }
    pub fn new(name: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            url: url.into(),
            index: None,
            format: Format::Grib,
            stac: None,
            expected_run: None,
            single_message: false,
            generated: false,
            zip_member: None,
        }
    }
    pub fn idx(mut self) -> Self {
        self.index = Some(format!("{}.idx", self.url));
        self
    }
    pub fn index(mut self, url: impl Into<String>) -> Self {
        self.index = Some(url.into());
        self
    }
    pub fn format(mut self, format: Format) -> Self {
        self.format = format;
        self
    }

    /// Expand time and lead placeholders on a direct data URL and its index.
    /// No scripting, environment interpolation or provider configuration is involved.
    pub fn at(mut self, run: DateTime<Utc>, hour: u16) -> Result<Self> {
        ensure!(
            self.stac.is_none(),
            "only direct URL templates are supported"
        );
        ensure!(
            run.minute() == 0 && run.second() == 0 && run.nanosecond() == 0,
            "use a whole UTC hour"
        );
        let valid = run
            .checked_add_signed(Duration::hours(i64::from(hour)))
            .context("valid time out of range")?;
        let fields = [
            ("{year}", run.format("%Y").to_string()),
            ("{month}", run.format("%m").to_string()),
            ("{day}", run.format("%d").to_string()),
            ("{date}", run.format("%Y%m%d").to_string()),
            ("{cycle}", run.format("%H").to_string()),
            ("{run}", run.format("%Y%m%d%H").to_string()),
            ("{hour}", hour.to_string()),
            ("{f02}", format!("{hour:02}")),
            ("{f03}", format!("{hour:03}")),
            ("{valid}", valid.format("%Y%m%d%H").to_string()),
        ];
        for text in std::iter::once(&mut self.url).chain(self.index.iter_mut()) {
            for (field, value) in &fields {
                if text.contains(field) {
                    *text = text.replace(field, value);
                }
            }
            ensure!(!text.contains(['{', '}']), "unknown template field");
        }
        Ok(self)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Query {
    pub model: String,
    pub run: DateTime<Utc>,
    pub hour: u16,
    #[serde(default)]
    pub product: String,
    #[serde(default)]
    pub member: String,
    #[serde(default)]
    pub region: String,
    #[serde(default)]
    pub storm: String,
    #[serde(default)]
    pub variable: String,
    #[serde(default)]
    pub level: String,
}

macro_rules! setters {
    ($($key:ident),*) => {$(
        pub fn $key(mut self, value:impl Into<String>) -> Self {self.$key = value.into(); self}
    )*};
}

impl Query {
    pub fn new(model: impl Into<String>, run: DateTime<Utc>, hour: u16) -> Self {
        Self {
            model: model.into(),
            run,
            hour,
            product: String::new(),
            member: String::new(),
            region: String::new(),
            storm: String::new(),
            variable: String::new(),
            level: String::new(),
        }
    }
    setters!(product, member, region, storm, variable, level);

    /// Set the initialization from an exact UTC valid time and this query's lead.
    /// Includes subhourly offsets and collection averaging conventions.
    pub fn at_valid(mut self, valid: DateTime<Utc>) -> Result<Self> {
        let m = model(&self.model)?;
        ensure!(
            m.id != "ndfd",
            "NDFD bundles contain many valid times, use ndfd --valid or give an issue minute"
        );
        self.model = m.id.into();
        if self.product.is_empty() {
            self.product = m.products[0].into();
        }
        ensure!(
            m.id != "wrf-ar" || self.product != "24H",
            "multiple cycles share a daily timestamp, supply the run explicitly"
        );
        if matches!(m.id, "cansips" | "cansips-hindcast" | "mmsf") {
            self.run = valid
                .checked_sub_months(self.month_offset()?)
                .context("seasonal date out of range")?;
            let q = self.normalized()?;
            ensure!(q.valid_time()? == valid, "use the first of the valid month");
            return Ok(q);
        }
        if m.id == "snow4" {
            self.run = valid;
            let lag = valid - local_dwd::snow_time(&self)?;
            self.run = valid
                .checked_add_signed(lag)
                .context("snow run out of range")?;
            return self.normalized();
        }
        // Use a midnight reference to compute the collection offset before
        // checking lead limits and cycle restrictions on the actual run.
        self.run = valid
            .date_naive()
            .and_time(chrono::NaiveTime::MIN)
            .and_utc();
        let offset = self.valid_time()? - self.run;
        self.run = valid
            .checked_sub_signed(offset)
            .context("run out of range")?;
        let q = self.normalized()?;
        ensure!(q.valid_time()? == valid, "no matching initialization");
        Ok(q)
    }

    fn month_offset(&self) -> Result<chrono::Months> {
        if self.model.eq_ignore_ascii_case("mmsf") {
            let p = if self.product.is_empty() {
                "1m"
            } else {
                &self.product
            };
            let n = guidance_archives::MONTHS
                .iter()
                .position(|&m| m == p)
                .context("select 1m through 7m")?;
            Ok(chrono::Months::new(n as u32 + 1))
        } else {
            canada::months(&self.product)
        }
    }

    pub fn valid_time(&self) -> Result<DateTime<Utc>> {
        let minutes = match self.model.to_ascii_lowercase().as_str() {
            "meander" => pannonian::minute(&self.level)?,
            "snow4" => return local_dwd::snow_time(self),
            "cansips" | "cansips-hindcast" | "mmsf" => {
                return self
                    .run
                    .checked_add_months(self.month_offset()?)
                    .context("seasonal date out of range");
            }
            // SMN day files are dated at UTC midnight, even for a later cycle.
            "wrf-ar" | "wrfdetar" | "smn-wrf" if self.product == "24H" => {
                return self
                    .run
                    .date_naive()
                    .and_hms_opt(0, 0, 0)
                    .map(|d| d.and_utc())
                    .and_then(|d| d.checked_add_signed(Duration::hours(i64::from(self.hour))))
                    .context("valid time out of range");
            }
            "geos-fp" | "geos-fp-das" | "geos-cf" | "geos-cf-ana" => {
                return nasa::time(self, model(&self.model)?);
            }
            "gtgn" if !self.product.is_empty() => self.product.parse::<u8>()?,
            "glmp-subh" if self.product.is_empty() => 15,
            "glmp-subh" => self.product.parse::<u8>()?,
            "rtma-ru" if !self.level.is_empty() => self.level.parse::<u8>()?,
            _ => 0,
        };
        self.run
            .checked_add_signed(Duration::hours(i64::from(self.hour)))
            .and_then(|t| t.checked_add_signed(Duration::minutes(i64::from(minutes))))
            .context("valid time out of range")
    }

    /// Compact UTC stamp, retaining minutes for subhourly runs.
    pub fn run_id(&self) -> String {
        self.run
            .format(if self.run.minute() == 0 {
                "%Y%m%d%H"
            } else {
                "%Y%m%d%H%M"
            })
            .to_string()
    }

    /// Validate inputs and normalize aliases and the default product.
    pub fn normalized(&self) -> Result<Self> {
        let m = model(&self.model)?;
        if let Some(last) = m.last_run {
            ensure!(
                self.run <= last,
                "{} is archived. Its final run was {}.",
                m.id,
                last.format("%Y-%m-%d %HZ")
            );
        }
        ensure!(
            m.scheduled(&self.product, self.run),
            "invalid {} run {}, check UTC cycles",
            m.id,
            self.run
        );
        let first = m.first_lead(&self.product);
        ensure!(
            (first..=m.max_hour).contains(&self.hour) && self.hour.is_multiple_of(m.step),
            "{} forecast hours must be in {}..={} at {} h intervals",
            m.id,
            first,
            m.max_hour,
            m.step
        );
        let mut q = self.clone();
        q.model = m.id.into();
        if q.product.is_empty() {
            q.product = access::product(m.id, &q.member)
                .unwrap_or(m.products[0])
                .into();
        }
        ensure!(
            m.products.contains(&q.product.as_str()),
            "unknown product {:?} for {}, choose from {}",
            q.product,
            m.id,
            m.products.join(", ")
        );
        custom::defaults(&mut q)?;
        for (key, value) in [
            ("member", &q.member),
            ("region", &q.region),
            ("storm", &q.storm),
            ("variable", &q.variable),
            ("level", &q.level),
        ] {
            if value.is_empty() {
                continue;
            }
            ensure!(m.options.contains(&key), "{} does not accept --{key}", m.id);
            ensure!(
                value.len() <= 100
                    && value != "."
                    && !value.contains("..")
                    && value
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c)),
                "invalid --{key} value"
            );
        }
        Ok(q)
    }

    pub fn resolve(&self) -> Result<Vec<Source>> {
        let q = self.normalized()?;
        let m = model(&q.model)?;
        (m.resolver)(&q)
    }
    fn date(&self) -> String {
        self.run.format("%Y%m%d").to_string()
    }
    fn cycle(&self) -> String {
        self.run.format("%H").to_string()
    }
    fn member_id(&self, first: u16, last: u16) -> Result<u16> {
        if self.member.is_empty() {
            return Ok(first);
        }
        let v = self
            .member
            .parse()
            .context("expected numeric ensemble member")?;
        ensure!(
            (first..=last).contains(&v),
            "member must be {first}..={last}"
        );
        Ok(v)
    }
    fn area<'a>(&'a self, options: &'a [&str]) -> Result<&'a str> {
        if self.region.is_empty() {
            return Ok(options[0]);
        }
        ensure!(
            options.contains(&self.region.as_str()),
            "choose a region from {}",
            options.join(", ")
        );
        Ok(&self.region)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ids_are_unique_and_products_resolve() {
        let mut ids = std::collections::HashSet::new();
        for m in models() {
            for id in std::iter::once(&m.id).chain(m.aliases) {
                assert!(ids.insert(id.to_ascii_lowercase()), "duplicate {id}");
            }
            for product in m.products {
                let run = "2026-12-18T00:00:00Z"
                    .parse::<DateTime<Utc>>()
                    .unwrap()
                    .with_hour(*m.cycles.first().unwrap_or(&0))
                    .unwrap();
                let mut q = Query::new(m.id, run, m.first_lead(product)).product(*product);
                if m.id == "stage4" && product.ends_with("24h") {
                    q.run = run.with_hour(12).unwrap();
                }
                if let Some(t) = match (m.id, *product) {
                    ("nam", _) => Some("2026-11-03T06:00:00Z"),
                    ("snow4", "gdn" | "gwn") => Some("2026-12-18T12:00:00Z"),
                    ("cansips" | "mmsf", _) => Some("2026-12-01T00:00:00Z"),
                    (
                        "cansips-hindcast" | "nora10" | "nora3-sealevel" | "nora10ei"
                        | "nora10ei-wind" | "nora10ei-annual",
                        _,
                    ) => Some("2010-01-01T00:00:00Z"),
                    ("nora3-atmos" | "nora3-wave" | "norac-wave", _) => {
                        Some("2019-01-01T00:00:00Z")
                    }
                    ("armr-arl", _) => Some("2008-07-29T12:00:00Z"),
                    (id, _) if id.starts_with("cpc-") => Some("2025-01-08T00:00:00Z"),
                    ("wrf-nardda", _) => Some("2025-01-01T00:00:00Z"),
                    ("rsm-daily", _) => Some("2005-01-01T00:00:00Z"),
                    ("auswave-g" | "auswave-nat", _) => Some("2024-12-09T00:00:00Z"),
                    (id, _) if id.starts_with("access-s2") => Some("2005-01-01T00:00:00Z"),
                    (id, _) if id.starts_with("access-") => Some("2023-01-01T00:00:00Z"),
                    ("msm-2011" | "jma-precip-2011", _) => Some("2011-03-11T00:00:00Z"),
                    ("ngm-arl", _) => Some("1995-01-01T00:00:00Z"),
                    ("edas-arl", "80km") => Some("2001-01-01T00:00:00Z"),
                    ("edas-arl", _) | ("gdas-arl", "0p50") | ("narr-arl", _) => {
                        Some("2015-01-01T00:00:00Z")
                    }
                    ("fnl-arl", _) => Some("2000-01-01T00:00:00Z"),
                    ("gfs-arl", "0p25-v1") => Some("2017-01-01T00:00:00Z"),
                    ("hrrr-arl", "conus-v1") => Some("2018-01-01T00:00:00Z"),
                    ("rrfs-arl", _) => Some("2026-12-01T00:00:00Z"),
                    ("wrf27-arl", _) => Some("2001-01-01T00:00:00Z"),
                    ("mm5-arl", _) => Some("1984-01-01T00:00:00Z"),
                    ("cfsr-arl", _) => Some("1994-10-23T00:00:00Z"),
                    ("wrf-costex", _) => Some("2010-10-18T18:00:00Z"),
                    ("wrf-captex", _) => Some("1983-09-18T07:00:00Z"),
                    ("nam-arl" | "hrrr-arl" | "gfs-arl" | "gdas-arl" | "reanalysis-arl", _) => {
                        Some("2025-01-01T00:00:00Z")
                    }
                    ("cfsr", _) => Some("2009-01-01T00:00:00Z"),
                    ("fnl" | "gdas-sflux" | "gdas-fnl" | "gfs-gdex" | "cfsv2-gdex", _) => {
                        Some("2025-01-01T00:00:00Z")
                    }
                    ("core-gdex", _) => Some("2024-01-01T00:00:00Z"),
                    ("ifs-gdex", "toga.fc.sfc") => Some("2025-01-01T12:00:00Z"),
                    ("ifs-gdex", _) => Some("2025-01-01T00:00:00Z"),
                    ("nmme-cancm3", _) => Some("2019-01-01T00:00:00Z"),
                    ("nmme-geos5", _) => Some("2025-01-01T09:00:00Z"),
                    ("nmme-cfsv2", _) => Some("2025-02-01T00:00:00Z"),
                    ("nmme-cancm4" | "nmme-gemnemo" | "nmme-ccsm4", _) => {
                        Some("2024-01-01T00:00:00Z")
                    }
                    ("eta-ncei", _) => Some("2004-01-01T00:00:00Z"),
                    ("gefs-ncei", _) => Some("2020-09-01T00:00:00Z"),
                    ("nam-ncei", _) => Some("2025-01-01T00:00:00Z"),
                    ("gfs-ncei", "0p50-fcst") => Some("2023-01-01T00:00:00Z"),
                    _ => None,
                } {
                    q.run = t.parse().unwrap();
                }
                if m.id == "ruc" {
                    q.run = if matches!(*product, "211" | "236") {
                        "2005-05-01T00:00:00Z"
                    } else {
                        "2012-01-01T00:00:00Z"
                    }
                    .parse()
                    .unwrap();
                }
                if m.id == "ifs-04" {
                    q.run = "2025-01-01T00:00:00Z".parse().unwrap();
                }
                if m.id == "rrfs-retro" {
                    q.run = "2024-05-20T00:00:00Z".parse().unwrap();
                }
                if m.id == "nssl-wrf" && *product == "1km" {
                    q.run = run.with_hour(6).unwrap();
                }
                if barra::grid(m.id).is_some() {
                    q.run = "2010-01-01T00:00:00Z".parse().unwrap();
                }
                if m.id.ends_with("reforecast") || m.id.starts_with("20cr-") {
                    q.run = "2005-01-01T00:00:00Z".parse().unwrap();
                }
                if m.id == "ncep-r1" {
                    q.run = "2025-01-01T00:00:00Z".parse().unwrap();
                }
                if m.id == "cosmo-rea6" {
                    q.run = "2018-01-01T00:00:00Z".parse().unwrap();
                }
                if matches!(m.id, "hirlam" | "fourcastnet-v1") {
                    q.run = "2021-01-01T00:00:00Z".parse().unwrap();
                }
                if m.options.contains(&"storm") {
                    q.storm = "05s".into();
                }
                let sources = q.resolve().unwrap_or_else(|e| panic!("{q:?} {e}"));
                assert!(!sources.is_empty());
                for s in sources {
                    for url in std::iter::once(s.url).chain(s.index) {
                        assert!(
                            url.starts_with("https://")
                                && !url.contains('{')
                                && !url[8..].contains("//"),
                            "{url}"
                        );
                        reqwest::Url::parse(&url).unwrap();
                    }
                }
            }
        }
    }
}
