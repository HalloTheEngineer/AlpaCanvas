use crate::{ResearchError, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ModelThesis {
    pub summary: String,
    pub bull_case: String,
    pub bear_case: String,
    pub catalysts: Vec<String>,
    pub risks: Vec<String>,
    pub evidence_ids: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct ThesisReview {
    pub thesis: ModelThesis,
    pub warnings: Vec<String>,
    pub valid: bool,
}

pub fn parse_thesis(
    raw: &str,
    known_evidence: &BTreeSet<String>,
    score: Option<i32>,
) -> Result<ThesisReview> {
    let json = extract_json(raw)?;
    let mut thesis: ModelThesis = serde_json::from_str(json).map_err(|error| {
        ResearchError::Protocol(format!(
            "model thesis is not the required JSON schema: {error}"
        ))
    })?;
    let mut warnings = Vec::new();
    let mut valid = true;
    if raw.trim() != json.trim() {
        warnings
            .push("Model output was extracted from surrounding text or a code fence".to_string());
    }

    thesis.summary = clean_narrative(&thesis.summary, 8_000, &mut warnings);
    thesis.bull_case = clean_narrative(&thesis.bull_case, 6_000, &mut warnings);
    thesis.bear_case = clean_narrative(&thesis.bear_case, 6_000, &mut warnings);
    clean_list(&mut thesis.catalysts, 1_000, &mut warnings);
    clean_list(&mut thesis.risks, 1_000, &mut warnings);
    if thesis.summary.is_empty() {
        valid = false;
        warnings.push("Model thesis has no summary".to_string());
    }
    if score.is_some() && (thesis.bull_case.is_empty() || thesis.bear_case.is_empty()) {
        valid = false;
        warnings.push("A rated thesis must include both bull and bear cases".to_string());
    }

    let mut seen = BTreeSet::new();
    let mut evidence_ids = Vec::new();
    for id in &thesis.evidence_ids {
        let id = id.trim();
        if id.is_empty() || id.len() > 200 || !seen.insert(id.to_string()) {
            continue;
        }
        if known_evidence.contains(id) {
            evidence_ids.push(id.to_string());
        } else {
            valid = false;
            warnings.push(format!("Model cited unknown evidence ID {id}"));
        }
    }
    if thesis.evidence_ids.len() > 50 {
        valid = false;
        warnings.push("Model supplied too many evidence citations".to_string());
        evidence_ids.truncate(50);
    }
    if score.is_some() && evidence_ids.is_empty() {
        valid = false;
        warnings.push("A rated thesis must cite at least one known evidence ID".to_string());
    }
    let narrative = format!(
        "{}\n{}\n{}\n{}\n{}",
        thesis.summary,
        thesis.bull_case,
        thesis.bear_case,
        thesis.catalysts.join("\n"),
        thesis.risks.join("\n")
    );
    if score.is_some()
        && !evidence_ids.is_empty()
        && !evidence_ids.iter().any(|id| narrative.contains(id))
    {
        valid = false;
        warnings
            .push("Rated thesis evidence IDs are not cited inline in the narrative".to_string());
    }
    for id in &evidence_ids {
        if !narrative.contains(id) {
            warnings.push(format!("Evidence {id} is listed but not cited inline"));
        }
    }
    thesis.evidence_ids = evidence_ids;
    Ok(ThesisReview {
        thesis,
        warnings,
        valid,
    })
}

fn extract_json(raw: &str) -> Result<&str> {
    let trimmed = raw.trim();
    let start = trimmed.find('{').ok_or_else(|| {
        ResearchError::Protocol("model returned no JSON thesis object".to_string())
    })?;
    let end = trimmed.rfind('}').ok_or_else(|| {
        ResearchError::Protocol("model returned an incomplete JSON thesis object".to_string())
    })?;
    if end < start {
        return Err(ResearchError::Protocol(
            "model returned an invalid JSON thesis object".to_string(),
        ));
    }
    Ok(&trimmed[start..=end])
}

fn clean_narrative(value: &str, limit: usize, warnings: &mut Vec<String>) -> String {
    let cleaned = value
        .chars()
        .map(|character| {
            if character.is_control() && !matches!(character, '\n' | '\t') {
                ' '
            } else {
                character
            }
        })
        .collect::<String>();
    let mut chars = cleaned.trim().chars();
    let prefix = chars.by_ref().take(limit).collect::<String>();
    if chars.next().is_some() {
        warnings.push("Model narrative was truncated to its field limit".to_string());
        format!("{prefix}…")
    } else {
        prefix
    }
}

fn clean_list(values: &mut Vec<String>, item_limit: usize, warnings: &mut Vec<String>) {
    if values.len() > 20 {
        warnings.push("Model list was truncated to 20 items".to_string());
        values.truncate(20);
    }
    for value in values.iter_mut() {
        *value = clean_narrative(value, item_limit, warnings);
    }
    values.retain(|value| !value.is_empty());
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn known() -> BTreeSet<String> {
        BTreeSet::from(["evidence-1".to_string()])
    }

    #[test]
    fn valid_thesis_keeps_only_known_citations() {
        let raw = json!({
            "summary": "Supported thesis [evidence-1]",
            "bull_case": "Upside [evidence-1]",
            "bear_case": "Downside [evidence-1]",
            "catalysts": ["earnings"],
            "risks": ["valuation"],
            "evidence_ids": ["evidence-1"]
        })
        .to_string();
        let review = parse_thesis(&raw, &known(), Some(20)).unwrap();
        assert!(review.valid);
        assert_eq!(review.thesis.evidence_ids, vec!["evidence-1"]);
    }

    #[test]
    fn unknown_citations_and_model_scores_are_not_accepted() {
        let raw = json!({
            "summary": "Made up [unknown]",
            "bull_case": "Upside",
            "bear_case": "Downside",
            "evidence_ids": ["unknown"]
        })
        .to_string();
        let review = parse_thesis(&raw, &known(), Some(20)).unwrap();
        assert!(!review.valid);
        assert!(review.thesis.evidence_ids.is_empty());

        let raw = json!({"summary": "thesis", "score": 100}).to_string();
        assert!(parse_thesis(&raw, &known(), None).is_err());
    }

    #[test]
    fn insufficient_data_thesis_does_not_need_a_rating_citation() {
        let raw = json!({"summary": "Insufficient public data"}).to_string();
        let review = parse_thesis(&raw, &BTreeSet::new(), None).unwrap();
        assert!(review.valid);
        assert!(review.thesis.evidence_ids.is_empty());
    }
}
