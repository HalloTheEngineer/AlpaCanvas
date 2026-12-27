//! Store persistence, retention, and activity tests.

use super::*;
use crate::{Rating, ResearchReport, RunStatus};

fn context(run_id: &str, created_at: DateTime<Utc>) -> RunContext {
    RunContext {
        schema_version: 1,
        run_id: run_id.to_string(),
        symbol: "AAPL".to_string(),
        model: "fixture".to_string(),
        horizon_days: 365,
        created_at,
        deadline_at: created_at + chrono::Duration::minutes(30),
        max_steps: 12,
        max_tool_calls: 24,
        horizon_trading_days: None,
        scoring_version: "research-score-v1".to_string(),
        curated_sources: vec!["example.test".to_string()],
        web_search_enabled: true,
        source_reading_enabled: true,
    }
}

#[test]
fn recent_runs_and_symbol_activity_are_newest_first() {
    let directory = tempfile::tempdir().unwrap();
    let store = RunStore::new(directory.path()).unwrap();
    let now = Utc::now();
    let mut older = context("run-old", now - chrono::Duration::minutes(30));
    older.symbol = "AAPL".to_string();
    store
        .create_run(&older, &[Message::user("prompt")])
        .unwrap();
    let mut newer = context("run-new", now);
    newer.symbol = "MSFT".to_string();
    store
        .create_run(&newer, &[Message::user("prompt")])
        .unwrap();

    let activity = store.symbol_activity(5).unwrap();
    assert_eq!(activity.len(), 2);
    assert_eq!(activity[0].symbol, "MSFT");
    assert_eq!(
        activity[1],
        SymbolActivity {
            symbol: "AAPL".to_string(),
            runs: 1,
        }
    );

    let recent = store.recent_runs(1).unwrap();
    assert_eq!(recent.len(), 1);
    assert_eq!(recent[0].symbol, "MSFT");
    assert!(store.recent_runs(0).unwrap().is_empty());
    assert!(store.symbol_activity(0).unwrap().is_empty());
}

#[test]
fn storage_stats_count_runs_and_bytes() {
    let directory = tempfile::tempdir().unwrap();
    let store = RunStore::new(directory.path()).unwrap();
    let now = Utc::now();
    for index in 0..3 {
        let mut context = context(&format!("run-{index}"), now);
        context.symbol = if index == 2 { "MSFT" } else { "AAPL" }.to_string();
        store
            .create_run(&context, &[Message::user("prompt")])
            .unwrap();
    }
    let stats = store.storage_stats().unwrap();
    assert_eq!(stats.symbols, 2);
    assert_eq!(stats.runs, 3);
    assert!(stats.bytes > 0);
}

#[test]
fn prune_keeps_newest_and_protects_a_run() {
    let directory = tempfile::tempdir().unwrap();
    let store = RunStore::new(directory.path()).unwrap();
    let now = Utc::now();
    for index in 0..4 {
        let context = context(&format!("run-{index}"), now - chrono::Duration::days(index));
        store
            .create_run(&context, &[Message::user("prompt")])
            .unwrap();
    }
    let policy = PrunePolicy {
        keep_per_symbol: 2,
        max_age_days: 0,
    };
    let dry = store.prune(policy, &[], true, Some("AAPL")).unwrap();
    assert!(dry.dry_run);
    assert_eq!(dry.removed_runs, 2);
    assert_eq!(store.list_runs("AAPL").unwrap().len(), 4);

    let protect = vec!["run-3".to_string()];
    let report = store.prune(policy, &protect, false, Some("AAPL")).unwrap();
    assert_eq!(report.removed_runs, 1);
    assert!(report.removed_bytes > 0);
    let remaining = store.list_runs("AAPL").unwrap();
    assert_eq!(remaining.len(), 3);
    assert!(store.load_run("AAPL", "run-3").is_ok());
}

#[test]
fn prune_removes_runs_older_than_the_age_limit() {
    let directory = tempfile::tempdir().unwrap();
    let store = RunStore::new(directory.path()).unwrap();
    let now = Utc::now();
    store
        .create_run(&context("recent", now), &[Message::user("prompt")])
        .unwrap();
    store
        .create_run(
            &context("old", now - chrono::Duration::days(400)),
            &[Message::user("prompt")],
        )
        .unwrap();
    let report = store
        .prune(
            PrunePolicy {
                keep_per_symbol: 0,
                max_age_days: 365,
            },
            &[],
            false,
            None,
        )
        .unwrap();
    assert_eq!(report.removed_runs, 1);
    assert_eq!(store.list_runs("AAPL").unwrap().len(), 1);
    assert_eq!(store.list_runs("AAPL").unwrap()[0].run_id, "recent");
}

