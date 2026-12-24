use crate::{
    EarningsObservation, FactorScore, MarketSnapshot, Rating, RecommendationSummary, ResearchError,
    Result, SCORING_VERSION,
};

pub const ANALYST_FACTOR: &str = "analyst_sentiment";
pub const EARNINGS_FACTOR: &str = "earnings_surprise";

/// Versioned deterministic policy. Changing weights or normalization rules
/// requires a new version string so old reports remain interpretable.
#[derive(Clone, Debug)]
pub struct ScoringPolicy {
    pub version: String,
    pub min_coverage: f64,
    pub analyst_weight: f64,
    pub earnings_weight: f64,
}

impl Default for ScoringPolicy {
    fn default() -> Self {
        Self {
            version: SCORING_VERSION.to_string(),
            min_coverage: 0.75,
            analyst_weight: 0.5,
            earnings_weight: 0.5,
        }
    }
}

impl ScoringPolicy {
    pub fn validate(&self) -> Result<()> {
        if self.version.trim().is_empty()
            || !self.min_coverage.is_finite()
            || !(0.0..=1.0).contains(&self.min_coverage)
            || !valid_weight(self.analyst_weight)
            || !valid_weight(self.earnings_weight)
        {
            return Err(ResearchError::Config(
                "invalid scoring version, coverage, or factor weights".to_string(),
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub struct ScoreBreakdown {
    pub score: Option<i32>,
    pub rating: Rating,
    pub confidence: f64,
    pub coverage: f64,
    pub warnings: Vec<String>,
}

pub fn factors_for_snapshot(snapshot: &MarketSnapshot, policy: &ScoringPolicy) -> Vec<FactorScore> {
    vec![
        analyst_factor(
            snapshot.recommendation.as_ref(),
            snapshot,
            policy.analyst_weight,
        ),
        earnings_factor(&snapshot.earnings, snapshot, policy.earnings_weight),
    ]
}

pub fn score_factors(factors: &[FactorScore], policy: &ScoringPolicy) -> ScoreBreakdown {
    let mut warnings = Vec::new();
    let mut total_weight = 0.0;
    let mut covered_weight = 0.0;
    let mut effective_weight = 0.0;
    let mut weighted_value = 0.0;

    for factor in factors {
        if !valid_weight(factor.weight) {
            warnings.push(format!(
                "Factor {} has an invalid weight and was ignored",
                factor.name
            ));
            continue;
        }
        total_weight += factor.weight;
        let Some(value) = factor.value.filter(|value| value.is_finite()) else {
            continue;
        };
        let confidence = if factor.confidence.is_finite() {
            factor.confidence.clamp(0.0, 1.0)
        } else {
            warnings.push(format!(
                "Factor {} has invalid confidence and was treated as missing",
                factor.name
            ));
            continue;
        };
        if confidence <= 0.0 {
            continue;
        }
        let value = value.clamp(-100.0, 100.0);
        if value != factor.value.unwrap_or(value) {
            warnings.push(format!("Factor {} was clamped to -100..100", factor.name));
        }
        covered_weight += factor.weight;
        let effective = factor.weight * confidence;
        effective_weight += effective;
        weighted_value += value * effective;
    }

    let coverage = if total_weight > 0.0 {
        (covered_weight / total_weight).clamp(0.0, 1.0)
    } else {
        warnings.push("No valid scoring factors are configured".to_string());
        0.0
    };
    let average_confidence = if covered_weight > 0.0 {
        effective_weight / covered_weight
    } else {
        0.0
    };
    let confidence = (coverage * average_confidence).clamp(0.0, 1.0);
    let enough_coverage = coverage + f64::EPSILON >= policy.min_coverage;
    let score = if enough_coverage && effective_weight > 0.0 {
        Some(
            (weighted_value / effective_weight)
                .round()
                .clamp(-100.0, 100.0) as i32,
        )
    } else {
        if total_weight > 0.0 && !enough_coverage {
            warnings.push(format!(
                "Insufficient data: factor coverage {:.0}% is below the required {:.0}%",
                coverage * 100.0,
                policy.min_coverage * 100.0
            ));
        } else if effective_weight <= 0.0 && total_weight > 0.0 {
            warnings.push("Insufficient data: no factor has usable confidence".to_string());
        }
        None
    };
    if score.is_some() && coverage < 1.0 {
        warnings.push(format!(
            "Rating uses only {:.0}% of the configured factor weight",
            coverage * 100.0
        ));
    }
    ScoreBreakdown {
        score,
        rating: Rating::from_score(score),
        confidence,
        coverage,
        warnings,
    }
}

fn analyst_factor(
    recommendation: Option<&RecommendationSummary>,
    snapshot: &MarketSnapshot,
    weight: f64,
) -> FactorScore {
    let evidence_ids = factor_evidence(snapshot, ANALYST_FACTOR);
    let Some(recommendation) = recommendation else {
        return missing_factor(
            ANALYST_FACTOR,
            weight,
            "No analyst recommendations",
            evidence_ids,
        );
    };
    let total = recommendation.total();
    if total <= 0 {
        return missing_factor(
            ANALYST_FACTOR,
            weight,
            "Analyst recommendations are empty",
            evidence_ids,
        );
    }
    let weighted = recommendation.strong_buy as f64 + recommendation.buy as f64 * 0.5
        - recommendation.sell as f64 * 0.5
        - recommendation.strong_sell as f64;
    let value = (100.0 * weighted / total as f64).clamp(-100.0, 100.0);
    let confidence = (total as f64 / 10.0).clamp(0.0, 1.0);
    FactorScore {
        name: ANALYST_FACTOR.to_string(),
        value: Some(value),
        weight,
        confidence,
        summary: format!(
            "{} ratings: {} strong buy, {} buy, {} hold, {} sell, {} strong sell",
            total,
            recommendation.strong_buy,
            recommendation.buy,
            recommendation.hold,
            recommendation.sell,
            recommendation.strong_sell
        ),
        evidence_ids,
    }
}

fn earnings_factor(
    earnings: &[EarningsObservation],
    snapshot: &MarketSnapshot,
    weight: f64,
) -> FactorScore {
    let evidence_ids = factor_evidence(snapshot, EARNINGS_FACTOR);
    let observations = earnings
        .iter()
        .filter(|row| row.surprise_percent.is_some_and(|value| value.is_finite()))
        .take(4)
        .collect::<Vec<_>>();
    if observations.is_empty() {
        return missing_factor(
            EARNINGS_FACTOR,
            weight,
            "No earnings surprise observations",
            evidence_ids,
        );
    }
    let average = observations
        .iter()
        .filter_map(|row| row.surprise_percent)
        .sum::<f64>()
        / observations.len() as f64;
    FactorScore {
        name: EARNINGS_FACTOR.to_string(),
        // Five percentage points of average surprise maps to 25 points.
        value: Some((average * 5.0).clamp(-100.0, 100.0)),
        weight,
        confidence: observations.len() as f64 / 4.0,
        summary: format!(
            "Average EPS surprise {:.2}% across {} recent quarter(s)",
            average,
            observations.len()
        ),
        evidence_ids,
    }
}

fn missing_factor(
    name: &str,
    weight: f64,
    summary: &str,
    evidence_ids: Vec<String>,
) -> FactorScore {
    FactorScore {
        name: name.to_string(),
        value: None,
        weight,
        confidence: 0.0,
        summary: summary.to_string(),
        evidence_ids,
    }
}

fn factor_evidence(snapshot: &MarketSnapshot, factor: &str) -> Vec<String> {
    snapshot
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
        .collect()
}

fn valid_weight(weight: f64) -> bool {
    weight.is_finite() && weight > 0.0
}

trait RecommendationTotal {
    fn total(&self) -> i64;
}

impl RecommendationTotal for RecommendationSummary {
    fn total(&self) -> i64 {
        self.strong_buy
            .saturating_add(self.buy)
            .saturating_add(self.hold)
            .saturating_add(self.sell)
            .saturating_add(self.strong_sell)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Evidence;

    fn factor(name: &str, value: Option<f64>, confidence: f64) -> FactorScore {
        FactorScore {
            name: name.to_string(),
            value,
            weight: 0.5,
            confidence,
            summary: String::new(),
            evidence_ids: Vec::new(),
        }
    }

    #[test]
    fn research_score_v1_policy_is_pinned() {
        let policy = ScoringPolicy::default();
        assert_eq!(policy.version, "research-score-v1");
        assert_eq!(policy.min_coverage, 0.75);
        assert_eq!(policy.analyst_weight, 0.5);
        assert_eq!(policy.earnings_weight, 0.5);
    }

    #[test]
    fn rating_thresholds_are_stable() {
        assert_eq!(Rating::from_score(Some(60)), Rating::StrongBuy);
        assert_eq!(Rating::from_score(Some(20)), Rating::Buy);
        assert_eq!(Rating::from_score(Some(19)), Rating::Neutral);
        assert_eq!(Rating::from_score(Some(-20)), Rating::Sell);
        assert_eq!(Rating::from_score(Some(-60)), Rating::StrongSell);
        assert_eq!(Rating::from_score(None), Rating::InsufficientData);
    }

    #[test]
    fn low_coverage_never_produces_a_score() {
        let policy = ScoringPolicy::default();
        let result = score_factors(
            &[
                factor(ANALYST_FACTOR, Some(100.0), 1.0),
                factor(EARNINGS_FACTOR, None, 0.0),
            ],
            &policy,
        );
        assert_eq!(result.score, None);
        assert_eq!(result.rating, Rating::InsufficientData);
        assert_eq!(result.coverage, 0.5);
        assert!(result
            .warnings
            .iter()
            .any(|warning| warning.contains("Insufficient data")));
    }

    #[test]
    fn confidence_changes_weight_not_the_scale() {
        let policy = ScoringPolicy {
            min_coverage: 0.0,
            ..ScoringPolicy::default()
        };
        let result = score_factors(
            &[
                factor(ANALYST_FACTOR, Some(100.0), 1.0),
                factor(EARNINGS_FACTOR, Some(0.0), 0.25),
            ],
            &policy,
        );
        assert_eq!(result.score, Some(80));
        assert_eq!(result.coverage, 1.0);
        assert_eq!(result.confidence, 0.625);
    }

    #[test]
    fn snapshot_factors_use_typed_data_and_provenance() {
        let mut snapshot = MarketSnapshot::empty("AAPL");
        snapshot.recommendation = Some(RecommendationSummary {
            strong_buy: 6,
            buy: 2,
            hold: 1,
            sell: 1,
            strong_sell: 0,
            score: None,
        });
        snapshot.earnings = vec![EarningsObservation {
            period: "2026-09-30".to_string(),
            surprise_percent: Some(4.0),
        }];
        for (id, factor_name) in [("rec-1", ANALYST_FACTOR), ("eps-1", EARNINGS_FACTOR)] {
            let mut evidence =
                Evidence::new(id, crate::EvidenceKind::MarketData, "fixture", id, id);
            evidence.metadata = serde_json::json!({"factor": factor_name});
            snapshot.evidence.push(evidence);
        }
        let factors = factors_for_snapshot(&snapshot, &ScoringPolicy::default());
        assert_eq!(factors[0].value, Some(65.0));
        assert_eq!(factors[0].evidence_ids, vec!["rec-1"]);
        assert_eq!(factors[1].value, Some(20.0));
        assert_eq!(factors[1].confidence, 0.25);
    }
}
