use crate::{ResearchError, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ModelThesis {
    pub summary: String,
    pub bull_case: String,
    pub bear_case: String,
    #[serde(default, deserialize_with = "one_or_many")]
    pub catalysts: Vec<String>,
    #[serde(default, deserialize_with = "one_or_many")]
    pub risks: Vec<String>,
    #[serde(default, deserialize_with = "one_or_many")]
    pub evidence_ids: Vec<String>,
}

fn one_or_many<'de, D>(deserializer: D) -> std::result::Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany {
        One(String),
        Many(Vec<String>),
    }
    match OneOrMany::deserialize(deserializer)? {
        OneOrMany::One(value) => Ok(vec![value]),
        OneOrMany::Many(values) => Ok(values),
    }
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
    let extracted = extract_json(raw)?;
    let normalized = normalize_thesis_json(extracted);
    let mut thesis: ModelThesis = serde_json::from_str(&normalized).map_err(|error| {
        ResearchError::Protocol(format!(
            "model thesis is not the required JSON schema: {error}"
        ))
    })?;
    let mut warnings = Vec::new();
    let mut valid = true;
    if raw.trim() != extracted.trim() {
        warnings
            .push("Model output was extracted from surrounding text or a code fence".to_string());
    }
    if normalized != extracted {
        warnings.push(
            "Model output had unbracketed list fields; arrays were reconstructed".to_string(),
        );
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

fn normalize_thesis_json(json: &str) -> String {
    let mut current = json.to_string();
    for key in ["catalysts", "risks", "evidence_ids"] {
        current = repair_unbracketed_array(&current, key);
    }
    current
}

/// The model sometimes writes `"risks": "a", "b"` instead of an array.
/// Reconstruct the array from consecutive string literals without touching
/// any other field.
fn repair_unbracketed_array(json: &str, key: &str) -> String {
    let needle = format!("\"{key}\"");
    let mut search = 0;
    while let Some(relative) = json[search..].find(&needle) {
        let key_start = search + relative;
        let previous = json[..key_start]
            .chars()
            .rev()
            .find(|ch| !ch.is_whitespace());
        if !matches!(previous, Some('{' | ',')) {
            search = key_start + needle.len();
            continue;
        }
        let mut index = skip_ws(json, key_start + needle.len());
        if json.as_bytes().get(index) != Some(&b':') {
            search = index + 1;
            continue;
        }
        index = skip_ws(json, index + 1);
        if matches!(json.as_bytes().get(index), Some(b'[' | b'{')) {
            search = index + 1;
            continue;
        }
        if json.as_bytes().get(index) != Some(&b'"') {
            search = index + 1;
            continue;
        }
        let value_start = index;
        let mut values = Vec::new();
        let mut last_end = index;
        while let Some((value, end)) = parse_json_string(json, index) {
            values.push(value);
            last_end = end;
            let comma = skip_ws(json, end);
            if json.as_bytes().get(comma) != Some(&b',') {
                break;
            }
            let next = skip_ws(json, comma + 1);
            if json.as_bytes().get(next) != Some(&b'"') {
                break;
            }
            if let Some((_, key_end)) = parse_json_string(json, next) {
                if json.as_bytes().get(skip_ws(json, key_end)) == Some(&b':') {
                    break;
                }
            }
            index = next;
        }
        let stray = skip_ws(json, last_end);
        if json.as_bytes().get(stray) == Some(&b']') {
            // The model sometimes leaves a closing bracket without an opener.
            last_end = stray + 1;
        }
        let array = format!(
            "[{}]",
            values
                .iter()
                .map(|value| serde_json::to_string(value).unwrap_or_default())
                .collect::<Vec<_>>()
                .join(", ")
        );
        let mut repaired = String::with_capacity(json.len() + array.len());
        repaired.push_str(&json[..value_start]);
        repaired.push_str(&array);
        repaired.push_str(&json[last_end..]);
        return repaired;
    }
    json.to_string()
}

fn parse_json_string(json: &str, start: usize) -> Option<(String, usize)> {
    if json.as_bytes().get(start) != Some(&b'"') {
        return None;
    }
    let mut index = start + 1;
    let mut escaped = false;
    while let Some(&byte) = json.as_bytes().get(index) {
        if escaped {
            escaped = false;
        } else if byte == b'\\' {
            escaped = true;
        } else if byte == b'"' {
            let raw = &json[start..=index];
            return serde_json::from_str::<String>(raw)
                .ok()
                .map(|value| (value, index + 1));
        }
        index += 1;
    }
    None
}

fn skip_ws(json: &str, start: usize) -> usize {
    let mut index = start;
    while json
        .as_bytes()
        .get(index)
        .is_some_and(u8::is_ascii_whitespace)
    {
        index += 1;
    }
    index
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
    fn unbracketed_lists_are_reconstructed() {
        let raw = r#"{"summary":"thesis [evidence-1]","bull_case":"bull [evidence-1]","bear_case":"bear [evidence-1]","catalysts":"one catalyst [evidence-1]","risks":"first risk [evidence-1]", "second risk [evidence-1]","evidence_ids":["evidence-1"]}"#;
        let review = parse_thesis(raw, &known(), Some(20)).unwrap();
        assert!(review.valid);
        assert_eq!(review.thesis.risks.len(), 2);
        assert_eq!(review.thesis.catalysts.len(), 1);
        assert!(review
            .warnings
            .iter()
            .any(|warning| warning.contains("unbracketed list")));
    }

    #[test]
    fn a_single_string_list_is_accepted() {
        let raw = json!({
            "summary": "thesis [evidence-1]",
            "bull_case": "bull [evidence-1]",
            "bear_case": "bear [evidence-1]",
            "catalysts": "single catalyst [evidence-1]",
            "risks": ["single risk [evidence-1]"]
        })
        .to_string();
        let review = parse_thesis(&raw, &known(), Some(20)).unwrap();
        assert_eq!(review.thesis.catalysts.len(), 1);
        assert_eq!(review.thesis.risks.len(), 1);
    }

    #[test]
    fn insufficient_data_thesis_does_not_need_a_rating_citation() {
        let raw = json!({"summary": "Insufficient public data"}).to_string();
        let review = parse_thesis(&raw, &BTreeSet::new(), None).unwrap();
        assert!(review.valid);
        assert!(review.thesis.evidence_ids.is_empty());
    }
}
