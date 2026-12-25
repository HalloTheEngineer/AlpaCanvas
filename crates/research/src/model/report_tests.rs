//! Report compatibility and repair tests.

use super::*;

fn context() -> RunContext {
    let now = Utc::now();
    RunContext {
        schema_version: RESEARCH_SCHEMA_VERSION,
        run_id: "run".to_string(),
        symbol: "AAPL".to_string(),
        model: "test".to_string(),
        horizon_days: 90,
        created_at: now,
        deadline_at: now + chrono::Duration::minutes(30),
        max_steps: 12,
        max_tool_calls: 24,
        horizon_trading_days: Some(63),
        scoring_version: SCORING_VERSION.to_string(),
        curated_sources: Vec::new(),
        web_search_enabled: false,
        source_reading_enabled: false,
    }
}

#[test]
fn older_reports_without_v2_fields_still_load() {
    let report = ResearchReport::new(&context(), RunStatus::Completed);
    let mut value = serde_json::to_value(&report).unwrap();
    let object = value.as_object_mut().unwrap();
    for key in ["pillars", "composite_z", "horizon_trading_days", "signals"] {
        object.remove(key);
    }
    let loaded: ResearchReport = serde_json::from_value(value).unwrap();
    assert!(loaded.pillars.is_empty());
    assert!(loaded.composite_z.is_none());
    assert!(loaded.signals.is_empty());
    assert_eq!(loaded.horizon_trading_days(), 252);
}

#[test]
fn protocol_failures_explain_the_local_rating_is_kept() {
    let mut report = ResearchReport::new(&context(), RunStatus::Partial);
    report
        .warnings
        .push("research protocol error: invalid JSON".to_string());
    let reason = report.status_reason().expect("reason");
    assert!(reason.contains("not valid JSON"));
    assert!(reason.contains("local evidence"));
}

#[test]
fn partial_reason_prefers_citation_and_budget_failures() {
    let mut report = ResearchReport::new(&context(), RunStatus::Partial);
    report.warnings = vec![
        "Coverage excludes full financial statements".to_string(),
        "search query budget exhausted; finalize with the evidence already collected".to_string(),
        "Model cited unknown evidence ID web:8b8e76d52cf12cb".to_string(),
    ];
    let reason = report.status_reason().expect("reason");
    assert!(reason.contains("unknown evidence ID"));
    assert!(reason.contains("repair the narrative"));

    report
        .warnings
        .retain(|warning| !warning.contains("unknown evidence"));
    let reason = report.status_reason().expect("reason");
    assert!(reason.contains("search query budget exhausted"));
}

#[test]
fn repair_corrects_a_near_match_citation() {
    let mut report = ResearchReport::new(&context(), RunStatus::Partial);
    report.score = Some(60);
    report.evidence = vec![Evidence::new(
        "web:8b8e76d52cf12bcb",
        EvidenceKind::WebSearch,
        "source",
        "title",
        "summary",
    )];
    report.model_output = r#"{"summary":"thesis [web:8b8e76d52cf12cb]","bull_case":"bull [web:8b8e76d52cf12cb]","bear_case":"bear [web:8b8e76d52cf12bcb]","evidence_ids":["web:8b8e76d52cf12cb"]}"#.to_string();
    assert!(report.repair_thesis_from_output());
    assert_eq!(report.status, RunStatus::Completed);
    assert!(report.summary.contains("web:8b8e76d52cf12bcb"));
    assert!(!report
        .warnings
        .iter()
        .any(|warning| warning.contains("unknown evidence")));
}

#[test]
fn repair_does_not_promote_an_invalid_citation() {
    let mut report = ResearchReport::new(&context(), RunStatus::Partial);
    report.score = Some(60);
    report.evidence = vec![Evidence::new(
        "evidence-1",
        EvidenceKind::MarketData,
        "source",
        "title",
        "summary",
    )];
    report.model_output = r#"{"summary":"thesis [web:deadbeefdeadbeef]","bull_case":"bull [web:deadbeefdeadbeef]","bear_case":"bear [web:deadbeefdeadbeef]","evidence_ids":["web:deadbeefdeadbeef"]}"#.to_string();
    assert!(report.repair_thesis_from_output());
    assert_eq!(report.status, RunStatus::Partial);
    assert!(report
        .warnings
        .iter()
        .any(|warning| warning.contains("citation warnings")));
}

#[test]
fn repair_promotes_a_partial_report_from_saved_output() {
    let mut report = ResearchReport::new(&context(), RunStatus::Partial);
    report.score = Some(20);
    report.evidence = vec![Evidence::new(
        "evidence-1",
        EvidenceKind::MarketData,
        "source",
        "title",
        "summary",
    )];
    report.model_output = r#"{"summary":"thesis [evidence-1]","bull_case":"bull [evidence-1]","bear_case":"bear [evidence-1]","catalysts":"one [evidence-1]","risks":"a [evidence-1]", "b [evidence-1]","evidence_ids":["evidence-1"]}"#.to_string();
    report
        .warnings
        .push("research protocol error: invalid JSON".to_string());
    assert!(report.repair_thesis_from_output());
    assert_eq!(report.status, RunStatus::Completed);
    assert_eq!(report.risks.len(), 2);
    assert!(report
        .warnings
        .iter()
        .any(|warning| warning.contains("repaired from saved")));
}

#[test]
fn expected_return_rating_uses_wider_absolute_bands() {
    assert_eq!(Rating::from_expected_return(Some(0.25)), Rating::StrongBuy);
    assert_eq!(Rating::from_expected_return(Some(0.10)), Rating::Buy);
    assert_eq!(Rating::from_expected_return(Some(0.09)), Rating::Neutral);
    assert_eq!(Rating::from_expected_return(Some(-0.10)), Rating::Sell);
    assert_eq!(
        Rating::from_expected_return(Some(-0.25)),
        Rating::StrongSell
    );
    assert_eq!(Rating::from_expected_return(None), Rating::InsufficientData);
}