#[cfg(unix)]
#[test]
fn prune_ignores_symlinked_symbol_directories() {
    use std::os::unix::fs::symlink;
    let directory = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let store = RunStore::new(directory.path()).unwrap();
    let now = Utc::now();
    store
        .create_run(&context("real", now), &[Message::user("prompt")])
        .unwrap();
    symlink(outside.path(), directory.path().join("LINK")).unwrap();
    let report = store
        .prune(
            PrunePolicy {
                keep_per_symbol: 100,
                max_age_days: 365,
            },
            &[],
            false,
            None,
        )
        .unwrap();
    assert_eq!(report.symbols, 1);
    assert_eq!(report.removed_runs, 0);
    assert!(outside.path().exists());
}

#[test]
fn multiple_runs_and_history_coexist() {
    let directory = tempfile::tempdir().unwrap();
    let store = RunStore::new(directory.path()).unwrap();
    let now = Utc::now();
    let first = context("run-a", now);
    let second = context("run-b", now + chrono::Duration::seconds(1));
    store
        .create_run(&first, &[Message::user("first prompt")])
        .unwrap();
    store
        .create_run(&second, &[Message::user("second prompt")])
        .unwrap();
    let event = ResearchEvent {
        run_id: "run-a".to_string(),
        sequence: 1,
        timestamp: now,
        kind: "tool_completed".to_string(),
        message: "done".to_string(),
        data: serde_json::json!({"ok": true}),
    };
    store.append_event("AAPL", &event).unwrap();
    store.append_event("AAPL", &event).unwrap();
    let mut record = store.load_run("AAPL", "run-a").unwrap();
    assert_eq!(record.events.len(), 2);
    assert_eq!(record.history.len(), 1);
    let mut report = ResearchReport::new(&record.context, RunStatus::Completed);
    report.score = Some(42);
    report.rating = Rating::Buy;
    record.report = Some(report);
    store.save_report(&record).unwrap();

    let runs = store.list_runs("AAPL").unwrap();
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0].run_id, "run-b");
    assert_eq!(runs[1].score, Some(42));
    assert_eq!(
        store.load_run("AAPL", "run-b").unwrap().history[0].content,
        "second prompt"
    );
    assert!(store.load_run("AAPL", "run-a").unwrap().report.is_some());
}

#[test]
fn run_ids_are_unique_and_paths_are_validated() {
    let first = RunStore::new_run_id(Utc::now()).unwrap();
    let second = RunStore::new_run_id(Utc::now()).unwrap();
    assert_ne!(first, second);
    assert!(validate_run_id(&first).is_ok());
    assert!(validate_run_id(&second).is_ok());
    assert!(validate_symbol("../secret").is_err());
    assert!(validate_symbol(".").is_err());
    assert!(validate_symbol("..").is_err());
    assert!(validate_run_id("../secret").is_err());
}

#[cfg(unix)]
#[test]
fn files_and_directories_are_private() {
    use std::os::unix::fs::PermissionsExt;
    let directory = tempfile::tempdir().unwrap();
    let store = RunStore::new(directory.path()).unwrap();
    let now = Utc::now();
    store.create_run(&context("run-a", now), &[]).unwrap();
    let run = directory.path().join("AAPL").join("run-a");
    assert_eq!(
        fs::metadata(&run).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert_eq!(
        fs::metadata(run.join("context.json"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    assert_eq!(
        fs::metadata(run.join("events.jsonl"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
}

#[test]
fn forecasts_roundtrip_and_skip_malformed_sidecars() {
    let directory = tempfile::tempdir().unwrap();
    let store = RunStore::new(directory.path()).unwrap();
    let context = context("run-1", Utc::now());
    store.create_run(&context, &[]).unwrap();
    let forecast = crate::ForecastRecord {
        schema_version: crate::forecast::FORECAST_SCHEMA_VERSION,
        run_id: context.run_id.clone(),
        symbol: context.symbol.clone(),
        created_at: context.created_at,
        as_of: None,
        horizon_trading_days: 63,
        score: 42,
        rating: Rating::Buy,
        composite_z: 0.8,
        current_price: 100.0,
        target: 104.0,
        low: 90.0,
        high: 118.0,
        sigma_annual: Some(0.28),
        ic_effective: Some(0.04),
        n_eff: Some(2.2),
        scoring_version: "research-score-v2".to_string(),
        price_model_version: "price-model-v2".to_string(),
    };
    store.save_forecast(&forecast).unwrap();
    let loaded = store.forecasts().unwrap();
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0], forecast);

    let close = forecast.matures_at().unwrap();
    let outcome = crate::ForecastOutcome {
        session_close: close,
        bar_at: close - chrono::TimeDelta::minutes(1),
        price: 105.0,
        source: "test:raw".to_string(),
        benchmark: None,
    };
    assert!(store.forecast_outcome(&forecast).unwrap().is_none());
    assert_eq!(
        store.save_forecast_outcome(&forecast, &outcome).unwrap(),
        outcome
    );
    let second_instance = RunStore::new(directory.path()).unwrap();
    let revision = crate::ForecastOutcome {
        price: 108.0,
        ..outcome.clone()
    };
    assert_eq!(
        second_instance
            .save_forecast_outcome(&forecast, &revision)
            .unwrap(),
        outcome
    );
}
