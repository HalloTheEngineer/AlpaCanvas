use crate::{factors, LlmSignal, ResearchError, Result};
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
    /// Structured event and moat signals. Optional so older model outputs and
    /// saved reports remain valid; a missing list simply reduces coverage.
    #[serde(default)]
    pub signals: Vec<LlmSignal>,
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
    let mut corrections = std::collections::BTreeMap::new();
    for id in &thesis.evidence_ids {
        let id = id.trim();
        if id.is_empty() || id.len() > 200 || !seen.insert(id.to_string()) {
            continue;
        }
        if known_evidence.contains(id) {
            evidence_ids.push(id.to_string());
            continue;
        }
        if let Some(corrected) = nearest_known(id, known_evidence) {
            corrections.insert(id.to_string(), corrected.to_string());
            warnings.push(format!("Corrected near-match citation {id} to {corrected}"));
            if seen.insert(corrected.to_string()) {
                evidence_ids.push(corrected.to_string());
            }
        } else {
            valid = false;
            warnings.push(format!("Model cited unknown evidence ID {id}"));
        }
    }
    if !corrections.is_empty() {
        for text in [
            &mut thesis.summary,
            &mut thesis.bull_case,
            &mut thesis.bear_case,
        ] {
            apply_corrections(text, &corrections);
        }
        for list in [&mut thesis.catalysts, &mut thesis.risks] {
            for text in list {
                apply_corrections(text, &corrections);
            }
        }
        for signal in &mut thesis.signals {
            for id in &mut signal.evidence {
                if let Some(corrected) = corrections.get(id) {
                    *id = corrected.clone();
                }
            }
        }
    }
    clean_signals(&mut thesis.signals, known_evidence, &mut warnings);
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

pub(crate) fn decision_evidence_ids(evidence: &[crate::Evidence]) -> BTreeSet<String> {
    evidence
        .iter()
        .filter(|item| {
            !matches!(item.kind, crate::EvidenceKind::ModelDerived)
                && item
                    .metadata
                    .get("factor")
                    .and_then(serde_json::Value::as_str)
                    != Some("web_search")
        })
        .map(|item| item.id.clone())
        .collect()
}

pub(crate) fn cited_ids<'a>(texts: impl IntoIterator<Item = &'a str>) -> BTreeSet<&'a str> {
    texts
        .into_iter()
        .flat_map(|text| {
            text.split('[')
                .skip(1)
                .filter_map(|part| part.split_once(']').map(|(id, _)| id))
        })
        .collect()
}

pub(crate) fn parse_grounded_thesis(
    raw: &str,
    known_evidence: &BTreeSet<String>,
    score: Option<i32>,
) -> Result<ThesisReview> {
    let mut review = parse_thesis(raw, known_evidence, score)?;
    let thesis = &review.thesis;
    // A data-only response can state that evidence is insufficient. Every
    // substantive section, risk and catalyst must identify its source locally.
    let data_only = score.is_none()
        && thesis.bull_case.is_empty()
        && thesis.bear_case.is_empty()
        && thesis.risks.is_empty()
        && thesis.catalysts.is_empty()
        && thesis.signals.is_empty()
        && thesis.evidence_ids.is_empty()
        && thesis.summary.to_lowercase().starts_with("insufficient");
    if data_only {
        return Ok(review);
    }
    let mut cited = BTreeSet::new();
    for (label, text) in [
        ("Summary", thesis.summary.as_str()),
        ("Bull case", thesis.bull_case.as_str()),
        ("Bear case", thesis.bear_case.as_str()),
    ]
    .into_iter()
    .chain(
        thesis
            .catalysts
            .iter()
            .map(|text| ("Catalyst", text.as_str())),
    )
    .chain(thesis.risks.iter().map(|text| ("Risk", text.as_str())))
    {
        for claim in text.split('\n').filter(|claim| !claim.trim().is_empty()) {
            let ids = cited_ids([claim]);
            if ids.is_empty() || ids.iter().any(|id| !known_evidence.contains(*id)) {
                review.valid = false;
                review.warnings.push(format!(
                    "{label} claim needs an exact inline evidence citation: {}",
                    claim.chars().take(120).collect::<String>()
                ));
            }
            cited.extend(ids);
        }
    }
    if review
        .warnings
        .iter()
        .any(|warning| warning.starts_with("Corrected near-match citation"))
    {
        review.valid = false;
    }
    if review.valid {
        review.thesis.evidence_ids = cited.into_iter().map(str::to_string).collect();
    }
    Ok(review)
}

