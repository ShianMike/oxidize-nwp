//! Live collection and file lookup in the Open-Meteo public database.
//! See <https://registry.opendata.aws/open-meteo/>. With the grid feature,
//! read time series directly from compressed v3 arrays using HTTP ranges.
#[cfg(feature = "grid")]
mod compare;
#[cfg(feature = "grid")]
mod domains;
#[cfg(feature = "grid")]
pub use domains::{Coverage, coverage};
#[cfg(feature = "grid")]
pub(crate) use domains::{ndfd_contains, retro_region};
#[cfg(feature = "grid")]
mod history;
#[cfg(feature = "grid")]
pub use compare::{Column, Comparison, Row, align};
#[cfg(feature = "grid")]
pub use history::{Archive, ArchiveMetadata, History, Period, Segment};
#[cfg(feature = "grid")]
pub(crate) mod native;
#[cfg(feature = "grid")]
mod packing;
#[cfg(feature = "grid")]
mod projection;
#[cfg(feature = "grid")]
mod reader;
#[cfg(feature = "grid")]
pub use reader::{Cell, Read, Series, Transfer, read};
#[cfg(feature = "grid")]
mod storage;
#[cfg(feature = "grid")]
mod variable;
use crate::{Client, Format, Source};
use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

const ROOT: &str = "https://openmeteo.s3.amazonaws.com";

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    /// Each object contains one variable over the forecast.
    Variable,
    /// Each object contains all variables at one valid time.
    Spatial,
}
impl Layout {
    fn prefix(self) -> &'static str {
        match self {
            Self::Variable => "data_run",
            Self::Spatial => "data_spatial",
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Metadata {
    pub reference_time: DateTime<Utc>,
    pub valid_times: Vec<String>,
    pub variables: Vec<String>,
    pub crs_wkt: Option<String>,
    pub completed: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct Run {
    pub model: String,
    pub layout: Layout,
    pub metadata: Metadata,
}

fn validate_id(id: &str) -> Result<()> {
    ensure!(
        !id.is_empty()
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'),
        "invalid collection or variable name"
    );
    Ok(())
}

fn directory(layout: Layout, model: &str, run: DateTime<Utc>) -> Result<String> {
    validate_id(model)?;
    Ok(format!(
        "{ROOT}/{}/{model}/{}",
        layout.prefix(),
        run.format("%Y/%m/%d/%H%MZ")
    ))
}

impl Run {
    fn object(&self, filename: &str) -> Result<Source> {
        let dir = directory(self.layout, &self.model, self.metadata.reference_time)?;
        Ok(Source::new("openmeteo", format!("{dir}/{filename}.om")).format(Format::Om))
    }

    pub fn variable(&self, name: &str) -> Result<Source> {
        validate_id(name)?;
        ensure!(self.layout == Layout::Variable, "expected variable layout");
        ensure!(
            self.metadata.variables.iter().any(|v| v == name),
            "variable {name} unavailable for this run"
        );
        self.object(name)
    }

    pub fn hour(&self, hour: u16) -> Result<Source> {
        ensure!(self.layout == Layout::Spatial, "expected spatial layout");
        let time = self
            .metadata
            .reference_time
            .checked_add_signed(Duration::hours(i64::from(hour)))
            .context("valid time out of range")?;
        self.valid_time(&time.format("%Y-%m-%dT%H:%MZ").to_string())
    }

    /// Select a published timestamp including sub-hourly data.
    pub fn valid_time(&self, valid: &str) -> Result<Source> {
        ensure!(self.layout == Layout::Spatial, "expected spatial layout");
        let time = chrono::NaiveDateTime::parse_from_str(valid, "%Y-%m-%dT%H:%MZ")?;
        ensure!(
            self.metadata.valid_times.iter().any(|t| t == valid),
            "valid time {valid} unavailable for this run"
        );
        self.object(&time.format("%Y-%m-%dT%H%M").to_string())
    }
}

impl Client {
    /// Enumerate collections directly from S3, including newly published products.
    pub async fn om_models(&self, layout: Layout) -> Result<Vec<String>> {
        let prefix = format!("{}/", layout.prefix());
        self.om_folders(&prefix).await
    }

    /// List rolling and historical data prefixes. A prefix can contain only
    /// static metadata, so check its variables before requesting a series.
    pub async fn om_archives(&self) -> Result<Vec<String>> {
        self.om_folders("data/").await
    }

    async fn om_folders(&self, prefix: &str) -> Result<Vec<String>> {
        let mut token = None;
        let mut models = Vec::new();
        loop {
            let page = self.discover("om", prefix, token.as_deref()).await?;
            for e in page.entries.into_iter().filter(|e| e.directory) {
                if let Some(name) = e
                    .path
                    .strip_prefix(prefix)
                    .and_then(|v| v.strip_suffix('/'))
                {
                    validate_id(name)?;
                    models.push(name.to_string());
                }
            }
            if page.continuation.is_none() {
                break;
            }
            ensure!(page.continuation != token, "repeated catalog page");
            token = page.continuation;
        }
        Ok(models)
    }

    /// Resolve latest metadata to a dated run so that the selected data URL is stable.
    pub async fn om_run(
        &self,
        model: &str,
        layout: Layout,
        run: Option<DateTime<Utc>>,
    ) -> Result<Run> {
        validate_id(model)?;
        let url = match run {
            Some(t) => format!("{}/meta.json", directory(layout, model, t)?),
            None => format!("{ROOT}/{}/{model}/latest.json", layout.prefix()),
        };
        let mut metadata: Metadata = serde_json::from_str(
            &self
                .text(&url)
                .await
                .with_context(|| format!("reading {url}"))?,
        )?;
        ensure!(
            run.is_none_or(|t| t == metadata.reference_time),
            "metadata belongs to a different run"
        );
        // Some ensemble manifests include the analysis time even when the
        // bucket starts with the first forecast. Check what actually exists.
        if layout == Layout::Spatial {
            let prefix = format!(
                "{}/{model}/{}/",
                layout.prefix(),
                metadata.reference_time.format("%Y/%m/%d/%H%MZ")
            );
            let mut keys = std::collections::HashSet::new();
            let mut token = None;
            loop {
                let page = self.discover("om", &prefix, token.as_deref()).await?;
                keys.extend(
                    page.entries
                        .into_iter()
                        .filter(|e| !e.directory)
                        .map(|e| e.path),
                );
                if page.continuation.is_none() {
                    break;
                }
                ensure!(page.continuation != token, "repeated catalog page");
                token = page.continuation;
            }
            metadata.valid_times.retain(|t| {
                let stamp = t.trim_end_matches('Z').replace(':', "");
                keys.contains(&format!("{prefix}{stamp}.om"))
            });
        }
        ensure!(
            !metadata.variables.is_empty() && !metadata.valid_times.is_empty(),
            "no published fields"
        );
        Ok(Run {
            model: model.into(),
            layout,
            metadata,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn constrains_queries_to_published_fields_and_times() {
        let mut run = Run {
            model: "test".into(),
            layout: Layout::Variable,
            metadata: Metadata {
                reference_time: "2026-12-31T18:00:00Z".parse().unwrap(),
                variables: vec!["temperature_2m".into()],
                valid_times: vec!["2027-01-01T00:00Z".into()],
                crs_wkt: None,
                completed: Some(true),
            },
        };
        assert!(
            run.variable("temperature_2m")
                .unwrap()
                .url
                .ends_with("/data_run/test/2026/12/31/1800Z/temperature_2m.om")
        );
        assert!(run.variable("other").is_err());
        assert!(run.hour(6).is_err());
        run.layout = Layout::Spatial;
        assert!(
            run.hour(6)
                .unwrap()
                .url
                .ends_with("/data_spatial/test/2026/12/31/1800Z/2027-01-01T0000.om")
        );
        assert!(run.hour(7).is_err());
        run.model = "../test".into();
        assert!(run.hour(6).is_err());
    }
}
