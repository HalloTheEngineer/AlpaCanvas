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
fn a_saved_report_cannot_show_an_unconfirmed_eps_surprise() {
    let mut report = ResearchReport::new(&context(), RunStatus::Completed);
    let quarter = crate::EarningsQuarter {
        fiscal_year: 2026,
        fiscal_quarter: 3,
        release_date: "2026-11-05".parse().unwrap(),
        release_at: None,
        actual_eps: Some(0.07),
        estimated_eps: Some(0.01),
        actual_revenue: Some(269.875e6),
        estimated_revenue: Some(266.46175e6),
        estimate_date: None,
        upcoming: false,
        surprise_eps: Some(6.0),
        surprise_revenue: Some(0.0128),
        eps_basis: crate::EpsBasis::Unconfirmed,
    };
    report.earnings = Some(crate::EarningsReport {
        source: "Webull guest earnings calendar".to_string(),
        as_of: Utc::now(),
        fetched_at: None,
        symbol: "AAPL".to_string(),
        next: None,
        recent: vec![quarter],
        warnings: Vec::new(),
        checks: Vec::new(),
    });
    report.sanitize_earnings();
    let value = serde_json::to_value(&report).unwrap();
    let saved = &value["earnings"]["recent"][0];
    // The percentage is withheld; the figures and label are still there.
    assert!(saved["surprise_eps"].is_null(), "{saved}");
    assert_eq!(saved["actual_eps"], 0.07);
    assert_eq!(saved["fiscal_quarter"], 3);
    // A revenue surprise on comparable dollar figures is kept.
    assert!(saved["surprise_revenue"].is_number(), "{saved}");
}

fn legacy_brief(last_surprise: f64, checked: bool) -> serde_json::Value {
    serde_json::json!({
        "valuation": "unavailable",
        "fair_value_gap": null,
        "outlook": "unavailable",
        "horizon_trading_days": 63,
        "readiness": "insufficient_evidence",
        "quote_at": null,
        "financial_period_end": null,
        "financial_filed": null,
        "reasons": [],
        "next_check": null,
        "earnings": {
            "source": "Webull guest earnings calendar",
            "as_of": null,
            "last_label": "FY2026 Q3",
            "last_eps": 0.07,
            "last_surprise": last_surprise,
            "surprise_checked": checked,
        }
    })
}

#[test]
fn a_read_report_cannot_expose_an_unchecked_brief_percentage() {
    let mut report = ResearchReport::new(&context(), RunStatus::Completed);
    report.decision = Some(serde_json::from_value(legacy_brief(6.0, false)).unwrap());
    report.sanitize_earnings();
    let value = serde_json::to_value(&report).unwrap();
    let earnings = &value["decision"]["earnings"];
    // The CLI prints exactly this value after sanitizing.
    assert!(earnings.get("last_surprise").is_none(), "{earnings}");
    assert!(earnings["last_surprise_note"]
        .as_str()
        .unwrap()
        .contains("predates the basis check"));
    assert_eq!(earnings["last_eps"], 0.07);
}

#[test]
fn a_checked_brief_percentage_survives_the_read() {
    let mut report = ResearchReport::new(&context(), RunStatus::Completed);
    report.decision = Some(serde_json::from_value(legacy_brief(0.06, true)).unwrap());
    report.sanitize_earnings();
    let value = serde_json::to_value(&report).unwrap();
    assert_eq!(value["decision"]["earnings"]["last_surprise"], 0.06);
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
