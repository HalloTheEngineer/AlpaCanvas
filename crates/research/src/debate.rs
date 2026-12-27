//! Red-team review of the final thesis.
//!
//! This is a bounded adversarial pass, not another scoring model. It receives
//! the thesis and the collected evidence and returns structured challenges.
//! It never changes the deterministic rating.

use crate::{ResearchError, Result};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DebateVerdict {
    Support,
    Challenge,
    #[default]
    Mixed,
}

impl DebateVerdict {
    pub fn label(self) -> &'static str {
        match self {
            Self::Support => "Supports the thesis",
            Self::Challenge => "Challenges the thesis",
            Self::Mixed => "Mixed review",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DebateReview {
    pub verdict: DebateVerdict,
    #[serde(default)]
    pub bull_points: Vec<String>,
    #[serde(default)]
    pub bear_points: Vec<String>,
    #[serde(default)]
    pub unsupported_claims: Vec<String>,
    #[serde(default)]
    pub missing_evidence: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weakest_assumption: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invalidation: Option<String>,
    pub confidence: f64,
}

pub const DEBATE_SCHEMA: &str = r#"{
  "verdict": "support | challenge | mixed",
  "bull_points": ["strongest evidence-backed upside point"],
  "bear_points": ["strongest evidence-backed downside point"],
  "unsupported_claims": ["claim in the thesis that the evidence does not support"],
  "missing_evidence": ["evidence that would materially change the conclusion"],
  "weakest_assumption": "most consequential local valuation assumption, or null",
  "invalidation": "observable condition that would materially weaken the thesis, or null",
  "confidence": 0.0
}"#;

pub fn parse(raw: &str) -> Result<DebateReview> {
    if raw.trim().is_empty() {
        return Err(ResearchError::Protocol(
            "red-team review response was empty".to_string(),
        ));
    }
    let json = extract_json(raw)?;
    let mut review: DebateReview = serde_json::from_str(&json).map_err(|error| {
        ResearchError::Protocol(format!("red-team review is not valid JSON: {error}"))
    })?;
    review.bull_points = clean(review.bull_points);
    review.bear_points = clean(review.bear_points);
    review.unsupported_claims = clean(review.unsupported_claims);
    review.missing_evidence = clean(review.missing_evidence);
    review.weakest_assumption = clean(review.weakest_assumption.into_iter().collect())
        .into_iter()
        .next();
    review.invalidation = clean(review.invalidation.into_iter().collect())
        .into_iter()
        .next();
    review.confidence = if review.confidence.is_finite() {
        review.confidence.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if review.bull_points.is_empty()
        && review.bear_points.is_empty()
        && review.unsupported_claims.is_empty()
        && review.missing_evidence.is_empty()
        && review.weakest_assumption.is_none()
        && review.invalidation.is_none()
    {
        return Err(ResearchError::Protocol(
            "red-team review contained no usable points".to_string(),
        ));
    }
    Ok(review)
}

fn clean(values: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::BTreeSet::new();
    values
        .into_iter()
        .map(|value| value.trim().chars().take(400).collect::<String>())
        .filter(|value| !value.is_empty() && seen.insert(value.clone()))
        .take(6)
        .collect()
}

fn extract_json(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.starts_with('{') && trimmed.ends_with('}') {
        return Ok(trimmed.to_string());
    }
    let start = trimmed
        .find('{')
        .ok_or_else(|| ResearchError::Protocol("red-team review has no JSON object".to_string()))?;
    let end = trimmed
        .rfind('}')
        .ok_or_else(|| ResearchError::Protocol("red-team review has no JSON object".to_string()))?;
    if end <= start {
        return Err(ResearchError::Protocol(
            "red-team review has no JSON object".to_string(),
        ));
    }
    Ok(trimmed[start..=end].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_cleans_a_review() {
        let review = parse(
            r#"{"verdict":"challenge","bull_points":["Demand"],"bear_points":["Margin risk"],
             "unsupported_claims":[" Growth will double "],"missing_evidence":["Backlog"],"confidence":1.4}"#,
        )
        .unwrap();
        assert_eq!(review.verdict, DebateVerdict::Challenge);
        assert_eq!(review.unsupported_claims, vec!["Growth will double"]);
        assert_eq!(review.confidence, 1.0);
    }

    #[test]
    fn empty_reviews_are_rejected() {
        assert!(parse(r#"{"verdict":"mixed","confidence":0.5}"#).is_err());
        let error = parse("   ").unwrap_err();
        assert!(error.to_string().contains("response was empty"));
    }
}
