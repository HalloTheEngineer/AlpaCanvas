//! Group like-for-like forecasts and avoid counting repeated same-day runs.

use super::{spearman, RealizedObservation};
use chrono::NaiveDate;
use chrono_tz::America::New_York;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PolicyCalibration {
    pub horizon_trading_days: u32,
    pub scoring_version: String,
    pub price_model_version: String,
    pub observations: usize,
    pub mean_absolute_return_error: f64,
    pub no_change_mean_absolute_return_error: f64,
    pub rank_ic: Option<f64>,
    pub rank_cohorts: usize,
    pub benchmark_observations: usize,
    pub mean_excess_return: Option<f64>,
    pub benchmark_relative_rank_ic: Option<f64>,
    pub benchmark_rank_cohorts: usize,
}

type PolicyKey<'a> = (u32, &'a str, &'a str);

fn issue_date(row: &RealizedObservation) -> NaiveDate {
    row.forecast
        .created_at
        .with_timezone(&New_York)
        .date_naive()
}

fn policy_key(row: &RealizedObservation) -> PolicyKey<'_> {
    let forecast = &row.forecast;
    (
        forecast.horizon_trading_days,
        &forecast.scoring_version,
        &forecast.price_model_version,
    )
}

pub(super) fn deduplicate(mut rows: Vec<&RealizedObservation>) -> Vec<&RealizedObservation> {
    rows.sort_by(|left, right| {
        left.forecast
            .created_at
            .cmp(&right.forecast.created_at)
            .then_with(|| left.forecast.run_id.cmp(&right.forecast.run_id))
    });
    let mut seen = BTreeSet::new();
    rows.retain(|row| {
        seen.insert((
            policy_key(row),
            issue_date(row),
            row.forecast.symbol.to_ascii_uppercase(),
        ))
    });
    rows
}

pub(super) fn summarize(rows: &[&RealizedObservation]) -> Vec<PolicyCalibration> {
    let mut groups = BTreeMap::<PolicyKey<'_>, Vec<&RealizedObservation>>::new();
    for &row in rows {
        groups.entry(policy_key(row)).or_default().push(row);
    }
    groups
        .into_iter()
        .map(|((horizon, scoring, model), group)| {
            let count = group.len() as f64;
            let mut dates = BTreeMap::<NaiveDate, Vec<_>>::new();
            let mut model_error = 0.0;
            let mut no_change_error = 0.0;
            let mut excess = 0.0;
            let mut benchmark_observations = 0;
            for row in group {
                let realized = row.realized_return();
                model_error +=
                    (realized - (row.forecast.target / row.forecast.current_price - 1.0)).abs();
                no_change_error += realized.abs();
                let excess_return = row
                    .benchmark_return
                    .filter(|benchmark| benchmark.is_finite())
                    .map(|benchmark| realized - benchmark);
                if let Some(value) = excess_return {
                    benchmark_observations += 1;
                    excess += value;
                }
                dates.entry(issue_date(row)).or_default().push((
                    f64::from(row.forecast.score),
                    realized,
                    excess_return,
                ));
            }
            let absolute = dates
                .values()
                .filter_map(|rows| rank(rows.iter().map(|row| (row.0, row.1))))
                .collect::<Vec<_>>();
            let relative = dates
                .values()
                .filter_map(|rows| rank(rows.iter().filter_map(|row| Some((row.0, row.2?)))))
                .collect::<Vec<_>>();
            PolicyCalibration {
                horizon_trading_days: horizon,
                scoring_version: scoring.to_string(),
                price_model_version: model.to_string(),
                observations: count as usize,
                mean_absolute_return_error: model_error / count,
                no_change_mean_absolute_return_error: no_change_error / count,
                rank_ic: mean(&absolute),
                rank_cohorts: absolute.len(),
                benchmark_observations,
                mean_excess_return: (benchmark_observations > 0)
                    .then_some(excess / benchmark_observations as f64),
                benchmark_relative_rank_ic: mean(&relative),
                benchmark_rank_cohorts: relative.len(),
            }
        })
        .collect()
}

fn rank(rows: impl Iterator<Item = (f64, f64)>) -> Option<f64> {
    let (scores, returns): (Vec<_>, Vec<_>) = rows.unzip();
    spearman(&scores, &returns)
}

pub(super) fn mean(values: &[f64]) -> Option<f64> {
    (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
}
