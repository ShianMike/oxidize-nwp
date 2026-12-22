//! Unified search across built-in products, live OM data, archives and API selectors.
//! Collection names are provider-specific. Do not merge a model archive with
//! a similarly named point service or assume that each ID is a unique model.
use crate::{Client, Model, models, om::Layout, point::Service};
use anyhow::Result;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize, Debug)]
pub struct Catalog {
    pub grids: Vec<&'static Model>,
    /// Station files are separate from grid products with the same model ID.
    pub bufkit: Vec<&'static str>,
    pub mos: Vec<&'static str>,
    pub collections: Vec<Collection>,
    /// Includes metadata-only prefixes. Use om_archive to check available variables.
    pub archive_prefixes: Vec<String>,
    pub point_selectors: Vec<Selector>,
    pub geosphere: Vec<crate::geosphere::Dataset>,
    #[cfg(feature = "zarr")]
    pub weatherbench: Vec<String>,
    #[cfg(feature = "zarr")]
    pub arco: Vec<&'static str>,
    #[cfg(feature = "zarr")]
    pub seasonal: Vec<&'static str>,
    pub warnings: Vec<String>,
}
#[derive(Serialize, Debug)]
pub struct Collection {
    pub id: String,
    pub layouts: Vec<Layout>,
}
#[derive(Serialize, Debug)]
pub struct Selector {
    pub id: &'static str,
    pub services: Vec<Service>,
}

impl Client {
    /// Fetch live OM collection names in parallel, then search them alongside
    /// the static grids and model selectors. Does not download forecast files.
    pub async fn search(&self, text: &str) -> Result<Catalog> {
        let (variables, spatial, archives, geosphere, weatherbench) = tokio::join!(
            self.om_models(Layout::Variable),
            self.om_models(Layout::Spatial),
            self.om_archives(),
            self.geosphere_datasets(),
            async {
                #[cfg(feature = "zarr")]
                {
                    self.weatherbench("").await
                }
                #[cfg(not(feature = "zarr"))]
                {
                    Ok::<Vec<String>, anyhow::Error>(vec![])
                }
            }
        );
        let mut warnings = vec![];
        let mut collect = |provider: &str, data: Result<Vec<String>>| {
            data.unwrap_or_else(|e| {
                warnings.push(format!("{provider} - {e:#}"));
                vec![]
            })
        };
        let variables = collect("OM variable", variables);
        let spatial = collect("OM spatial", spatial);
        let archives = collect("OM archive", archives);
        let _weatherbench = collect("WeatherBench", weatherbench);
        let mut result = combine(variables, spatial, text);
        result.warnings = warnings;
        let term = combined_key(text);
        result.geosphere = geosphere
            .unwrap_or_else(|e| {
                result.warnings.push(format!("GeoSphere - {e:#}"));
                vec![]
            })
            .into_iter()
            .filter(|d| {
                [d.id.as_str(), d.mode.name(), "GeoSphere Austria"]
                    .iter()
                    .any(|s| combined_key(s).contains(&term))
            })
            .collect();
        #[cfg(feature = "zarr")]
        {
            result.weatherbench = _weatherbench
                .into_iter()
                .filter(|id| combined_key(id).contains(&term))
                .collect();
        }
        result.archive_prefixes = archives
            .into_iter()
            .filter(|a| combined_key(a).contains(&term))
            .collect();
        Ok(result)
    }
}

