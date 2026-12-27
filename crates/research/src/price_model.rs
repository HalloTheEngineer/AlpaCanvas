//! Deterministic Grinold-Kahn price scenarios derived from the research score.
//!
//! The model maps the horizon-weighted composite z-score and annualized
//! volatility onto a log expected return, a median target, and an 80% interval.
//! The language model never sets these numbers. Every input is stored with the
//! report so a run stays reproducible.

use crate::{
    effective_ic, scoring::MAX_TRADING_DAYS, scoring::MIN_TRADING_DAYS, MarketSnapshot,
    PillarScore, ScoringPolicy,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

pub const PRICE_MODEL_VERSION: &str = "price-model-v2";
/// Trading-day horizon beyond which this model is not meaningful.
pub const MAX_HORIZON_DAYS: u32 = MAX_TRADING_DAYS;
/// Assumed annualized volatility when the provider supplies none.
pub const FALLBACK_VOLATILITY: f64 = 0.30;

// The available target carries the full audit trail, so it is much larger
// than the reason-only variant. Boxing would force every caller to dereference
// for no practical gain.
#[allow(clippy::large_enum_variant)]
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
    /// Calendar-day equivalent retained for older views.
    pub horizon_days: u32,
    #[serde(default)]
    pub horizon_trading_days: Option<u32>,
    /// Simple expected return implied by the log forecast.
    pub expected_return: f64,
    /// Half-width of the 80% interval in log terms.
    pub dispersion: f64,
    pub confidence: f64,
    #[serde(default)]
    pub composite_z: Option<f64>,
    #[serde(default)]
    pub sigma_annual: Option<f64>,
    #[serde(default)]
    pub sigma_horizon: Option<f64>,
    #[serde(default)]
    pub ic_effective: Option<f64>,
    #[serde(default)]
    pub n_eff: Option<f64>,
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

/// Compute the v2 price scenario for one run.
#[allow(clippy::too_many_arguments)]
pub fn compute(
    market: &MarketSnapshot,
    pillars: &[PillarScore],
    composite_z: Option<f64>,
    score: Option<i32>,
    confidence: f64,
    coverage: f64,
    requested_horizon_trading_days: u32,
    policy: &ScoringPolicy,
) -> PriceModel {
    let price = market
        .price
        .filter(|price| price.is_finite() && *price > 0.0);
    let score = score.filter(|score| (-100..=100).contains(score));
    let composite_z = composite_z.filter(|z| z.is_finite());
    let confidence = finite_or_zero(confidence).clamp(0.0, 1.0);
    let coverage = finite_or_zero(coverage).clamp(0.0, 1.0);

    let mut reasons = Vec::new();
    if price.is_none() {
        reasons.push("No current price was supplied for this symbol".to_string());
    }
    if score.is_none() || composite_z.is_none() {
        reasons.push("The research did not produce a composite score".to_string());
    }
    if coverage + f64::EPSILON < policy.min_coverage {
        reasons.push(format!(
            "Pillar coverage {:.0}% is below the required {:.0}%",
            coverage * 100.0,
            policy.min_coverage * 100.0
        ));
    }
    if confidence <= 0.0 {
        reasons.push("No pillar has usable confidence".to_string());
    }
    let ic_effective = effective_ic(pillars, policy);
    if ic_effective.is_none() {
        reasons.push("No pillar with an IC prior is available".to_string());
    }
    let (Some(price), Some(score), Some(composite_z), Some(ic_effective)) =
        (price, score, composite_z, ic_effective)
    else {
        return PriceModel::Unavailable(PriceModelUnavailable { reasons });
    };
    if !reasons.is_empty() {
        return PriceModel::Unavailable(PriceModelUnavailable { reasons });
    }

    let requested = requested_horizon_trading_days;
    let horizon_trading_days = requested.clamp(MIN_TRADING_DAYS, MAX_TRADING_DAYS);
    let (sigma_annual, sigma_source) = annual_volatility(market);
    let sigma_horizon = sigma_annual * (f64::from(horizon_trading_days) / 252.0).sqrt();
    let expected_log = sigma_horizon * ic_effective * policy.n_eff.sqrt() * composite_z;
    let target = price * expected_log.exp();
    let half_width = policy.interval_z * sigma_horizon;
    let low = (price * (expected_log - half_width).exp()).min(price);
    let high = (price * (expected_log + half_width).exp()).max(price);
    let expected_return = expected_log.exp() - 1.0;

    let mut warnings = Vec::new();
    if requested > MAX_TRADING_DAYS {
        warnings.push(format!(
            "Requested horizon {requested} trading days was capped at {MAX_TRADING_DAYS}"
        ));
    }
    if requested < MIN_TRADING_DAYS {
        warnings.push(format!(
            "Requested horizon {requested} trading days was raised to {MIN_TRADING_DAYS}"
        ));
    }
    if sigma_source == VolatilitySource::Fallback {
        warnings.push(format!(
            "Annualized volatility was unavailable; the model assumed {:.0}%",
            sigma_annual * 100.0
        ));
    }
    if confidence < 0.5 {
        warnings
            .push("Low pillar confidence limits how much weight to give this scenario".to_string());
    }
    if half_width > 0.35 {
        warnings.push(format!(
            "The scenario range spans roughly ±{:.0}% in log terms; treat the target as low precision",
            half_width * 100.0
        ));
    }

    let assumptions = vec![
        "Expected log return = σ_H × IC_eff × √N_eff × z_comp (Grinold–Kahn)."
            .to_string(),
        "σ_H = annualized volatility × √(trading days / 252); the scenario band uses ±1.35σ_H. Its coverage is not established."
            .to_string(),
        "IC priors are published factor priors until the local calibration ledger has enough matured forecasts."
            .to_string(),
        "Mechanical scenario only; not a forecast, price-target recommendation, or investment advice."
            .to_string(),
    ];

    let calendar_days = (f64::from(horizon_trading_days) * 365.0 / 252.0)
        .round()
        .max(1.0) as u32;
    let mut inputs = vec![
        input("Current price", format!("{price:.2}")),
        input("Composite z", format!("{composite_z:+.2}")),
        input("Research score", format!("{score:+}")),
        input("Confidence", format!("{:.0}%", confidence * 100.0)),
        input("Horizon", format!("{horizon_trading_days} trading days")),
        input("Annual volatility", format!("{:.1}%", sigma_annual * 100.0)),
        input(
            "Horizon volatility",
            format!("{:.1}%", sigma_horizon * 100.0),
        ),
        input("Effective IC", format!("{ic_effective:.3}")),
        input("N_eff", format!("{:.1}", policy.n_eff)),
        input(
            "Expected return",
            format!("{:+.2}%", expected_return * 100.0),
        ),
        input(
            "Scenario range",
            format!("{:.2} … {:.2} (±{:.1}%)", low, high, half_width * 100.0),
        ),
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
        horizon_days: calendar_days,
        horizon_trading_days: Some(horizon_trading_days),
        expected_return,
        dispersion: half_width,
        confidence,
        composite_z: Some(composite_z),
        sigma_annual: Some(sigma_annual),
        sigma_horizon: Some(sigma_horizon),
        ic_effective: Some(ic_effective),
        n_eff: Some(policy.n_eff),
        method: format!(
            "Grinold–Kahn scenario: z {composite_z:+.2}, σ {:.1}%, IC {ic_effective:.3}, N_eff {:.1}, {horizon_trading_days} trading days.",
            sigma_annual * 100.0,
            policy.n_eff
        ),
        inputs,
        assumptions,
        warnings,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VolatilitySource {
    Provider,
    Fallback,
}

fn annual_volatility(market: &MarketSnapshot) -> (f64, VolatilitySource) {
    for key in [
        "3MonthADReturnStd",
        "3MonthReturnStd",
        "annualizedVolatility",
    ] {
        if let Some(value) = market.metrics.get(key).copied() {
            if !value.is_finite() || value <= 0.0 {
                continue;
            }
            // Finnhub reports percentages for this metric; accept either form.
            let value = if value > 3.0 { value / 100.0 } else { value };
            if (0.05..=2.0).contains(&value) {
                return (value, VolatilitySource::Provider);
            }
        }
    }
    (FALLBACK_VOLATILITY, VolatilitySource::Fallback)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::factors;
    use crate::LlmSignal;

    fn market(price: f64) -> MarketSnapshot {
        let mut market = MarketSnapshot::empty("AAPL");
        market.price = Some(price);
        market.metrics.insert("3MonthADReturnStd".to_string(), 28.0);
        market
    }

    fn pillars(z: f64) -> Vec<PillarScore> {
        let mut signals = vec![
            LlmSignal {
                pillar: factors::LLM_EVENT.to_string(),
                score_raw: z,
                confidence: 1.0,
                ..LlmSignal::default()
            },
            LlmSignal {
                pillar: factors::LLM_MOAT.to_string(),
                score_raw: z,
                confidence: 1.0,
                ..LlmSignal::default()
            },
        ];
        if z == 0.0 {
            signals.clear();
        }
        let mut market = market(100.0);
        market.metrics.insert("peTTM".to_string(), 20.0);
        let policy = ScoringPolicy::default();
        let weights = policy.weights_at(63);
        let mut pillars = factors::compute_pillars(&market, &signals, 63);
        for pillar in &mut pillars {
            pillar.weight = weights.weight(&pillar.name);
        }
        pillars
    }

    #[test]
    fn zero_signal_targets_the_current_price() {
        let model = compute(
            &market(100.0),
            &pillars(0.0),
            Some(0.0),
            Some(0),
            1.0,
            1.0,
            63,
            &ScoringPolicy::default(),
        );
        let target = model.target().expect("available");
        assert!((target.target - 100.0).abs() < 0.001);
        assert!(target.low <= target.current_price && target.high >= target.current_price);
        assert_eq!(target.version, PRICE_MODEL_VERSION);
    }

    #[test]
    fn higher_z_moves_the_target_up_and_keeps_the_interval_ordered() {
        let policy = ScoringPolicy::default();
        let low = compute(
            &market(100.0),
            &pillars(0.5),
            Some(0.5),
            Some(20),
            1.0,
            1.0,
            63,
            &policy,
        );
        let high = compute(
            &market(100.0),
            &pillars(1.5),
            Some(1.5),
            Some(60),
            1.0,
            1.0,
            63,
            &policy,
        );
        let low = low.target().unwrap();
        let high = high.target().unwrap();
        assert!(high.target > low.target);
        assert!(low.low < low.target && low.target < low.high);
        assert!(high.low < high.target && high.target < high.high);
    }

    #[test]
    fn horizon_volatility_scales_with_square_root_of_time() {
        let policy = ScoringPolicy::default();
        let short = compute(
            &market(100.0),
            &pillars(1.0),
            Some(1.0),
            Some(50),
            1.0,
            1.0,
            21,
            &policy,
        );
        let long = compute(
            &market(100.0),
            &pillars(1.0),
            Some(1.0),
            Some(50),
            1.0,
            1.0,
            252,
            &policy,
        );
        let short = short.target().unwrap();
        let long = long.target().unwrap();
        assert!(long.sigma_horizon.unwrap() > short.sigma_horizon.unwrap() * 3.0);
        assert!(long.dispersion > short.dispersion);
    }

    #[test]
    fn missing_volatility_uses_a_warned_fallback() {
        let mut market = market(100.0);
        market.metrics.clear();
        let model = compute(
            &market,
            &pillars(1.0),
            Some(1.0),
            Some(50),
            1.0,
            1.0,
            63,
            &ScoringPolicy::default(),
        );
        let target = model.target().unwrap();
        assert!((target.sigma_annual.unwrap() - FALLBACK_VOLATILITY).abs() < 1e-9);
        assert!(target
            .warnings
            .iter()
            .any(|warning| warning.contains("assumed")));
    }

    #[test]
    fn missing_price_or_low_coverage_is_unavailable() {
        let policy = ScoringPolicy::default();
        let no_price = compute(
            &MarketSnapshot::empty("AAPL"),
            &pillars(1.0),
            Some(1.0),
            Some(50),
            1.0,
            1.0,
            63,
            &policy,
        );
        assert!(no_price
            .unavailable_reasons()
            .iter()
            .any(|reason| reason.contains("current price")));

        let low_coverage = compute(
            &market(100.0),
            &pillars(1.0),
            Some(1.0),
            Some(50),
            1.0,
            0.5,
            63,
            &policy,
        );
        assert!(low_coverage
            .unavailable_reasons()
            .iter()
            .any(|reason| reason.contains("coverage")));
    }

    #[test]
    fn quote_time_is_recorded_with_the_scenario() {
        let mut market = market(100.0);
        market.price_at = Some(Utc::now());
        let model = compute(
            &market,
            &pillars(1.0),
            Some(1.0),
            Some(50),
            1.0,
            1.0,
            63,
            &ScoringPolicy::default(),
        );
        let target = model.target().unwrap();
        assert_eq!(target.as_of, market.price_at);
        assert!(target
            .inputs
            .iter()
            .any(|input| input.label == "Quote time"));
    }
}
