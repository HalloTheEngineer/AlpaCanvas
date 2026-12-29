//! Prospective forecast ledger and calibration metrics.
//!
//! Every completed v2 report writes one immutable forecast record. Once the
//! horizon matures, the CLI joins it to a realized session close and scores direction,
//! probability, interval coverage, and cross-sectional rank IC. This is a
//! prospective test only: no parameter is tuned on the holdout.

mod cohorts;

use crate::{PriceModel, Rating, ResearchReport};
use chrono::{DateTime, Utc};
pub use cohorts::PolicyCalibration;
use serde::{Deserialize, Serialize};

pub const FORECAST_SCHEMA_VERSION: u32 = 1;
const DEFAULT_TANH_K: f64 = 0.65;
const INTERVAL_ALPHA: f64 = 0.20;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ForecastRecord {
    pub schema_version: u32,
    pub run_id: String,
    pub symbol: String,
    pub created_at: DateTime<Utc>,
    #[serde(default)]
    pub as_of: Option<DateTime<Utc>>,
    pub horizon_trading_days: u32,
    pub score: i32,
    pub rating: Rating,
    pub composite_z: f64,
    pub current_price: f64,
    pub target: f64,
    pub low: f64,
    pub high: f64,
    #[serde(default)]
    pub sigma_annual: Option<f64>,
    #[serde(default)]
    pub ic_effective: Option<f64>,
    #[serde(default)]
    pub n_eff: Option<f64>,
    pub scoring_version: String,
    pub price_model_version: String,
}

impl ForecastRecord {
    /// Capture a completed report, or nothing when the price model is absent.
    pub fn from_report(report: &ResearchReport, scoring_version: &str) -> Option<Self> {
        let PriceModel::Available(target) = report.price_model.as_ref()? else {
            return None;
        };
        Some(Self {
            schema_version: FORECAST_SCHEMA_VERSION,
            run_id: report.run_id.clone(),
            symbol: report.symbol.clone(),
            created_at: report.created_at,
            as_of: target.as_of,
            horizon_trading_days: target
                .horizon_trading_days
                .unwrap_or_else(|| report.horizon_trading_days()),
            score: report.score?,
            rating: report.rating,
            composite_z: target.composite_z?,
            current_price: target.current_price,
            target: target.target,
            low: target.low,
            high: target.high,
            sigma_annual: target.sigma_annual,
            ic_effective: target.ic_effective,
            n_eff: target.n_eff,
            scoring_version: scoring_version.to_string(),
            price_model_version: target.version.clone(),
        })
    }

    /// Close of the target trading session, anchored to when the forecast was issued.
    pub fn matures_at(&self) -> Option<DateTime<Utc>> {
        if !(1..=crate::MAX_HORIZON_DAYS).contains(&self.horizon_trading_days) {
            return None;
        }
        alpa_domain::calendar::trading_close_after(self.created_at, self.horizon_trading_days)
    }

    pub fn direction(&self) -> i8 {
        match self.score {
            score if score >= 20 => 1,
            score if score <= -20 => -1,
            _ => 0,
        }
    }

    /// Heuristic up-probability used for calibration diagnostics.
    pub fn probability_up(&self) -> f64 {
        (0.5 + 0.5 * (DEFAULT_TANH_K * self.composite_z).tanh()).clamp(0.0, 1.0)
    }
}

/// First recorded outcome for a forecast, kept beside the immutable forecast.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ForecastOutcome {
    pub session_close: DateTime<Utc>,
    pub bar_at: DateTime<Utc>,
    pub price: f64,
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub benchmark: Option<BenchmarkOutcome>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BenchmarkOutcome {
    pub symbol: String,
    pub start_bar_at: DateTime<Utc>,
    pub end_bar_at: DateTime<Utc>,
    pub start_price: f64,
    pub end_price: f64,
}