fn combined_key(value: &str) -> String {
    value
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}
fn combine(variables: Vec<String>, spatial: Vec<String>, text: &str) -> Catalog {
    let term = combined_key(text);
    let matches = |s: &str| combined_key(s).contains(&term);
    let grids = models()
        .iter()
        .filter(|m| {
            [m.id, m.name, m.provider]
                .iter()
                .chain(m.aliases)
                .chain(m.products)
                .any(|s| matches(s))
        })
        .collect();
    let mut files = BTreeMap::new();
    for (layout, ids) in [(Layout::Variable, variables), (Layout::Spatial, spatial)] {
        for id in ids.into_iter().filter(|id| matches(id)) {
            let layouts = files.entry(id).or_insert_with(Vec::new);
            if !layouts.contains(&layout) {
                layouts.push(layout);
            }
        }
    }
    let collections = files
        .into_iter()
        .map(|(id, layouts)| Collection { id, layouts })
        .collect();
    let mut services = BTreeMap::new();
    for service in [
        Service::Forecast,
        Service::Ensemble,
        Service::Marine,
        Service::AirQuality,
        Service::Seasonal,
        Service::Reanalysis,
        Service::Historical,
        Service::SingleRun,
    ] {
        for &id in service.models().iter().filter(|id| matches(id)) {
            let list = services.entry(id).or_insert_with(Vec::new);
            if !list.contains(&service) {
                list.push(service);
            }
        }
    }
    let point_selectors = services
        .into_iter()
        .map(|(id, services)| Selector { id, services })
        .collect();
    let bufkit = crate::bufkit::MODELS
        .iter()
        .copied()
        .filter(|id| {
            [*id, "BUFKIT", "Iowa State", "station soundings"]
                .iter()
                .any(|s| matches(s))
        })
        .collect();
    let mos = crate::mos::MODELS
        .iter()
        .copied()
        .filter(|id| {
            let source = if *id == "swsmos" {
                "DWD SWSMOS road weather"
            } else if id.starts_with("dmo-") {
                "DWD ICON direct model output"
            } else if id.starts_with("mosmix-") {
                "DWD MOSMIX"
            } else {
                "Iowa State IEM"
            };
            [
                *id,
                source,
                "MOS station guidance",
                "Model Output Statistics",
            ]
            .iter()
            .any(|s| matches(s))
        })
        .collect();
    Catalog {
        grids,
        bufkit,
        mos,
        collections,
        #[cfg(feature = "zarr")]
        weatherbench: vec![],
        #[cfg(feature = "zarr")]
        seasonal: crate::zarr::seasonal_stores()
            .filter(|name| {
                matches(name)
                    || matches("ECMWF Planette Icechunk")
                    || if name.starts_with("seas5") {
                        matches("C3S seasonal")
                    } else {
                        matches("IFS subseasonal S2S 46 day")
                    }
            })
            .collect(),
        #[cfg(feature = "zarr")]
        arco: crate::zarr::arco_stores()
            .filter(|name| matches(name) || matches("ERA5 ECMWF Google Cloud ARCO"))
            .collect(),
        warnings: vec![],
        archive_prefixes: vec![],
        point_selectors,
        geosphere: vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn station_models_are_searchable_without_implying_gridded_data() {
        assert_eq!(
            combine(vec![], vec![], "BUFKIT").bufkit,
            crate::bufkit::MODELS
        );
        let s = combine(vec![], vec![], "SREF");
        assert_eq!(s.bufkit, ["sref"]);
        assert_eq!(combine(vec![], vec![], "MOS").mos, crate::mos::MODELS);
        assert_eq!(
            combine(vec![], vec![], "dwd").mos,
            [
                "swsmos",
                "mosmix-l",
                "mosmix-s",
                "mosmix-snow",
                "dmo-icon",
                "dmo-icon-3h",
                "dmo-icon-eu"
            ]
        );
        assert!(s.grids.iter().any(|m| m.id == "sref-ensemble"));
        let both = combine(vec![], vec![], "HRRR");
        assert_eq!(both.bufkit, ["hrrr"]);
        assert!(both.grids.iter().any(|m| m.id == "hrrr"));
    }

    #[test]
    fn layouts_are_unioned_and_sources_remain_separate() {
        let id = "ecmwf_ifs025".to_string();
        let result = combine(
            vec![id.clone()],
            vec![id, "unrelated".into()],
            "ECMWF IFS-025",
        );
        assert_eq!(result.collections.len(), 1);
        assert_eq!(
            result.collections[0].layouts,
            [Layout::Variable, Layout::Spatial]
        );
        let selectors: BTreeMap<_, _> = result
            .point_selectors
            .iter()
            .map(|s| (s.id, s.services.as_slice()))
            .collect();
        assert_eq!(selectors.len(), result.point_selectors.len());
        assert_eq!(
            selectors["ecmwf_ifs025"],
            [Service::Forecast, Service::Historical, Service::SingleRun]
        );
        assert_eq!(selectors["ecmwf_ifs025_ensemble"], [Service::Ensemble]);
        assert!(
            combine(vec![], vec![], "harmonie dini")
                .grids
                .iter()
                .any(|m| m.id == "harmonie-dini")
        );
    }
}