/// Keep only well-formed signals whose evidence resolves locally.
///
/// A bad signal is dropped with a warning instead of failing the whole thesis:
/// the deterministic pillars and the narrative remain usable.
fn clean_signals(
    signals: &mut Vec<LlmSignal>,
    known_evidence: &BTreeSet<String>,
    warnings: &mut Vec<String>,
) {
    if signals.len() > 8 {
        warnings.push(
            "Model supplied more than eight structured signals; extras were dropped".to_string(),
        );
        signals.truncate(8);
    }
    let mut kept = Vec::new();
    for signal in signals.drain(..) {
        let name = signal.pillar.trim().to_ascii_lowercase();
        if name != factors::LLM_EVENT && name != factors::LLM_MOAT {
            warnings.push(format!(
                "Dropped structured signal with unknown pillar {}",
                signal.pillar
            ));
            continue;
        }
        if !signal.score_raw.is_finite() || !(-3.0..=3.0).contains(&signal.score_raw) {
            warnings.push(format!("Dropped {name} signal with score outside -3..3"));
            continue;
        }
        if !signal.confidence.is_finite() || !(0.0..=1.0).contains(&signal.confidence) {
            warnings.push(format!(
                "Dropped {name} signal with confidence outside 0..1"
            ));
            continue;
        }
        if let Some(days) = signal.horizon_trading_days {
            if days == 0 || days > 252 {
                warnings.push(format!("Dropped {name} signal with an invalid horizon"));
                continue;
            }
        }
        if signal
            .source_doc_hash
            .as_deref()
            .is_some_and(|hash| !is_sha256(hash))
        {
            warnings.push(format!(
                "Dropped {name} signal with a malformed source hash"
            ));
            continue;
        }
        let mut evidence = Vec::new();
        let mut unknown = false;
        for id in &signal.evidence {
            let id = id.trim();
            if id.is_empty() || id.len() > 200 {
                continue;
            }
            if known_evidence.contains(id) {
                if !evidence.iter().any(|known| known == id) {
                    evidence.push(id.to_string());
                }
            } else if let Some(corrected) = nearest_known(id, known_evidence) {
                warnings.push(format!(
                    "Corrected near-match citation {id} to {corrected} in a structured signal"
                ));
                if !evidence.iter().any(|known| known == corrected) {
                    evidence.push(corrected.to_string());
                }
            } else {
                unknown = true;
                warnings.push(format!(
                    "Structured {name} signal cites unknown evidence ID {id}"
                ));
            }
        }
        if unknown || evidence.is_empty() {
            if !unknown {
                warnings.push(format!("Dropped {name} signal without local evidence"));
            }
            continue;
        }
        kept.push(LlmSignal {
            pillar: name,
            score_raw: signal.score_raw,
            confidence: signal.confidence,
            horizon_trading_days: signal.horizon_trading_days,
            event_flags: signal
                .event_flags
                .into_iter()
                .map(|flag| flag.trim().to_string())
                .filter(|flag| !flag.is_empty() && flag.len() <= 60)
                .take(8)
                .collect(),
            evidence,
            source_doc_hash: signal.source_doc_hash,
        });
    }
    *signals = kept;
}

fn is_sha256(value: &str) -> bool {
    value.len() == 64 && value.chars().all(|ch| ch.is_ascii_hexdigit())
}

/// Correct a citation that differs from a known evidence ID by one edit.
///
/// Hashes are long and model typos are common; only a unique one-edit match in
/// the same ID family is corrected. Anything ambiguous stays an unknown
/// citation and keeps the report partial.
fn nearest_known<'a>(id: &str, known: &'a BTreeSet<String>) -> Option<&'a str> {
    if id.len() < 8 {
        return None;
    }
    let family = id.split(':').next()?;
    let mut matches = Vec::new();
    for candidate in known {
        if candidate.split(':').next() != Some(family) {
            continue;
        }
        if candidate.len().abs_diff(id.len()) > 1 {
            continue;
        }
        if within_one_edit(id, candidate) {
            matches.push(candidate.as_str());
        }
    }
    (matches.len() == 1).then(|| matches[0])
}

fn within_one_edit(left: &str, right: &str) -> bool {
    let left = left.chars().collect::<Vec<_>>();
    let right = right.chars().collect::<Vec<_>>();
    if left.len().abs_diff(right.len()) > 1 {
        return false;
    }
    let mut previous = (0..=right.len()).collect::<Vec<_>>();
    for (row, left_char) in left.iter().enumerate() {
        let mut current = vec![row + 1];
        for (column, right_char) in right.iter().enumerate() {
            let substitution = previous[column] + usize::from(left_char != right_char);
            current.push(
                (previous[column + 1] + 1)
                    .min(current[column] + 1)
                    .min(substitution),
            );
        }
        if current.iter().all(|distance| *distance > 1) {
            return false;
        }
        previous = current;
    }
    previous[right.len()] <= 1
}

