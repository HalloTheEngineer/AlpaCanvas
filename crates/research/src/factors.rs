//! Deterministic pillar construction and cross-sectional standardization.
//!
//! Every number in this module comes from the provider snapshot or a validated
//! language-model signal. The scoring policy in `scoring.rs` combines the
//! pillars; nothing here calls a model or invents a price.

use crate::{
    Evidence, LlmSignal, MarketSnapshot, PeerSnapshot, PillarMetric, PillarScore,
    RecommendationSummary,
};
use std::collections::BTreeSet;

pub const TECHNICAL: &str = "technical";
pub const VALUATION: &str = "valuation";
pub const QUALITY: &str = "quality";
pub const GROWTH: &str = "growth";
pub const STRUCTURED: &str = "structured";
pub const LLM_EVENT: &str = "llm_event";
pub const LLM_MOAT: &str = "llm_moat";

pub const PILLAR_NAMES: [&str; 7] = [
    TECHNICAL, VALUATION, QUALITY, GROWTH, STRUCTURED, LLM_EVENT, LLM_MOAT,
];

/// At least this many peer values are needed for a cross-sectional z-score.
const MIN_PEERS: usize = 5;
const MAX_Z: f64 = 3.0;

struct MetricSpec {
    keys: &'static [&'static str],
    label: &'static str,
    higher_is_better: bool,
    min: f64,
    max: f64,
    /// Fallback neutral level when the peer set is too small.
    center: f64,
    /// Fallback one-standard-deviation scale.
    scale: f64,
}

const TECHNICAL_METRICS: &[MetricSpec] = &[
    MetricSpec {
        keys: &["13WeekPriceReturnDaily"],
        label: "13-week return",
        higher_is_better: true,
        min: -95.0,
        max: 500.0,
        center: 0.0,
        scale: 15.0,
    },
    MetricSpec {
        keys: &["26WeekPriceReturnDaily"],
        label: "26-week return",
        higher_is_better: true,
        min: -95.0,
        max: 500.0,
        center: 0.0,
        scale: 18.0,
    },
    MetricSpec {
        keys: &["52WeekPriceReturnDaily"],
        label: "52-week return",
        higher_is_better: true,
        min: -95.0,
        max: 800.0,
        center: 0.0,
        scale: 25.0,
    },
    MetricSpec {
        keys: &["monthToDatePriceReturnDaily"],
        label: "Month-to-date return",
        higher_is_better: true,
        min: -95.0,
        max: 300.0,
        center: 0.0,
        scale: 8.0,
    },
    MetricSpec {
        keys: &["priceRelativeToS&P50026Week", "priceRelativeToSP50026Week"],
        label: "26-week relative return",
        higher_is_better: true,
        min: -95.0,
        max: 500.0,
        center: 0.0,
        scale: 12.0,
    },
    MetricSpec {
        keys: &["priceRelativeToS&P50052Week", "priceRelativeToSP50052Week"],
        label: "52-week relative return",
        higher_is_better: true,
        min: -95.0,
        max: 500.0,
        center: 0.0,
        scale: 15.0,
    },
];

const VALUATION_METRICS: &[MetricSpec] = &[
    MetricSpec {
        keys: &["peTTM", "peBasicExclExtraTTM", "peExclExtraTTM"],
        label: "P/E (TTM)",
        higher_is_better: false,
        min: 0.1,
        max: 300.0,
        center: 20.0,
        scale: 12.0,
    },
    MetricSpec {
        keys: &["pb", "pbAnnual", "pbQuarterly"],
        label: "P/B",
        higher_is_better: false,
        min: 0.05,
        max: 50.0,
        center: 4.0,
        scale: 3.0,
    },
    MetricSpec {
        keys: &["psTTM", "psAnnual"],
        label: "P/S",
        higher_is_better: false,
        min: 0.05,
        max: 100.0,
        center: 3.0,
        scale: 2.5,
    },
    MetricSpec {
        keys: &["evEbitdaTTM", "evEbitdaAnnual"],
        label: "EV/EBITDA",
        higher_is_better: false,
        min: 0.5,
        max: 100.0,
        center: 12.0,
        scale: 6.0,
    },
    MetricSpec {
        keys: &["pfcfShareTTM", "pfcfShareAnnual"],
        label: "P/FCF",
        higher_is_better: false,
        min: 0.5,
        max: 200.0,
        center: 20.0,
        scale: 12.0,
    },
];

