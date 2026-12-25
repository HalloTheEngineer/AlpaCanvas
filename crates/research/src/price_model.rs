//! Deterministic, explainable price scenarios derived from the research score.
//!
//! The model is a mechanical mapping of the score, confidence, and horizon onto
//! the current price. It is not a forecast and the language model never sets
//! these numbers. Every input is stored with the report so a run stays
//! reproducible.

use crate::{FactorScore, MarketSnapshot};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

pub const PRICE_MODEL_VERSION: &str = "price-model-v1";
/// Maximum implied annual return used by the balanced calibration.
pub const ANNUAL_CAP: f64 = 0.30;
pub const MIN_DISPERSION: f64 = 0.05;
pub const MAX_DISPERSION: f64 = 0.35;
/// Targets beyond one year are not meaningful for this model.
pub const MAX_HORIZON_DAYS: u32 = 365;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum PriceModel {
    Available(PriceTarget),
    Unavailable(PriceModelUnavailable),
}

impl PriceModel {
    pub fn target(&self) -> Option<&PriceTarget> {
        match self {
            Self::Available(target) => Some(target),
            Self::Unavailable(_) => None,
        }
    }

    pub fn unavailable_reasons(&self) -> &[String] {
        match self {
            Self::Available(_) => &[],
            Self::Unavailable(model) => &model.reasons,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PriceTarget {
    pub version: String,
    pub current_price: f64,
    /// When the provider last printed the current price, if supplied.
    #[serde(default)]
    pub as_of: Option<DateTime<Utc>>,
    pub target: f64,
    pub low: f64,
    pub high: f64,
    pub horizon_days: u32,
    pub expected_return: f64,
    pub dispersion: f64,
    pub confidence: f64,
    pub method: String,
    pub inputs: Vec<PriceInput>,
    pub assumptions: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PriceInput {
    pub label: String,
    pub value: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PriceModelUnavailable {
    pub reasons: Vec<String>,
}

/// Compute the price scenario for one run.
///
/// Coverage below the scoring policy's minimum, a missing price, or a missing
/// score all produce an explicit unavailable model rather than a guessed
/// number.
#[allow(clippy::too_many_arguments)]
pub fn compute(
    market: &MarketSnapshot,
    factors: &[FactorScore],
    score: Option<i32>,
    confidence: f64,
    coverage: f64,
    requested_horizon_days: u32,
    min_coverage: f64,
) -> PriceModel {
    let price = market
        .price
        .filter(|price| price.is_finite() && *price > 0.0);
    let score = score.filter(|score| (-100..=100).contains(score));
    let confidence = finite_or_zero(confidence).clamp(0.0, 1.0);
    let coverage = finite_or_zero(coverage).clamp(0.0, 1.0);

    let mut reasons = Vec::new();
    if price.is_none() {
        reasons.push("No current price was supplied for this symbol".to_string());
    }
    if score.is_none() {
        reasons.push("The research did not produce a numeric score".to_string());
    }
    if coverage + f64::EPSILON < min_coverage {
        reasons.push(format!(
            "Factor coverage {:.0}% is below the required {:.0}%",
            coverage * 100.0,
            min_coverage * 100.0
        ));
    }
    if confidence <= 0.0 {
        reasons.push("No scoring factor has usable confidence".to_string());
    }
    let (Some(price), Some(score)) = (price, score) else {
        return PriceModel::Unavailable(PriceModelUnavailable { reasons });
    };
    if !reasons.is_empty() {
        return PriceModel::Unavailable(PriceModelUnavailable { reasons });
    }

    let horizon_days = requested_horizon_days.clamp(1, MAX_HORIZON_DAYS);
    let years = f64::from(horizon_days) / 365.0;
    let horizon_factor = years.sqrt();
    let expected_return = (f64::from(score) / 100.0) * ANNUAL_CAP * horizon_factor * confidence;
    let target = price * (1.0 + expected_return);
    let spread = factor_spread(factors, f64::from(score));
    let dispersion = (MIN_DISPERSION + 0.20 * (1.0 - confidence) + 0.10 * spread / 100.0)
        .clamp(MIN_DISPERSION, MAX_DISPERSION);
    let low = (target * (1.0 - dispersion)).min(price);
    let high = (target * (1.0 + dispersion)).max(price);

    let mut warnings = Vec::new();
    if requested_horizon_days > MAX_HORIZON_DAYS {
        warnings.push(format!(
            "Requested horizon {requested_horizon_days} days was capped at {MAX_HORIZON_DAYS} days"
        ));
    }
    if confidence < 0.5 {
        warnings.push("Low scoring confidence widens the described range".to_string());
    }

    let assumptions = vec![
        format!(
            "Expected move = score/100 × {:.0}% annual cap × √(days/365) × confidence.",
            ANNUAL_CAP * 100.0
        ),
        format!(
            "Range adds a dispersion term from confidence and factor disagreement, clamped to {:.0}–{:.0}%, and always includes the current price.",
            MIN_DISPERSION * 100.0,
            MAX_DISPERSION * 100.0
        ),
        "Mechanical scenario only; not a forecast, price-target recommendation, or investment advice."
            .to_string(),
    ];

    let mut inputs = vec![
        input("Current price", format!("{price:.2}")),
        input("Research score", format!("{score:+}")),
        input("Confidence", format!("{:.0}%", confidence * 100.0)),
        input("Horizon", format!("{horizon_days} days")),
        input("Expected move", format!("{:+.2}%", expected_return * 100.0)),
        input("Factor spread", format!("{spread:.0} points")),
        input("Range", format!("±{:.0}%", dispersion * 100.0)),
    ];
    if let Some(at) = market.price_at {
        inputs.insert(
            1,
            input("Quote time", at.format("%Y-%m-%d %H:%M UTC").to_string()),
        );
    }

    PriceModel::Available(PriceTarget {
        version: PRICE_MODEL_VERSION.to_string(),
        current_price: price,
        as_of: market.price_at,
        target,
        low,
        high,
        horizon_days,
        expected_return,
        dispersion,
        confidence,
        method: format!(
            "Score-implied scenario: score {score:+}, {:.0}% confidence, {horizon_days}-day horizon, {:+.1}% expected move.",
            confidence * 100.0,
            expected_return * 100.0
        ),
        inputs,
        assumptions,
        warnings,
    })
}

fn input(label: &str, value: String) -> PriceInput {
    PriceInput {
        label: label.to_string(),
        value,
    }
}

fn finite_or_zero(value: f64) -> f64 {
    if value.is_finite() {
        value
    } else {
        0.0
    }
}

/// Confidence-weighted disagreement between factor values and the final score.
fn factor_spread(factors: &[FactorScore], score: f64) -> f64 {
    let mut weighted = 0.0;
    let mut weight = 0.0;
    for factor in factors {
        let Some(value) = factor.value.filter(|value| value.is_finite()) else {
            continue;
        };
        let factor_weight = factor.weight * factor.confidence.clamp(0.0, 1.0);
        if factor_weight <= 0.0 {
            continue;
        }
        weighted += factor_weight * (value - score).abs();
        weight += factor_weight;
    }
    if weight > 0.0 {
        (weighted / weight).clamp(0.0, 100.0)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MarketSnapshot;

    fn factor(value: Option<f64>, weight: f64, confidence: f64) -> FactorScore {
        FactorScore {
            name: "factor".to_string(),
            value,
            weight,
            confidence,
            summary: String::new(),
            evidence_ids: Vec::new(),
        }
    }

    fn market(price: f64) -> MarketSnapshot {
        let mut market = MarketSnapshot::empty("AAPL");
        market.price = Some(price);
        market
    }

    #[test]
    fn balanced_target_uses_sqrt_time_and_confidence() {
        let model = compute(
            &market(100.0),
            &[factor(Some(100.0), 0.5, 1.0), factor(Some(100.0), 0.5, 1.0)],
            Some(100),
            1.0,
            1.0,
            365,
            0.75,
        );
        let target = model.target().expect("available");
        assert!((target.target - 130.0).abs() < 0.01);
        assert!((target.dispersion - MIN_DISPERSION).abs() < 0.001);
        assert_eq!(target.horizon_days, 365);
    }

    #[test]
    fn quote_time_is_recorded_with_the_scenario() {
        let mut market = market(100.0);
        market.price_at = Some(Utc::now());
        let model = compute(
            &market,
            &[factor(Some(50.0), 1.0, 1.0)],
            Some(50),
            1.0,
            1.0,
            365,
            0.75,
        );
        let target = model.target().expect("available");
        assert_eq!(target.as_of, market.price_at);
        assert!(target
            .inputs
            .iter()
            .any(|input| input.label == "Quote time"));
    }

    #[test]
    fn quarter_year_uses_square_root_scaling() {
        let model = compute(
            &market(100.0),
            &[factor(Some(100.0), 1.0, 1.0)],
            Some(100),
            1.0,
            1.0,
            91,
            0.75,
        );
        let target = model.target().expect("available");
        assert!((target.target - 114.99).abs() < 0.05);
    }

    #[test]
    fn zero_score_targets_the_current_price() {
        let model = compute(
            &market(100.0),
            &[factor(Some(0.0), 1.0, 1.0)],
            Some(0),
            1.0,
            1.0,
            90,
            0.75,
        );
        let target = model.target().expect("available");
        assert!((target.target - 100.0).abs() < 0.001);
        assert!(target.low < target.target && target.high > target.target);
        assert!(target.low <= target.current_price && target.high >= target.current_price);
    }

    #[test]
    fn horizon_is_capped_with_a_warning() {
        let model = compute(
            &market(100.0),
            &[factor(Some(50.0), 1.0, 1.0)],
            Some(50),
            1.0,
            1.0,
            3650,
            0.75,
        );
        let target = model.target().expect("available");
        assert_eq!(target.horizon_days, MAX_HORIZON_DAYS);
        assert!(target
            .warnings
            .iter()
            .any(|warning| warning.contains("capped")));
    }

    #[test]
    fn missing_price_or_score_is_unavailable_with_reasons() {
        let no_price = compute(
            &MarketSnapshot::empty("AAPL"),
            &[factor(Some(10.0), 1.0, 1.0)],
            Some(10),
            1.0,
            1.0,
            90,
            0.75,
        );
        assert!(no_price.target().is_none());
        assert!(no_price
            .unavailable_reasons()
            .iter()
            .any(|reason| reason.contains("current price")));

        let no_score = compute(
            &market(100.0),
            &[factor(None, 1.0, 0.0)],
            None,
            0.0,
            0.0,
            90,
            0.75,
        );
        assert!(no_score.target().is_none());
        assert!(no_score
            .unavailable_reasons()
            .iter()
            .any(|reason| reason.contains("numeric score")));
    }

    #[test]
    fn coverage_below_policy_is_unavailable() {
        let model = compute(
            &market(100.0),
            &[factor(Some(50.0), 0.5, 1.0)],
            Some(50),
            1.0,
            0.5,
            90,
            0.75,
        );
        assert!(model.target().is_none());
        assert!(model
            .unavailable_reasons()
            .iter()
            .any(|reason| reason.contains("coverage")));
    }

    #[test]
    fn factor_disagreement_widens_the_range() {
        let aligned = compute(
            &market(100.0),
            &[factor(Some(80.0), 1.0, 1.0)],
            Some(80),
            1.0,
            1.0,
            90,
            0.75,
        );
        let split = compute(
            &market(100.0),
            &[
                factor(Some(100.0), 0.5, 1.0),
                factor(Some(-100.0), 0.5, 1.0),
            ],
            Some(80),
            1.0,
            1.0,
            90,
            0.75,
        );
        assert!(split.target().unwrap().dispersion > aligned.target().unwrap().dispersion);
    }
}
