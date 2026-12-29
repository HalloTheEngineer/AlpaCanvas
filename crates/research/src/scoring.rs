//! Horizon-aware fusion of deterministic and language-model pillars.
//!
//! The policy is versioned: changing the weight table, tanh scale, or coverage
//! threshold requires a new `SCORING_VERSION` so saved reports stay
//! interpretable. Rating bands live in `model.rs` and are unchanged from v1.

use crate::factors::{
    self, GROWTH, LLM_EVENT, LLM_MOAT, QUALITY, STRUCTURED, TECHNICAL, VALUATION,
};
use crate::{
    FactorScore, LlmSignal, MarketSnapshot, PillarScore, Rating, ResearchError, Result,
    SCORING_VERSION,
};

pub const ANALYST_FACTOR: &str = "analyst_sentiment";
pub const EARNINGS_FACTOR: &str = "earnings_surprise";
pub const MIN_TRADING_DAYS: u32 = 5;
pub const MAX_TRADING_DAYS: u32 = 252;
pub const DEFAULT_MIN_COVERAGE: f64 = 0.60;
pub const DEFAULT_TANH_K: f64 = 0.65;
pub const DEFAULT_N_EFF: f64 = 2.2;
pub const DEFAULT_INTERVAL_Z: f64 = 1.35;

/// Out-of-sample Rank IC priors used by the price model until the calibration
/// ledger has enough observations to replace them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IcPriors {
    pub technical: f64,
    pub valuation: f64,
    pub quality: f64,
    pub growth: f64,
    pub structured: f64,
    pub event: f64,
    pub moat: f64,
}

impl Default for IcPriors {
    fn default() -> Self {
        Self {
            technical: 0.025,
            valuation: 0.055,
            quality: 0.045,
            growth: 0.040,
            structured: 0.045,
            event: 0.040,
            moat: 0.030,
        }
    }
}

impl IcPriors {
    pub fn for_pillar(&self, name: &str) -> Option<f64> {
        match name {
            TECHNICAL => Some(self.technical),
            VALUATION => Some(self.valuation),
            QUALITY => Some(self.quality),
            GROWTH => Some(self.growth),
            STRUCTURED => Some(self.structured),
            LLM_EVENT => Some(self.event),
            LLM_MOAT => Some(self.moat),
            _ => None,
        }
    }
}

/// Versioned deterministic policy.
#[derive(Clone, Debug)]
pub struct ScoringPolicy {
    pub version: String,
    /// Minimum share of configured pillar weight that must have usable data.
    pub min_coverage: f64,
    /// Scale inside `100 × tanh(k × z)`.
    pub tanh_k: f64,
    /// Conservative diversification factor for imperfectly correlated pillars.
    pub n_eff: f64,
    /// Fat-tail multiplier for the 80% price interval.
    pub interval_z: f64,
    pub ic: IcPriors,
}

impl Default for ScoringPolicy {
    fn default() -> Self {
        Self {
            version: SCORING_VERSION.to_string(),
            min_coverage: DEFAULT_MIN_COVERAGE,
            tanh_k: DEFAULT_TANH_K,
            n_eff: DEFAULT_N_EFF,
            interval_z: DEFAULT_INTERVAL_Z,
            ic: IcPriors::default(),
        }
    }
}

impl ScoringPolicy {
    pub fn validate(&self) -> Result<()> {
        if self.version.trim().is_empty()
            || !self.min_coverage.is_finite()
            || !(0.0..=1.0).contains(&self.min_coverage)
            || !self.tanh_k.is_finite()
            || self.tanh_k <= 0.0
            || !self.n_eff.is_finite()
            || self.n_eff <= 0.0
            || !self.interval_z.is_finite()
            || self.interval_z <= 0.0
            || [
                self.ic.technical,
                self.ic.valuation,
                self.ic.quality,
                self.ic.growth,
                self.ic.structured,
                self.ic.event,
                self.ic.moat,
            ]
            .iter()
            .any(|ic| !ic.is_finite() || !(0.0..=0.2).contains(ic))
        {
            return Err(ResearchError::Config(
                "invalid scoring version, coverage, transform, or IC priors".to_string(),
            ));
        }
        Ok(())
    }