const QUALITY_METRICS: &[MetricSpec] = &[
    MetricSpec {
        keys: &["grossMarginTTM", "grossMarginAnnual"],
        label: "Gross margin",
        higher_is_better: true,
        min: -100.0,
        max: 100.0,
        center: 40.0,
        scale: 15.0,
    },
    MetricSpec {
        keys: &["operatingMarginTTM", "operatingMarginAnnual"],
        label: "Operating margin",
        higher_is_better: true,
        min: -100.0,
        max: 100.0,
        center: 15.0,
        scale: 12.0,
    },
    MetricSpec {
        keys: &["netProfitMarginTTM", "netProfitMarginAnnual"],
        label: "Net margin",
        higher_is_better: true,
        min: -100.0,
        max: 100.0,
        center: 10.0,
        scale: 10.0,
    },
    MetricSpec {
        keys: &["roeTTM", "roeAnnual"],
        label: "Return on equity",
        higher_is_better: true,
        min: -200.0,
        max: 300.0,
        center: 12.0,
        scale: 15.0,
    },
    MetricSpec {
        keys: &["roaTTM", "roaAnnual"],
        label: "Return on assets",
        higher_is_better: true,
        min: -100.0,
        max: 100.0,
        center: 6.0,
        scale: 8.0,
    },
    MetricSpec {
        keys: &["currentRatioQuarterly", "currentRatioAnnual"],
        label: "Current ratio",
        higher_is_better: true,
        min: 0.0,
        max: 20.0,
        center: 1.5,
        scale: 1.0,
    },
    MetricSpec {
        keys: &[
            "totalDebt/totalEquityQuarterly",
            "totalDebt/totalEquityAnnual",
        ],
        label: "Debt/equity",
        higher_is_better: false,
        min: 0.0,
        max: 20.0,
        center: 1.0,
        scale: 1.5,
    },
];

const GROWTH_METRICS: &[MetricSpec] = &[
    MetricSpec {
        keys: &["revenueGrowthTTMYoy"],
        label: "Revenue growth (TTM)",
        higher_is_better: true,
        min: -100.0,
        max: 500.0,
        center: 0.0,
        scale: 20.0,
    },
    MetricSpec {
        keys: &["revenueGrowthQuarterlyYoy"],
        label: "Revenue growth (quarter)",
        higher_is_better: true,
        min: -100.0,
        max: 500.0,
        center: 0.0,
        scale: 20.0,
    },
    MetricSpec {
        keys: &["revenueGrowth3Y"],
        label: "Revenue growth (3Y)",
        higher_is_better: true,
        min: -100.0,
        max: 500.0,
        center: 0.0,
        scale: 25.0,
    },
    MetricSpec {
        keys: &["revenueGrowth5Y"],
        label: "Revenue growth (5Y)",
        higher_is_better: true,
        min: -100.0,
        max: 500.0,
        center: 0.0,
        scale: 25.0,
    },
    MetricSpec {
        keys: &["epsGrowthTTMYoy"],
        label: "EPS growth (TTM)",
        higher_is_better: true,
        min: -100.0,
        max: 500.0,
        center: 0.0,
        scale: 25.0,
    },
    MetricSpec {
        keys: &["epsGrowthQuarterlyYoy"],
        label: "EPS growth (quarter)",
        higher_is_better: true,
        min: -100.0,
        max: 500.0,
        center: 0.0,
        scale: 25.0,
    },
    MetricSpec {
        keys: &["epsGrowth3Y"],
        label: "EPS growth (3Y)",
        higher_is_better: true,
        min: -100.0,
        max: 500.0,
        center: 0.0,
        scale: 30.0,
    },
    MetricSpec {
        keys: &["epsGrowth5Y"],
        label: "EPS growth (5Y)",
        higher_is_better: true,
        min: -100.0,
        max: 500.0,
        center: 0.0,
        scale: 30.0,
    },
];

/// Every provider metric key the factor engine can read. Used to keep peer
/// snapshots small instead of copying the full Finnhub metric map.
pub fn metric_keys() -> BTreeSet<&'static str> {
    let mut keys = BTreeSet::new();
    for group in [
        TECHNICAL_METRICS,
        VALUATION_METRICS,
        QUALITY_METRICS,
        GROWTH_METRICS,
    ] {
        for spec in group {
            keys.extend(spec.keys.iter().copied());
        }
    }
    keys
}

