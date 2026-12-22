//! Multi-model time series from the Open-Meteo API. The free endpoints are for
//! non-commercial use. See <https://open-meteo.com/en/terms>.
use crate::Client;
use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Days, NaiveDate, Timelike, Utc};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Service {
    Forecast,
    Ensemble,
    Marine,
    Seasonal,
    AirQuality,
    Reanalysis,
    Historical,
    SingleRun,
}

impl Service {
    /// CLI spelling of this service.
    pub fn name(self) -> &'static str {
        match self {
            Self::Forecast => "forecast",
            Self::Ensemble => "ensemble",
            Self::Marine => "marine",
            Self::AirQuality => "air-quality",
            Self::Seasonal => "seasonal",
            Self::Reanalysis => "reanalysis",
            Self::Historical => "historical",
            Self::SingleRun => "single-run",
        }
    }

    pub fn endpoint(self) -> &'static str {
        match self {
            Self::Forecast => "https://api.open-meteo.com/v1/forecast",
            Self::Ensemble => "https://ensemble-api.open-meteo.com/v1/ensemble",
            Self::Marine => "https://marine-api.open-meteo.com/v1/marine",
            Self::Seasonal => "https://seasonal-api.open-meteo.com/v1/seasonal",
            Self::AirQuality => "https://air-quality-api.open-meteo.com/v1/air-quality",
            Self::Reanalysis => "https://archive-api.open-meteo.com/v1/archive",
            Self::Historical => "https://historical-forecast-api.open-meteo.com/v1/forecast",
            Self::SingleRun => "https://single-runs-api.open-meteo.com/v1/forecast",
        }
    }

    /// Suggestions from the provider's model selectors. New model
    /// identifiers can be passed through without a client upgrade.
    pub fn models(self) -> &'static [&'static str] {
        match self {
            Self::Forecast | Self::Historical | Self::SingleRun => &[
                "best_match",
                "bom_access_global",
                "chmi_aladin_seamless",
                "chmi_aladin_central_europe_2km",
                "chmi_aladin_cz_1km",
                "kma_seamless",
                "kma_gdps",
                "kma_ldps",
                "ecmwf_ifs",
                "ecmwf_ifs025",
                "ecmwf_aifs025_single",
                "cma_grapes_global",
                "ncep_gfs_seamless",
                "ncep_gfs_global",
                "ncep_hrrr_conus",
                "ncep_nbm_conus",
                "ncep_nam_conus",
                "ncep_rrfs_north_america",
                "ncep_rrfs_conus",
                "ncep_aigfs025",
                "ncep_hgefs025_ensemble_mean",
                "jma_seamless",
                "jma_msm",
                "jma_gsm",
                "dwd_icon_seamless",
                "dwd_icon_global",
                "dwd_icon_global_native",
                "dwd_aicon_global_native",
                "dwd_icon_eu",
                "dwd_icon_eu_native",
                "dwd_icon_d2",
                "dwd_icon_d2_native",
                "dwd_icon_d2_ruc_native",
                "cmc_gem_seamless",
                "cmc_gem_gdps",
                "cmc_gem_rdps",
                "cmc_gem_hrdps",
                "cmc_gem_hrdps_west",
                "meteofrance_seamless",
                "meteofrance_arpege_world",
                "meteofrance_arpege_europe",
                "meteofrance_arome_france",
                "meteofrance_arome_france_hd",
                "italia_meteo_arpae_icon_2i",
                "metno_seamless",
                "metno_nordic",
                "knmi_seamless",
                "knmi_harmonie_arome_europe",
                "knmi_harmonie_arome_netherlands",
                "dmi_seamless",
                "dmi_harmonie_arome_europe",
                "ukmo_seamless",
                "ukmo_global_deterministic_10km",
                "ukmo_uk_deterministic_2km",
                "meteoswiss_icon_seamless",
                "meteoswiss_icon_ch1",
                "meteoswiss_icon_ch2",
                "geosphere_seamless",
                "geosphere_arome_austria",
                "geosphere_claef_austria",
            ],
            Self::Ensemble => &[
                "dwd_icon_seamless_eps",
                "dwd_icon_global_eps",
                "dwd_icon_eu_eps",
                "dwd_icon_d2_eps",
                "ncep_gefs_seamless",
                "ncep_gefs025",
                "ncep_gefs05",
                "ncep_aigefs025",
                "ecmwf_ifs025_ensemble",
                "ecmwf_aifs025_ensemble",
                "cmc_gem_geps",
                "dwd_icon_global_eps_native",
                "dwd_icon_eu_eps_native",
                "dwd_icon_d2_eps_native",
                "ncep_rrfs_conus_ensemble",
                "ecmwf_ifs_europe_ensemble",
                "ecmwf_aifs_europe_ensemble",
                "ukmo_global_ensemble_20km",
                "ukmo_uk_ensemble_2km",
                "meteoswiss_icon_ch1_ensemble",
                "meteoswiss_icon_ch2_ensemble",
            ],
            Self::Marine => &[
                "best_match",
                "meteofrance_wave",
                "meteofrance_currents",
                "ewam",
                "gwam",
                "ecmwf_wam",
                "ecmwf_wam025",
                "ncep_gfswave025",
                "ncep_gfswave016",
                "era5_ocean",
            ],
            Self::Seasonal => &[
                "ecmwf_seasonal_seamless",
                "ecmwf_seas5",
                "ecmwf_ec46",
                "ecmwf_seasonal_ensemble_mean_seamless",
                "ecmwf_seas5_ensemble_mean",
                "ecmwf_ec46_ensemble_mean",
            ],
            Self::AirQuality => &["auto", "cams_global", "cams_europe"],
            Self::Reanalysis => &[
                "best_match",
                "ecmwf_ifs",
                "ecmwf_ifs_analysis_long_window",
                "era5_seamless",
                "era5",
                "era5_land",
                "era5_ensemble",
                "cerra",
            ],
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PointQuery {
    pub service: Service,
    pub latitude: f64,
    pub longitude: f64,
    pub models: Vec<String>,
    pub hourly: Vec<String>,
    pub days: u16,
    #[serde(default)]
    pub start: Option<NaiveDate>,
    #[serde(default)]
    pub run: Option<DateTime<Utc>>,
}
impl PointQuery {
    pub fn url(&self) -> Result<String> {
        ensure!(
            (-90.0..=90.0).contains(&self.latitude) && (-180.0..=180.0).contains(&self.longitude),
            "invalid latitude or longitude"
        );
        ensure!(self.days > 0, "select at least one day");
        ensure!(
            matches!(self.service, Service::Historical | Service::Reanalysis)
                == self.start.is_some(),
            "supply --start YYYY-MM-DD only for historical or reanalysis requests"
        );
        ensure!(
            matches!(self.service, Service::SingleRun) == self.run.is_some(),
            "supply --run YYYYMMDDHH only for single-run requests"
        );
        ensure!(
            !self.models.is_empty() && !self.hourly.is_empty(),
            "select at least one model and variable"
        );
        for name in self.models.iter().chain(&self.hourly) {
            ensure!(
                !name.is_empty() && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'),
                "invalid model or variable {name:?}"
            );
        }
        let key = if matches!(self.service, Service::AirQuality) {
            ensure!(self.models.len() == 1, "select one air quality domain");
            "domains"
        } else {
            "models"
        };
        let period = if let Some(start) = self.start {
            let end = start
                .checked_add_days(Days::new(u64::from(self.days - 1)))
                .context("end date out of range")?;
            format!("start_date={start}&end_date={end}")
        } else if let Some(t) = self.run {
            ensure!(
                t.second() == 0 && t.nanosecond() == 0,
                "run must use whole minutes"
            );
            format!(
                "run={}%3A{}&forecast_days={}",
                t.format("%Y-%m-%dT%H"),
                t.format("%M"),
                self.days
            )
        } else {
            format!("forecast_days={}", self.days)
        };
        Ok(format!(
            "{}?latitude={}&longitude={}&hourly={}&{key}={}&{period}&timezone=UTC",
            self.service.endpoint(),
            self.latitude,
            self.longitude,
            self.hourly.join(","),
            self.models.join(",")
        ))
    }
}
impl Client {
    pub async fn point(&self, q: &PointQuery) -> Result<serde_json::Value> {
        let response = self.text(&q.url()?).await?;
        let mut data: serde_json::Value = serde_json::from_str(&response)?;
        ensure!(
            data["hourly"]["time"].is_array(),
            "expected hourly time series"
        );
        data["missing_series"] = serde_json::to_value(missing_series(&data)?)?;
        data["attribution"] = match q.service {
            Service::AirQuality => {
                "Air quality data by CAMS and Open-Meteo (https://open-meteo.com/), CC BY 4.0"
            }
            Service::Seasonal => {
                "Seasonal data by ECMWF and Open-Meteo (https://open-meteo.com/), CC BY 4.0"
            }
            _ => "Weather data by Open-Meteo (https://open-meteo.com/), CC BY 4.0",
        }
        .into();
        Ok(data)
    }
}

fn missing_series(data: &serde_json::Value) -> Result<Vec<String>> {
    let table = data["hourly"].as_object().context("missing time series")?;
    let mut missing = Vec::new();
    for (key, value) in table {
        if key != "time"
            && value
                .as_array()
                .context("expected array")?
                .iter()
                .all(|v| v.is_null())
        {
            missing.push(key.clone());
        }
    }
    Ok(missing)
}

/// Equal weight per available series, without interpreting the fraction as a
/// calibrated forecast probability. The count can change at each valid time.
#[derive(Debug, Serialize)]
pub struct Distribution {
    pub variable: String,
    pub unit: String,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub series: Vec<String>,
    pub missing_series: Vec<String>,
    pub above: Option<f64>,
    pub rows: Vec<Summary>,
    pub attribution: String,
}

#[derive(Debug, Serialize)]
pub struct Summary {
    pub time: String,
    pub count: usize,
    pub min: Option<f64>,
    pub p10: Option<f64>,
    pub median: Option<f64>,
    pub mean: Option<f64>,
    pub p90: Option<f64>,
    pub max: Option<f64>,
    pub above_percent: Option<f64>,
}

// Linear interpolation between neighboring order statistics (type 7).
pub(crate) fn quantile<T: Copy + Into<f64>>(sorted: &[T], fraction: f64) -> Option<f64> {
    let rank = fraction * sorted.len().checked_sub(1)? as f64;
    let a = sorted[rank.floor() as usize].into();
    let b = sorted[rank.ceil() as usize].into();
    Some(a + rank.fract() * (b - a))
}

/// Summarize an hourly response requested for a single variable. Missing data
/// is excluded. An empty row has count zero and no numerical estimates.
pub fn summarize(
    data: &serde_json::Value,
    variable: &str,
    above: Option<f64>,
) -> Result<Distribution> {
    ensure!(above.is_none_or(f64::is_finite), "threshold must be finite");
    let table = data["hourly"].as_object().context("missing hourly table")?;
    let times = table
        .get("time")
        .and_then(|t| t.as_array())
        .context("missing time axis")?;
    let mut series = Vec::new();
    let mut columns = Vec::new();
    let mut unit = None;
    let prefix = format!("{variable}_");
    for (name, values) in table {
        if name == "time" {
            continue;
        }
        ensure!(
            name == variable || name.starts_with(&prefix),
            "unexpected column {name}, request one variable"
        );
        let u = data["hourly_units"][name]
            .as_str()
            .context("missing hourly unit")?;
        ensure!(*unit.get_or_insert(u) == u, "inconsistent units");
        let values = values.as_array().context("expected time series")?;
        ensure!(values.len() == times.len(), "misaligned time series");
        series.push(name.clone());
        columns.push(values);
    }
    let unit = unit.context("no model series returned")?.to_string();
    let mut rows = Vec::with_capacity(times.len());
    let mut values = Vec::with_capacity(columns.len());
    for (i, time) in times.iter().enumerate() {
        values.clear();
        for column in &columns {
            if !column[i].is_null() {
                values.push(
                    column[i]
                        .as_f64()
                        .filter(|f| f.is_finite())
                        .context("non-numeric model value")?,
                );
            }
        }
        values.sort_unstable_by(f64::total_cmp);
        let count = values.len();
        rows.push(Summary {
            time: time.as_str().context("invalid time")?.into(),
            count,
            min: values.first().copied(),
            max: values.last().copied(),
            p10: quantile(&values, 0.1),
            median: quantile(&values, 0.5),
            p90: quantile(&values, 0.9),
            mean: (count > 0).then(|| values.iter().sum::<f64>() / count as f64),
            above_percent: above.filter(|_| count > 0).map(|t| {
                100. * (count - values.partition_point(|&v| v <= t)) as f64 / count as f64
            }),
        });
    }
    Ok(Distribution {
        missing_series: missing_series(data)?,
        variable: variable.to_string(),
        unit,
        series,
        rows,
        above,
        latitude: data["latitude"].as_f64(),
        longitude: data["longitude"].as_f64(),
        attribution: data["attribution"].as_str().unwrap_or_default().to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn checks_service_specific_dates_and_parameters() {
        let mut q = PointQuery {
            service: Service::Reanalysis,
            latitude: 14.6,
            longitude: 120.98,
            models: vec!["era5".into()],
            hourly: vec!["temperature_2m".into()],
            days: 3,
            start: Some("2024-02-28".parse().unwrap()),
            run: None,
        };
        assert!(
            q.url()
                .unwrap()
                .contains("start_date=2024-02-28&end_date=2024-03-01")
        );
        q.start = None;
        assert!(q.url().is_err());
        q.service = Service::SingleRun;
        assert!(q.url().is_err());
        q.run = Some("2026-12-18T00:00:00Z".parse().unwrap());
        assert!(
            q.url()
                .unwrap()
                .contains("run=2026-12-18T00%3A00&forecast_days=3")
        );
        q.service = Service::AirQuality;
        assert!(q.url().is_err());
        q.run = None;
        q.models = vec!["cams_global".into()];
        assert!(q.url().unwrap().contains("domains=cams_global"));
        q.models.push("cams_europe".into());
        assert!(q.url().is_err());
        q.service = Service::Forecast;
        q.models = vec!["model&daily=wind".into()];
        assert!(q.url().is_err());
    }

    #[test]
    fn flags_entirely_missing_series_only() {
        let data = serde_json::json!({"hourly":{"time":["t1","t2"],"x":[null,1],"y":[null,null]}});
        assert_eq!(missing_series(&data).unwrap(), ["y"]);
    }

    #[test]
    fn summaries_have_an_explicit_denominator_and_units() {
        let mut data = serde_json::json!({
            "hourly":{"time":["a","b","c"],"t":[10,20,null],"t_member01":[20,null,null]},
            "hourly_units":{"t":"K","t_member01":"K"}
        });
        let dist = summarize(&data, "t", Some(10.)).unwrap();
        let rows = dist.rows;
        assert_eq!(
            (rows[0].p10, rows[0].median, rows[0].p90),
            (Some(11.), Some(15.), Some(19.))
        );
        assert_eq!(rows[0].above_percent, Some(50.));
        assert_eq!(
            (rows[1].count, rows[1].mean, rows[1].above_percent),
            (1, Some(20.), Some(100.))
        );
        assert_eq!(
            (rows[2].count, rows[2].mean, rows[2].above_percent),
            (0, None, None)
        );
        data["hourly_units"]["t"] = "C".into();
        assert!(summarize(&data, "t", None).is_err());
        data["hourly_units"]["t"] = "K".into();
        data["hourly"]["t"] = serde_json::json!([1]);
        assert!(summarize(&data, "t", None).is_err());
    }
}