    /// Pillar weights at a trading-day horizon, linearly interpolated between
    /// the calibrated anchors. Weights always sum to one.
    pub fn weights_at(&self, horizon_trading_days: u32) -> PillarWeights {
        let horizon = f64::from(horizon_trading_days.clamp(MIN_TRADING_DAYS, MAX_TRADING_DAYS));
        let anchors = [5.0_f64, 21.0, 63.0, 126.0, 252.0];
        // Columns: technical, structured, fundamental, event, moat.
        let table = [
            [0.35, 0.25, 0.10, 0.25, 0.05],
            [0.15, 0.30, 0.25, 0.20, 0.10],
            [0.15, 0.30, 0.25, 0.20, 0.10],
            [0.08, 0.25, 0.38, 0.12, 0.17],
            [0.05, 0.15, 0.50, 0.05, 0.25],
        ];
        let mut class = table[0];
        if horizon >= anchors[4] {
            class = table[4];
        } else {
            for index in 0..4 {
                if horizon >= anchors[index] && horizon <= anchors[index + 1] {
                    let span = anchors[index + 1] - anchors[index];
                    let t = (horizon - anchors[index]) / span;
                    for column in 0..5 {
                        class[column] =
                            table[index][column] * (1.0 - t) + table[index + 1][column] * t;
                    }
                    break;
                }
            }
        }
        // Fundamental split: valuation 40%, quality 35%, growth 25%.
        PillarWeights {
            technical: class[0],
            valuation: class[2] * 0.40,
            quality: class[2] * 0.35,
            growth: class[2] * 0.25,
            structured: class[1],
            event: class[3],
            moat: class[4],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PillarWeights {
    pub technical: f64,
    pub valuation: f64,
    pub quality: f64,
    pub growth: f64,
    pub structured: f64,
    pub event: f64,
    pub moat: f64,
}

impl PillarWeights {
    pub fn weight(&self, name: &str) -> f64 {
        match name {
            TECHNICAL => self.technical,
            VALUATION => self.valuation,
            QUALITY => self.quality,
            GROWTH => self.growth,
            STRUCTURED => self.structured,
            LLM_EVENT => self.event,
            LLM_MOAT => self.moat,
            _ => 0.0,
        }
    }

    pub fn total(&self) -> f64 {
        self.technical
            + self.valuation
            + self.quality
            + self.growth
            + self.structured
            + self.event
            + self.moat
    }
}

#[derive(Clone, Debug)]
pub struct ScoreBreakdown {
    pub score: Option<i32>,
    pub rating: Rating,
    pub confidence: f64,
    pub coverage: f64,
    pub composite_z: Option<f64>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Evaluation {
    pub pillars: Vec<PillarScore>,
    /// One legacy card per pillar, kept for older views and exports.
    pub factors: Vec<FactorScore>,
    pub composite_z: Option<f64>,
    pub weights: PillarWeights,
    pub breakdown: ScoreBreakdown,
}

/// Score one snapshot and its validated signals at a trading-day horizon.
pub fn evaluate(
    market: &MarketSnapshot,
    signals: &[LlmSignal],
    policy: &ScoringPolicy,
    horizon_trading_days: u32,
) -> Evaluation {
    let mut pillars = factors::compute_pillars(market, signals, horizon_trading_days);
    let weights = policy.weights_at(horizon_trading_days);
    let mut warnings = Vec::new();
    let mut available_weight = 0.0;
    let mut effective_weight = 0.0;
    let mut weighted_z = 0.0;

    for pillar in &mut pillars {
        let weight = weights.weight(&pillar.name);
        pillar.weight = weight;
        let Some(z) = pillar.z.filter(|z| z.is_finite()) else {
            continue;
        };
        let confidence = pillar.confidence.clamp(0.0, 1.0);
        if confidence <= 0.0 {
            continue;
        }
        available_weight += weight;
        let effective = weight * confidence;
        effective_weight += effective;
        weighted_z += effective * z;
    }

    let composite_z = (effective_weight > 0.0).then_some(weighted_z / effective_weight);
    let coverage = available_weight.clamp(0.0, 1.0);
    let confidence = effective_weight.clamp(0.0, 1.0);
    if composite_z.is_some() {
        let denominator = effective_weight;
        for pillar in &mut pillars {
            if pillar.z.is_some() && pillar.confidence > 0.0 {
                pillar.contribution =
                    pillar.weight * pillar.confidence * pillar.z.unwrap_or(0.0) / denominator;
            }
        }
    }

    let enough_coverage = coverage + f64::EPSILON >= policy.min_coverage;
    let score = match composite_z {
        Some(composite) if enough_coverage && effective_weight > 0.0 => Some(
            (100.0 * (policy.tanh_k * composite).tanh())
                .round()
                .clamp(-100.0, 100.0) as i32,
        ),
        _ => {
            if coverage + f64::EPSILON < policy.min_coverage {
                warnings.push(format!(
                    "Insufficient data: pillar coverage {:.0}% is below the required {:.0}%",
                    coverage * 100.0,
                    policy.min_coverage * 100.0
                ));
            } else if effective_weight <= 0.0 {
                warnings.push("Insufficient data: no pillar has usable confidence".to_string());
            }
            None
        }
    };
    if score.is_some() && coverage < 1.0 - 1e-9 {
        warnings.push(format!(
            "Rating uses {:.0}% of the configured pillar weight",
            coverage * 100.0
        ));
    }
    let has_event = pillars
        .iter()
        .find(|pillar| pillar.name == LLM_EVENT)
        .is_some_and(|pillar| pillar.z.is_some());
    let has_moat = pillars
        .iter()
        .find(|pillar| pillar.name == LLM_MOAT)
        .is_some_and(|pillar| pillar.z.is_some());
    if !has_event && !has_moat {
        warnings.push(
            "No structured LLM signals were returned; event and moat pillars are missing"
                .to_string(),
        );
    }

    let factors = pillars
        .iter()
        .map(|pillar| FactorScore {
            name: pillar.name.clone(),
            value: pillar.z.map(|z| (z / 3.0 * 100.0).clamp(-100.0, 100.0)),
            weight: pillar.weight,
            confidence: pillar.confidence,
            summary: pillar.summary.clone(),
            evidence_ids: pillar.evidence_ids.clone(),
        })
        .collect::<Vec<_>>();

    Evaluation {
        pillars,
        factors,
        composite_z,
        weights,
        breakdown: ScoreBreakdown {
            score,
            rating: Rating::from_score(score),
            confidence,
            coverage,
            composite_z,
            warnings,
        },
    }
}

/// Weighted out-of-sample IC for the available pillars.
pub fn effective_ic(pillars: &[PillarScore], policy: &ScoringPolicy) -> Option<f64> {
    let mut weight = 0.0;
    let mut weighted = 0.0;
    for pillar in pillars {
        let Some(ic) = policy.ic.for_pillar(&pillar.name) else {
            continue;
        };
        if pillar.z.is_none() || pillar.confidence <= 0.0 {
            continue;
        }
        weight += pillar.weight;
        weighted += pillar.weight * ic;
    }
    (weight > 1e-9).then_some(weighted / weight)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EarningsObservation, RecommendationSummary};
    use std::collections::BTreeMap;

    fn market() -> MarketSnapshot {
        let mut market = MarketSnapshot::empty("AAPL");
        market.price = Some(100.0);
        market.metrics = BTreeMap::from([
            ("13WeekPriceReturnDaily".to_string(), 10.0),
            ("26WeekPriceReturnDaily".to_string(), 15.0),
            ("52WeekPriceReturnDaily".to_string(), 20.0),
            ("peTTM".to_string(), 20.0),
            ("netProfitMarginTTM".to_string(), 15.0),
            ("revenueGrowthTTMYoy".to_string(), 10.0),
        ]);
        market.recommendation = Some(RecommendationSummary {
            strong_buy: 6,
            buy: 2,
            hold: 1,
            sell: 1,
            strong_sell: 0,
            score: Some(0.65),
        });
        market.earnings = vec![EarningsObservation {
            period: "2026-09-30".to_string(),
            surprise_percent: Some(4.0),
        }];
        market
    }

    fn signals() -> Vec<LlmSignal> {
        vec![
            LlmSignal {
                pillar: LLM_EVENT.to_string(),
                score_raw: 1.4,
                confidence: 0.8,
                ..LlmSignal::default()
            },
            LlmSignal {
                pillar: LLM_MOAT.to_string(),
                score_raw: 0.9,
                confidence: 0.7,
                ..LlmSignal::default()
            },
        ]
    }

    #[test]
    fn policy_is_pinned_and_weights_sum_to_one() {
        let policy = ScoringPolicy::default();
        assert_eq!(policy.version, "research-score-v2");
        assert_eq!(policy.min_coverage, 0.60);
        assert_eq!(policy.tanh_k, 0.65);
        for horizon in [5, 21, 63, 126, 252] {
            let weights = policy.weights_at(horizon);
            assert!((weights.total() - 1.0).abs() < 1e-9, "horizon {horizon}");
        }
    }

    #[test]
    fn tanh_maps_a_unit_signal_to_about_plus_57() {
        let policy = ScoringPolicy::default();
        let score = (100.0 * (policy.tanh_k * 1.0).tanh()).round() as i32;
        assert_eq!(score, 57);
        let score = (100.0 * (policy.tanh_k * 2.0).tanh()).round() as i32;
        assert_eq!(score, 86);
    }

    #[test]
    fn full_data_and_signals_produce_a_bounded_score() {
        let policy = ScoringPolicy::default();
        let evaluation = evaluate(&market(), &signals(), &policy, 63);
        let score = evaluation.breakdown.score.expect("score");
        assert!((-100..=100).contains(&score));
        assert!(score > 0);
        assert!((evaluation.breakdown.coverage - 1.0).abs() < 1e-9);
        assert!(evaluation.composite_z.is_some());
        assert!(
            (evaluation
                .pillars
                .iter()
                .map(|p| p.contribution)
                .sum::<f64>()
                - evaluation.composite_z.unwrap())
            .abs()
                < 1e-9
        );
    }

    #[test]
    fn missing_llm_signals_reduce_coverage_and_warn() {
        let policy = ScoringPolicy::default();
        let evaluation = evaluate(&market(), &[], &policy, 5);
        assert_eq!(evaluation.breakdown.score, Some(57));
        assert!((evaluation.breakdown.coverage - 0.70).abs() < 1e-9);
        assert!(evaluation
            .breakdown
            .warnings
            .iter()
            .any(|warning| warning.contains("LLM signals")));
        assert!(evaluation
            .breakdown
            .warnings
            .iter()
            .any(|warning| warning.contains("Rating uses")));
    }

    #[test]
    fn high_horizon_weights_favor_fundamentals() {
        let policy = ScoringPolicy::default();
        let short = policy.weights_at(5);
        let long = policy.weights_at(252);
        assert!(short.technical > long.technical);
        assert!(
            long.valuation + long.quality + long.growth
                > short.valuation + short.quality + short.growth
        );
        assert!(long.moat > short.moat);
    }

    #[test]
    fn effective_ic_uses_available_pillars_only() {
        let policy = ScoringPolicy::default();
        let evaluation = evaluate(&market(), &signals(), &policy, 63);
        let ic = effective_ic(&evaluation.pillars, &policy).unwrap();
        assert!(ic > 0.02 && ic < 0.06);
    }
}