/// Build all seven pillars for one snapshot and its validated LLM signals.
pub fn compute_pillars(
    market: &MarketSnapshot,
    signals: &[LlmSignal],
    horizon_trading_days: u32,
) -> Vec<PillarScore> {
    vec![
        fundamental_pillar(
            TECHNICAL,
            "Technical",
            TECHNICAL_METRICS,
            market,
            "metrics",
            true,
        ),
        fundamental_pillar(
            VALUATION,
            "Valuation",
            VALUATION_METRICS,
            market,
            "metrics",
            false,
        ),
        fundamental_pillar(
            QUALITY,
            "Quality",
            QUALITY_METRICS,
            market,
            "metrics",
            false,
        ),
        fundamental_pillar(GROWTH, "Growth", GROWTH_METRICS, market, "metrics", false),
        structured_pillar(market),
        signal_pillar(LLM_EVENT, "Event (LLM)", signals, horizon_trading_days),
        signal_pillar(LLM_MOAT, "Moat (LLM)", signals, horizon_trading_days),
    ]
}

fn fundamental_pillar(
    name: &str,
    label: &str,
    specs: &[MetricSpec],
    market: &MarketSnapshot,
    evidence_factor: &str,
    add_price_distance: bool,
) -> PillarScore {
    let mut metrics = Vec::new();
    for spec in specs {
        if let Some(metric) = standardize(spec, market) {
            metrics.push(metric);
        }
    }
    if add_price_distance {
        if let Some(metric) = price_distance_metric(market) {
            metrics.push(metric);
        }
    }
    let evidence_ids = factor_evidence(market, evidence_factor);
    let (z, confidence) = aggregate(&metrics, specs.len() + usize::from(add_price_distance));
    let summary = summarize(label, &metrics, z);
    PillarScore {
        name: name.to_string(),
        label: label.to_string(),
        z,
        confidence,
        weight: 0.0,
        contribution: 0.0,
        metrics,
        summary,
        evidence_ids,
    }
}

fn standardize(spec: &MetricSpec, market: &MarketSnapshot) -> Option<PillarMetric> {
    let (key, raw) = read_metric(&market.metrics, spec)?;
    let z = cross_sectional_z(spec, key, raw, &market.peers)
        .unwrap_or_else(|| (raw - spec.center) / spec.scale);
    let z = if spec.higher_is_better { z } else { -z };
    Some(PillarMetric {
        key: key.to_string(),
        label: spec.label.to_string(),
        raw,
        z: z.clamp(-MAX_Z, MAX_Z),
    })
}

fn read_metric<'a>(
    metrics: &'a std::collections::BTreeMap<String, f64>,
    spec: &MetricSpec,
) -> Option<(&'a str, f64)> {
    for key in spec.keys {
        if let Some(value) = metrics.get(*key).copied() {
            if value.is_finite() && value >= spec.min && value <= spec.max {
                return Some((key, value));
            }
        }
    }
    None
}

/// Cross-sectional z against peers that report the same metric.
///
/// The target is included in the mean and standard deviation so a small peer
/// set cannot place every stock at an extreme. Fewer than five peer values use
/// the policy prior instead.
fn cross_sectional_z(
    spec: &MetricSpec,
    key: &str,
    raw: f64,
    peers: &[PeerSnapshot],
) -> Option<f64> {
    let mut values = vec![raw];
    for peer in peers {
        if let Some(value) = peer.metrics.get(key).copied() {
            if value.is_finite() && value >= spec.min && value <= spec.max {
                values.push(value);
            }
        }
    }
    if values.len() - 1 < MIN_PEERS {
        return None;
    }
    let count = values.len() as f64;
    let mean = values.iter().sum::<f64>() / count;
    let variance = values
        .iter()
        .map(|value| (value - mean).powi(2))
        .sum::<f64>()
        / count;
    let standard_deviation = variance.sqrt();
    (standard_deviation > 1e-9).then(|| (raw - mean) / standard_deviation)
}