fn apply_corrections(text: &mut String, corrections: &std::collections::BTreeMap<String, String>) {
    for (wrong, right) in corrections {
        *text = text.replace(&format!("[{wrong}]"), &format!("[{right}]"));
    }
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
    fn grounded_thesis_rejects_an_uncited_risk_and_bracketless_claim() {
        let evidence = BTreeSet::from(["sec:annual".to_string()]);
        let raw = serde_json::json!({
            "summary": "Operating margins improved [sec:annual]",
            "bull_case": "Margins could persist [sec:annual]",
            "bear_case": "sec:annual notes weak demand",
            "risks": ["Market share is falling"],
            "evidence_ids": ["sec:annual"]
        })
        .to_string();
        let review = parse_grounded_thesis(&raw, &evidence, Some(35)).unwrap();
        assert!(!review.valid);
        assert!(review
            .warnings
            .iter()
            .any(|warning| warning.starts_with("Risk claim")));
        assert!(review
            .warnings
            .iter()
            .any(|warning| warning.starts_with("Bear case claim")));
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
    fn corrects_a_unique_one_edit_citation_typo() {
        let known = BTreeSet::from([
            "web:8b8e76d52cf12bcb".to_string(),
            "web:2eb8b56ca200d526".to_string(),
        ]);
        let raw = json!({
            "summary": "Rates could double [web:8b8e76d52cf12cb]",
            "bull_case": "Contracted pricing [web:8b8e76d52cf12cb]",
            "bear_case": "Cycle risk [web:8b8e76d52cf12bcb]",
            "catalysts": ["price resets [web:8b8e76d52cf12cb]"],
            "risks": ["valuation"],
            "evidence_ids": ["web:8b8e76d52cf12cb"]
        })
        .to_string();
        let review = parse_thesis(&raw, &known, Some(60)).unwrap();
        assert!(review.valid);
        assert_eq!(review.thesis.evidence_ids, vec!["web:8b8e76d52cf12bcb"]);
        assert!(review.thesis.summary.contains("web:8b8e76d52cf12bcb"));
        assert!(!review.thesis.summary.contains("web:8b8e76d52cf12cb]"));
        assert!(review.thesis.catalysts[0].contains("web:8b8e76d52cf12bcb"));
        assert!(review
            .warnings
            .iter()
            .any(|warning| warning.contains("Corrected near-match citation")));
    }

    #[test]
    fn structured_signals_are_validated_individually() {
        let raw = json!({
            "summary": "Thesis [evidence-1]",
            "bull_case": "Bull [evidence-1]",
            "bear_case": "Bear [evidence-1]",
            "evidence_ids": ["evidence-1"],
            "signals": [
                {
                    "pillar": "llm_event",
                    "score_raw": 1.2,
                    "confidence": 0.7,
                    "horizon_trading_days": 63,
                    "event_flags": ["guidance_cut"],
                    "evidence": ["evidence-1"]
                },
                {
                    "pillar": "llm_moat",
                    "score_raw": 4.5,
                    "confidence": 0.5,
                    "evidence": ["evidence-1"]
                },
                {
                    "pillar": "llm_event",
                    "score_raw": 0.5,
                    "confidence": 0.5,
                    "evidence": ["web:unknown"]
                }
            ]
        })
        .to_string();
        let review = parse_thesis(&raw, &known(), Some(20)).unwrap();
        assert!(review.valid);
        assert_eq!(review.thesis.signals.len(), 1);
        assert_eq!(review.thesis.signals[0].pillar, "llm_event");
        assert!(review
            .warnings
            .iter()
            .any(|warning| warning.contains("outside -3..3")));
        assert!(review
            .warnings
            .iter()
            .any(|warning| warning.contains("unknown evidence ID")));
    }

    #[test]
    fn ambiguous_or_distant_citations_stay_invalid() {
        let known = BTreeSet::from([
            "web:aaaaaaaaaaaaaaaa".to_string(),
            "web:aaaaaaaaaaaaaaab".to_string(),
        ]);
        let raw = json!({
            "summary": "Unknown [web:aaaaaaaaaaaaaaac]",
            "bull_case": "Bull",
            "bear_case": "Bear",
            "evidence_ids": ["web:aaaaaaaaaaaaaaac"]
        })
        .to_string();
        let review = parse_thesis(&raw, &known, Some(20)).unwrap();
        assert!(!review.valid);
        assert!(review.thesis.evidence_ids.is_empty());
    }

    #[test]
    fn insufficient_data_thesis_does_not_need_a_rating_citation() {
        let raw = json!({"summary": "Insufficient public data"}).to_string();
        let review = parse_thesis(&raw, &BTreeSet::new(), None).unwrap();
        assert!(review.valid);
        assert!(review.thesis.evidence_ids.is_empty());
    }
}