impl BenchmarkOutcome {
    pub fn price_return(&self) -> Option<f64> {
        (self.start_price.is_finite()
            && self.end_price.is_finite()
            && self.start_price > 0.0
            && self.end_price > 0.0)
            .then_some(self.end_price / self.start_price - 1.0)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RealizedObservation {
    pub forecast: ForecastRecord,
    pub realized_price: f64,
    pub realized_at: DateTime<Utc>,
    #[serde(default)]
    pub benchmark_return: Option<f64>,
}

impl RealizedObservation {
    pub fn realized_return(&self) -> f64 {
        if self.forecast.current_price > 0.0 {
            self.realized_price / self.forecast.current_price - 1.0
        } else {
            0.0
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CalibrationReport {
    pub observations: usize,
    pub scored: usize,
    pub direction_hits: usize,
    pub direction_accuracy: Option<f64>,
    pub brier_score: Option<f64>,
    pub interval_coverage: Option<f64>,
    pub mean_interval_score: Option<f64>,
    pub mean_absolute_return_error: Option<f64>,
    pub rank_ic: Option<f64>,
    pub by_horizon: Vec<HorizonCalibration>,
    pub notes: Vec<String>,
    #[serde(default)]
    pub duplicate_runs: usize,
    #[serde(default)]
    pub no_change_mean_absolute_return_error: Option<f64>,
    #[serde(default)]
    pub by_policy: Vec<PolicyCalibration>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HorizonCalibration {
    pub label: String,
    pub observations: usize,
    pub direction_accuracy: Option<f64>,
    pub brier_score: Option<f64>,
    pub interval_coverage: Option<f64>,
}

/// Score matured observations using the earliest scored run per symbol, issue
/// day, exact horizon, and policy pair. Rank IC is computed within cohorts.
pub fn calibrate(observations: &[RealizedObservation]) -> CalibrationReport {
    let mut report = CalibrationReport {
        observations: observations.len(),
        ..CalibrationReport::default()
    };
    let eligible = observations
        .iter()
        .filter(|row| {
            row.forecast.current_price.is_finite()
                && row.forecast.current_price > 0.0
                && row.realized_price.is_finite()
                && row.realized_price > 0.0
                && row.forecast.target.is_finite()
                && row.forecast.target > 0.0
                && row.forecast.low.is_finite()
                && row.forecast.high.is_finite()
                && row.forecast.composite_z.is_finite()
        })
        .collect::<Vec<_>>();
    let count_before_dedup = eligible.len();
    let usable = cohorts::deduplicate(eligible);
    report.duplicate_runs = count_before_dedup - usable.len();
    report.scored = usable.len();
    if usable.is_empty() {
        report
            .notes
            .push("No matured forecasts with a realized price".to_string());
        return report;
    }

    let mut hits = 0;
    let mut directional = 0;
    let mut brier = 0.0;
    let mut covered = 0;
    let mut interval = 0.0;
    let mut absolute_error = 0.0;
    for row in &usable {
        let realized = row.realized_return();
        let forecast = &row.forecast;
        let direction = forecast.direction();
        if direction != 0 {
            directional += 1;
            if (realized > 0.0 && direction > 0) || (realized < 0.0 && direction < 0) {
                hits += 1;
            }
        }
        let outcome = f64::from(realized > 0.0);
        brier += (forecast.probability_up() - outcome).powi(2);
        let inside = realized >= (forecast.low / forecast.current_price - 1.0)
            && realized <= (forecast.high / forecast.current_price - 1.0);
        if inside {
            covered += 1;
        }
        interval += interval_score(forecast, realized);
        absolute_error += (realized - forecast.target / forecast.current_price + 1.0).abs();
    }
    let count = usable.len() as f64;
    report.direction_hits = hits;
    report.direction_accuracy = (directional > 0).then_some(hits as f64 / directional as f64);
    report.brier_score = Some(brier / count);
    report.interval_coverage = Some(covered as f64 / count);
    report.mean_interval_score = Some(interval / count);
    report.mean_absolute_return_error = Some(absolute_error / count);
    report.no_change_mean_absolute_return_error = Some(
        usable
            .iter()
            .map(|row| row.realized_return().abs())
            .sum::<f64>()
            / count,
    );
    report.by_policy = cohorts::summarize(&usable);
    let rank_cohorts: usize = report
        .by_policy
        .iter()
        .map(|group| group.rank_cohorts)
        .sum();
    report.rank_ic = (rank_cohorts > 0).then(|| {
        report
            .by_policy
            .iter()
            .filter_map(|group| group.rank_ic.map(|ic| ic * group.rank_cohorts as f64))
            .sum::<f64>()
            / rank_cohorts as f64
    });
    report.by_horizon = horizon_buckets(&usable);
    if report.scored < 30 {
        report.notes.push(
            "Fewer than 30 matured forecasts: calibration is indicative, not conclusive"
                .to_string(),
        );
    }
    report
}

fn interval_score(forecast: &ForecastRecord, realized: f64) -> f64 {
    let price = forecast.current_price;
    let low = forecast.low / price - 1.0;
    let high = forecast.high / price - 1.0;
    let width = high - low;
    let penalty = 2.0 / INTERVAL_ALPHA;
    width
        + if realized < low {
            penalty * (low - realized)
        } else if realized > high {
            penalty * (realized - high)
        } else {
            0.0
        }
}

fn horizon_buckets(rows: &[&RealizedObservation]) -> Vec<HorizonCalibration> {
    let buckets = [
        ("5-21 days", 5, 21),
        ("22-63 days", 22, 63),
        ("64-126 days", 64, 126),
        ("127-252 days", 127, 252),
    ];
    buckets
        .iter()
        .filter_map(|(label, low, high)| {
            let subset = rows
                .iter()
                .filter(|row| (*low..=*high).contains(&row.forecast.horizon_trading_days))
                .copied()
                .collect::<Vec<_>>();
            if subset.is_empty() {
                return None;
            }
            let mut hits = 0;
            let mut directional = 0;
            let mut brier = 0.0;
            let mut covered = 0;
            for row in &subset {
                let realized = row.realized_return();
                let direction = row.forecast.direction();
                if direction != 0 {
                    directional += 1;
                    if (realized > 0.0 && direction > 0) || (realized < 0.0 && direction < 0) {
                        hits += 1;
                    }
                }
                brier += (row.forecast.probability_up() - f64::from(realized > 0.0)).powi(2);
                if realized >= (row.forecast.low / row.forecast.current_price - 1.0)
                    && realized <= (row.forecast.high / row.forecast.current_price - 1.0)
                {
                    covered += 1;
                }
            }
            let count = subset.len() as f64;
            Some(HorizonCalibration {
                label: (*label).to_string(),
                observations: subset.len(),
                direction_accuracy: (directional > 0).then_some(hits as f64 / directional as f64),
                brier_score: Some(brier / count),
                interval_coverage: Some(covered as f64 / count),
            })
        })
        .collect()
}

/// Spearman rank correlation with average ranks for ties.
fn spearman(left: &[f64], right: &[f64]) -> Option<f64> {
    if left.len() < 5 || left.len() != right.len() {
        return None;
    }
    let left = ranks(left);
    let right = ranks(right);
    let count = left.len() as f64;
    let mean_left = left.iter().sum::<f64>() / count;
    let mean_right = right.iter().sum::<f64>() / count;
    let mut covariance = 0.0;
    let mut variance_left = 0.0;
    let mut variance_right = 0.0;
    for (a, b) in left.iter().zip(&right) {
        covariance += (a - mean_left) * (b - mean_right);
        variance_left += (a - mean_left).powi(2);
        variance_right += (b - mean_right).powi(2);
    }
    let denominator = (variance_left * variance_right).sqrt();
    (denominator > 1e-12).then_some(covariance / denominator)
}

fn ranks(values: &[f64]) -> Vec<f64> {
    let mut order = (0..values.len()).collect::<Vec<_>>();
    order.sort_by(|left, right| values[*left].total_cmp(&values[*right]));
    let mut ranks = vec![0.0; values.len()];
    let mut index = 0;
    while index < order.len() {
        let mut end = index + 1;
        while end < order.len() && values[order[end]] == values[order[index]] {
            end += 1;
        }
        let rank = (index + 1 + end) as f64 / 2.0;
        for position in index..end {
            ranks[order[position]] = rank;
        }
        index = end;
    }
    ranks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn forecast(score: i32, z: f64, target: f64, low: f64, high: f64) -> ForecastRecord {
        ForecastRecord {
            schema_version: FORECAST_SCHEMA_VERSION,
            run_id: "run".to_string(),
            symbol: format!("TEST{score}"),
            created_at: Utc::now() - chrono::Duration::days(90),
            as_of: None,
            horizon_trading_days: 63,
            score,
            rating: Rating::from_score(Some(score)),
            composite_z: z,
            current_price: 100.0,
            target,
            low,
            high,
            sigma_annual: Some(0.28),
            ic_effective: Some(0.04),
            n_eff: Some(2.2),
            scoring_version: "research-score-v2".to_string(),
            price_model_version: "price-model-v2".to_string(),
        }
    }

    fn observation(record: ForecastRecord, realized: f64) -> RealizedObservation {
        RealizedObservation {
            forecast: record,
            realized_price: realized,
            realized_at: Utc::now(),
            benchmark_return: None,
        }
    }

    #[test]
    fn direction_brier_and_interval_metrics_are_computed() {
        let rows = vec![
            observation(forecast(60, 1.0, 104.0, 90.0, 118.0), 110.0),
            observation(forecast(-60, -1.0, 96.0, 84.0, 108.0), 90.0),
            observation(forecast(0, 0.0, 100.0, 88.0, 114.0), 101.0),
        ];
        let report = calibrate(&rows);
        assert_eq!(report.scored, 3);
        assert_eq!(report.direction_hits, 2);
        assert!((report.direction_accuracy.unwrap() - 1.0).abs() < 1e-9);
        assert!(report.interval_coverage.unwrap() > 0.9);
        assert!(report.brier_score.unwrap() < 0.25);
    }

    #[test]
    fn rank_ic_needs_at_least_five_observations() {
        let mut rows = vec![
            observation(forecast(60, 1.0, 105.0, 90.0, 120.0), 110.0),
            observation(forecast(40, 0.6, 103.0, 90.0, 120.0), 104.0),
            observation(forecast(0, 0.0, 100.0, 90.0, 120.0), 99.0),
            observation(forecast(-40, -0.6, 97.0, 90.0, 120.0), 95.0),
            observation(forecast(-60, -1.0, 95.0, 90.0, 120.0), 94.0),
        ];
        let issued = rows[0].forecast.created_at;
        for (index, row) in rows.iter_mut().enumerate() {
            row.forecast.symbol = format!("TEST{index}");
            row.forecast.created_at = issued;
            row.benchmark_return = Some(0.01);
        }
        rows.push(rows[0].clone());
        let report = calibrate(&rows);
        assert!(report.rank_ic.unwrap() > 0.9);
        assert_eq!(report.duplicate_runs, 1);
        assert_eq!(report.by_policy[0].benchmark_observations, 5);
        assert!(report.by_policy[0].benchmark_relative_rank_ic.unwrap() > 0.9);
        assert_eq!(report.by_horizon.len(), 1);
    }

    #[test]
    fn maturity_skips_holidays_and_uses_early_close() {
        let mut record = forecast(60, 1.0, 105.0, 90.0, 120.0);
        record.created_at = "2026-11-25T18:00:00Z".parse().unwrap();
        record.horizon_trading_days = 1;
        assert_eq!(
            record.matures_at(),
            Some("2026-11-27T18:00:00Z".parse().unwrap())
        );
        record.horizon_trading_days = 2;
        assert_eq!(
            record.matures_at(),
            Some("2026-11-30T21:00:00Z".parse().unwrap())
        );
    }
}