fn price_distance_metric(market: &MarketSnapshot) -> Option<PillarMetric> {
    let price = market
        .price
        .filter(|price| price.is_finite() && *price > 0.0)?;
    let high = market
        .metrics
        .get("52WeekHigh")
        .copied()
        .filter(|high| high.is_finite() && *high > 0.0)?;
    let raw = ((price / high) - 1.0) * 100.0;
    Some(PillarMetric {
        key: "price_vs_52w_high".to_string(),
        label: "Distance from 52-week high".to_string(),
        raw,
        z: (raw / 15.0).clamp(-MAX_Z, MAX_Z),
    })
}

fn structured_pillar(market: &MarketSnapshot) -> PillarScore {
    let mut metrics = Vec::new();
    let mut weights = Vec::new();
    let mut evidence_ids = Vec::new();

    if let Some(recommendation) = market.recommendation.as_ref() {
        if let Some((raw, z, confidence)) = analyst_signal(recommendation) {
            metrics.push(PillarMetric {
                key: "analyst_sentiment".to_string(),
                label: "Analyst sentiment".to_string(),
                raw,
                z,
            });
            weights.push(confidence);
            evidence_ids.extend(factor_evidence(market, crate::ANALYST_FACTOR));
        }
    }
    if let Some((raw, z, confidence)) = earnings_signal(&market.earnings) {
        metrics.push(PillarMetric {
            key: "earnings_surprise".to_string(),
            label: "Average EPS surprise".to_string(),
            raw,
            z,
        });
        weights.push(confidence);
        evidence_ids.extend(factor_evidence(market, crate::EARNINGS_FACTOR));
    }
    if let Some(insiders) = market.insiders.as_ref() {
        if let Some((raw, z, confidence)) = insider_signal(insiders) {
            metrics.push(PillarMetric {
                key: "insider_balance".to_string(),
                label: "Insider buy/sell balance".to_string(),
                raw,
                z,
            });
            weights.push(confidence);
            evidence_ids.extend(factor_evidence(market, "insiders"));
        }
    }

    let z = weighted_mean(&metrics, &weights);
    let confidence = if metrics.is_empty() {
        0.0
    } else {
        weights.iter().sum::<f64>() / 3.0
    };
    PillarScore {
        name: STRUCTURED.to_string(),
        label: "Structured signals".to_string(),
        z,
        confidence: confidence.clamp(0.0, 1.0),
        weight: 0.0,
        contribution: 0.0,
        metrics,
        summary: summarize("Structured signals", &[], z),
        evidence_ids,
    }
}

fn analyst_signal(recommendation: &RecommendationSummary) -> Option<(f64, f64, f64)> {
    let total = recommendation.strong_buy
        + recommendation.buy
        + recommendation.hold
        + recommendation.sell
        + recommendation.strong_sell;
    if total <= 0 {
        return None;
    }
    let weighted = recommendation.strong_buy as f64 + recommendation.buy as f64 * 0.5
        - recommendation.sell as f64 * 0.5
        - recommendation.strong_sell as f64;
    let raw = 100.0 * weighted / total as f64;
    Some((
        raw,
        (raw / 40.0).clamp(-MAX_Z, MAX_Z),
        (total as f64 / 10.0).clamp(0.0, 1.0),
    ))
}

fn earnings_signal(earnings: &[crate::EarningsObservation]) -> Option<(f64, f64, f64)> {
    let values = earnings
        .iter()
        .filter_map(|row| row.surprise_percent)
        .filter(|value| value.is_finite())
        .take(4)
        .collect::<Vec<_>>();
    if values.is_empty() {
        return None;
    }
    let average = values.iter().sum::<f64>() / values.len() as f64;
    Some((
        average,
        (average / 5.0).clamp(-MAX_Z, MAX_Z),
        (values.len() as f64 / 4.0).clamp(0.0, 1.0),
    ))
}

fn insider_signal(insiders: &crate::InsiderBalance) -> Option<(f64, f64, f64)> {
    let total = insiders.buys + insiders.sells;
    if total == 0 {
        return None;
    }
    let raw = (f64::from(insiders.buys) - f64::from(insiders.sells)) / f64::from(total) * 100.0;
    Some((
        raw,
        (raw / 66.0).clamp(-MAX_Z, MAX_Z),
        (f64::from(total) / 10.0).clamp(0.0, 1.0),
    ))
}

