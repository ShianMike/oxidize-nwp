//! Join forecasts on actual valid instants, including runs with different
//! initialization times, lead intervals and missing values.
use super::{Series, Transfer};
use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Utc};
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Serialize)]
pub struct Column {
    pub model: String,
    pub reference_time: DateTime<Utc>,
    pub member: Option<usize>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub row: usize,
    pub column: usize,
    pub transfer: Option<Transfer>,
}

#[derive(Debug, Serialize)]
pub struct Row {
    pub valid_time: DateTime<Utc>,
    /// Same order as the column metadata. No interpolation or gap filling.
    pub values: Vec<Option<f32>>,
    pub count: usize,
    pub min: f32,
    pub max: f32,
    pub mean: f64,
    pub p10: f64,
    pub median: f64,
    pub p90: f64,
    pub range: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub above_percent: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct Comparison {
    pub variable: String,
    pub units: String,
    pub columns: Vec<Column>,
    pub rows: Vec<Row>,
    pub skipped_times: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub above: Option<f32>,
}

impl Comparison {
    /// Add the uncalibrated fraction in percent strictly above a threshold
    /// in the comparison's native unit. Missing values do not contribute.
    pub fn with_threshold(mut self, threshold: f32) -> Result<Self> {
        ensure!(threshold.is_finite(), "threshold must be finite");
        self.above = Some(threshold);
        for row in &mut self.rows {
            let above = row
                .values
                .iter()
                .flatten()
                .filter(|&&x| x > threshold)
                .count();
            ensure!(row.count > 0, "empty comparison row");
            row.above_percent = Some(100. * above as f64 / row.count as f64);
        }
        Ok(self)
    }
}

/// Compare one physical variable in the same native units across models or
/// cycles. A model, cycle and member may contribute at most once per row.
/// The caller chooses comparable forecast quantities and accumulation periods.
pub fn align(inputs: Vec<(String, Series)>, minimum: usize) -> Result<Comparison> {
    let n = inputs.len();
    ensure!(
        (2..=64).contains(&n) && (1..=n).contains(&minimum),
        "choose 2..64 forecasts and a valid minimum count"
    );
    let variable = inputs[0]
        .1
        .variable
        .clone()
        .filter(|s| !s.is_empty())
        .context("missing field name")?;
    let units = inputs[0]
        .1
        .units
        .clone()
        .filter(|s| !s.is_empty())
        .context("missing field units")?;
    let mut keys = HashSet::new();
    let mut columns = Vec::with_capacity(n);
    let mut table = BTreeMap::new();
    let mut cells = 0usize;
    for (i, (model, series)) in inputs.into_iter().enumerate() {
        ensure!(
            keys.insert((model.clone(), series.reference_time, series.member)),
            "duplicate forecast for {model} at {}",
            series.reference_time
        );
        ensure!(
            series.variable.as_ref() == Some(&variable) && series.units.as_ref() == Some(&units),
            "{model} has an incompatible variable or unit"
        );
        ensure!(
            series.times.len() == series.values.len()
                && series.times.windows(2).all(|w| w[0] < w[1]),
            "invalid timestamps for {model}"
        );
        for (time, value) in series.times.into_iter().zip(series.values) {
            let values = table.entry(time).or_insert_with(|| {
                cells += n;
                vec![None; n]
            });
            ensure!(
                cells <= 2_000_000,
                "comparison too large, narrow the time range"
            );
            values[i] = value.filter(|x| x.is_finite());
        }
        columns.push(Column {
            model,
            reference_time: series.reference_time,
            member: series.member,
            latitude: series.latitude,
            longitude: series.longitude,
            row: series.row,
            column: series.column,
            transfer: series.transfer,
        });
    }
    let times = table.len();
    let mut rows = Vec::new();
    let mut sorted = Vec::with_capacity(n);
    for (valid_time, values) in table {
        sorted.clear();
        sorted.extend(values.iter().flatten().copied());
        let count = sorted.len();
        if count < minimum {
            continue;
        }
        sorted.sort_unstable_by(f32::total_cmp);
        let min = sorted[0];
        let max = sorted[count - 1];
        let mean = sorted.iter().map(|&x| f64::from(x)).sum::<f64>() / count as f64;
        let quantile = |f| crate::point::quantile(&sorted, f).context("empty comparison row");
        rows.push(Row {
            valid_time,
            values,
            count,
            min,
            max,
            mean,
            p10: quantile(0.1)?,
            median: quantile(0.5)?,
            p90: quantile(0.9)?,
            range: f64::from(max) - f64::from(min),
            above_percent: None,
        });
    }
    ensure!(
        !rows.is_empty(),
        "no shared times with {minimum} finite forecasts, check the cycles and coverage"
    );
    Ok(Comparison {
        variable,
        units,
        columns,
        skipped_times: times - rows.len(),
        above: None,
        rows,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(start: i64, values: &[Option<f32>]) -> (String, Series) {
        let time = DateTime::from_timestamp(start * 3600, 0).unwrap();
        (
            "example".into(),
            Series {
                variable: Some("temperature_2m".into()),
                units: Some("°C".into()),
                reference_time: time,
                row: 0,
                column: 0,
                latitude: None,
                longitude: None,
                member: None,
                shape: vec![1, 1, values.len()],
                times: (0..values.len())
                    .map(|i| time + chrono::Duration::hours(i as i64))
                    .collect(),
                values: values.to_vec(),
                transfer: None,
            },
        )
    }
    #[test]
    fn align_different_cycles_without_interpolating_missing_values() {
        let c = align(
            vec![
                sample(0, &[Some(2.), Some(3.), None]),
                sample(1, &[Some(8.), Some(1.)]),
                sample(2, &[Some(7.)]),
            ],
            2,
        )
        .unwrap();
        assert_eq!(c.skipped_times, 1);
        assert_eq!(c.rows[0].values, [Some(3.), Some(8.), None]);
        assert_eq!((c.rows[0].median, c.rows[0].range), (5.5, 5.));
        assert_eq!(c.rows[1].values, [None, Some(1.), Some(7.)]);
        assert_eq!(c.rows[1].mean, 4.);
        assert_eq!((c.rows[0].p10, c.rows[0].p90), (3.5, 7.5));
        let c = c.with_threshold(3.).unwrap();
        assert_eq!(c.rows[0].above_percent, Some(50.));
        assert_eq!(c.rows[1].above_percent, Some(50.));
        assert!(c.with_threshold(f32::INFINITY).is_err());
    }
    #[test]
    fn incompatible_and_repeated_inputs_fail() {
        let a = || sample(0, &[Some(0.)]);
        let mut b = sample(1, &[Some(2.)]);
        b.1.units = Some("K".into());
        assert!(align(vec![a(), b], 1).is_err());
        assert!(align(vec![a(), a()], 2).is_err());
        assert!(align(vec![a(), sample(1, &[Some(0.)])], 2).is_err());
    }
}