fn signal_pillar(
    name: &str,
    label: &str,
    signals: &[LlmSignal],
    horizon_trading_days: u32,
) -> PillarScore {
    let rows = signals
        .iter()
        .filter(|signal| signal.pillar == name)
        .filter(|signal| {
            signal.score_raw.is_finite() && signal.confidence.is_finite() && signal.confidence > 0.0
        })
        .collect::<Vec<_>>();
    // A signal for a distant horizon is still evidence, but it should not
    // dominate a short-horizon view. Signals without a horizon apply to all.
    let weights = rows
        .iter()
        .map(|signal| signal.confidence * horizon_fit(signal, horizon_trading_days))
        .collect::<Vec<_>>();
    let total_confidence = weights.iter().sum::<f64>();
    let z = (total_confidence > 0.0).then(|| {
        rows.iter()
            .zip(&weights)
            .map(|(signal, weight)| signal.score_raw * weight)
            .sum::<f64>()
            / total_confidence
    });
    let metrics = rows
        .iter()
        .enumerate()
        .map(|(index, signal)| PillarMetric {
            key: format!("signal:{index}"),
            label: format!("{label} signal {}", index + 1),
            raw: signal.score_raw,
            z: signal.score_raw.clamp(-MAX_Z, MAX_Z),
        })
        .collect::<Vec<_>>();
    let confidence = if rows.is_empty() {
        0.0
    } else {
        total_confidence / rows.len() as f64
    };
    let mut evidence_ids = rows
        .iter()
        .flat_map(|signal| signal.evidence.iter().cloned())
        .collect::<Vec<_>>();
    evidence_ids.sort();
    evidence_ids.dedup();
    PillarScore {
        name: name.to_string(),
        label: label.to_string(),
        z: z.map(|z| z.clamp(-MAX_Z, MAX_Z)),
        confidence: confidence.clamp(0.0, 1.0),
        weight: 0.0,
        contribution: 0.0,
        metrics,
        summary: summarize(label, &[], z),
        evidence_ids,
    }
}

fn horizon_fit(signal: &LlmSignal, horizon_trading_days: u32) -> f64 {
    match signal.horizon_trading_days {
        Some(signal_horizon) => {
            let horizon = f64::from(horizon_trading_days.max(1));
            let distance = (f64::from(signal_horizon) - horizon).abs();
            1.0 / (1.0 + distance / horizon)
        }
        None => 1.0,
    }
}

fn aggregate(metrics: &[PillarMetric], total: usize) -> (Option<f64>, f64) {
    if metrics.is_empty() {
        return (None, 0.0);
    }
    let z = metrics.iter().map(|metric| metric.z).sum::<f64>() / metrics.len() as f64;
    let confidence = (metrics.len() as f64 / total.max(1) as f64).clamp(0.0, 1.0);
    (Some(z.clamp(-MAX_Z, MAX_Z)), confidence)
}

fn weighted_mean(metrics: &[PillarMetric], weights: &[f64]) -> Option<f64> {
    let total = weights.iter().sum::<f64>();
    (total > 0.0).then(|| {
        metrics
            .iter()
            .zip(weights)
            .map(|(metric, weight)| metric.z * weight)
            .sum::<f64>()
            / total
    })
}

fn summarize(label: &str, metrics: &[PillarMetric], z: Option<f64>) -> String {
    let Some(z) = z else {
        return format!("{label}: no usable data");
    };
    if metrics.is_empty() {
        return format!("{label}: z {z:+.2}");
    }
    let details = metrics
        .iter()
        .take(4)
        .map(|metric| format!("{} {:.2} (z {:+.1})", metric.label, metric.raw, metric.z))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "{label}: z {z:+.2} from {} metric(s) · {details}",
        metrics.len()
    )
}

fn factor_evidence(market: &MarketSnapshot, factor: &str) -> Vec<String> {
    let mut ids = market
        .evidence
        .iter()
        .filter(|evidence| {
            evidence
                .metadata
                .get("factor")
                .and_then(|value| value.as_str())
                == Some(factor)
        })
        .map(|evidence| evidence.id.clone())
        .collect::<Vec<_>>();
    ids.sort();
    ids.dedup();
    ids
}

/// Evidence IDs referenced by a pillar, for the narrative and audit view.
pub fn pillar_evidence(pillar: &PillarScore, evidence: &[Evidence]) -> Vec<String> {
    pillar
        .evidence_ids
        .iter()
        .filter(|id| evidence.iter().any(|row| &row.id == *id))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests;
