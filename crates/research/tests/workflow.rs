use alpa_llm::{LlmProvider, MockProvider};
use alpa_research::{
    CuratedSources, MarketDataProvider, MarketSnapshot, Rating, ResearchError, ResearchEvent,
    ResearchEventSink, ResearchService, Result, RunStatus, RunStore, ScoringPolicy, SourceReader,
    UnavailableWeb, WebSearchProvider,
};
use async_trait::async_trait;
use serde_json::json;
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use support::{fixture_request, fixture_service, FixtureMarketData};
use tokio_util::sync::CancellationToken;

mod support;

fn event_sink() -> (ResearchEventSink, Arc<Mutex<Vec<ResearchEvent>>>) {
    let events = Arc::new(Mutex::new(Vec::new()));
    let captured = events.clone();
    let sink: ResearchEventSink = Arc::new(move |event| {
        captured.lock().unwrap().push(event);
    });
    (sink, events)
}

fn service(
    provider: Arc<dyn LlmProvider>,
    market: Arc<dyn MarketDataProvider>,
    store: RunStore,
) -> ResearchService {
    let unavailable = Arc::new(UnavailableWeb::new("web disabled in test"));
    let search: Arc<dyn WebSearchProvider> = unavailable.clone();
    let reader: Arc<dyn SourceReader> = unavailable;
    ResearchService::new(
        provider,
        market,
        search,
        reader,
        CuratedSources::empty(),
        store,
        ScoringPolicy::default(),
    )
    .unwrap()
}

struct EmptyMarket;

#[async_trait]
impl MarketDataProvider for EmptyMarket {
    fn name(&self) -> &str {
        "empty-fixture"
    }

    async fn snapshot(
        &self,
        symbol: &str,
        _horizon_days: u32,
        _cancel: CancellationToken,
    ) -> Result<MarketSnapshot> {
        let mut snapshot = MarketSnapshot::empty(symbol);
        snapshot.warnings.push("No market data fixture".to_string());
        Ok(snapshot)
    }
}

#[tokio::test]
async fn offline_run_persists_live_events_history_and_multiple_runs() {
    let directory = tempfile::tempdir().unwrap();
    let store = RunStore::new(directory.path()).unwrap();
    let service = fixture_service(store.clone()).unwrap();
    let (sink, live_events) = event_sink();
    let first = service
        .run(fixture_request("AAPL"), CancellationToken::new(), sink)
        .await
        .unwrap();
    let report = first.report.as_ref().unwrap();
    assert_eq!(report.status, RunStatus::Completed);
    let score = report.score.expect("v2 score");
    assert_eq!(report.rating, Rating::from_score(Some(score)));
    assert_eq!(report.coverage, 1.0);
    assert_eq!(report.pillars.len(), 7);
    assert_eq!(report.signals.len(), 2);
    assert!(report.price_model.as_ref().unwrap().target().is_some());
    assert!(report.evidence.iter().any(|row| row.id.starts_with("web:")));
    assert!(first
        .events
        .iter()
        .any(|event| event.kind == "tool_requested"));
    assert!(first
        .events
        .iter()
        .any(|event| event.kind == "tool_completed"));
    assert_eq!(
        first.events.last().map(|event| event.kind.as_str()),
        Some("research_finished")
    );
    assert_eq!(first.history.len(), 7);
    assert_eq!(live_events.lock().unwrap().len(), first.events.len());

    let loaded = store.load_run("AAPL", &first.context.run_id).unwrap();
    assert_eq!(loaded.events.len(), first.events.len());
    assert_eq!(loaded.history.len(), first.history.len());
    assert_eq!(loaded.report.unwrap().score, Some(score));

    let (second_sink, _) = event_sink();
    let second = service
        .run(
            fixture_request("AAPL"),
            CancellationToken::new(),
            second_sink,
        )
        .await
        .unwrap();
    assert_ne!(first.context.run_id, second.context.run_id);
    assert_eq!(service.list_runs("AAPL").unwrap().len(), 2);
}

#[tokio::test]
async fn deadline_saves_a_reloadable_timed_out_report() {
    let directory = tempfile::tempdir().unwrap();
    let store = RunStore::new(directory.path()).unwrap();
    let service = service(
        Arc::new(MockProvider::new("unused")),
        Arc::new(FixtureMarketData::with_delay(Duration::from_secs(5))),
        store.clone(),
    );
    let mut request = fixture_request("AAPL");
    request.max_duration = Duration::from_millis(40);
    let (sink, _) = event_sink();
    let record = service
        .run(request, CancellationToken::new(), sink)
        .await
        .unwrap();
    assert_eq!(record.report.as_ref().unwrap().status, RunStatus::TimedOut);
    let loaded = store.load_run("AAPL", &record.context.run_id).unwrap();
    assert_eq!(loaded.report.unwrap().status, RunStatus::TimedOut);
    assert_eq!(loaded.events.last().unwrap().kind, "research_finished");
}

#[tokio::test]
async fn cancellation_saves_a_cancelled_report() {
    let directory = tempfile::tempdir().unwrap();
    let store = RunStore::new(directory.path()).unwrap();
    let service = service(
        Arc::new(MockProvider::new("unused")),
        Arc::new(FixtureMarketData::default()),
        store.clone(),
    );
    let cancel = CancellationToken::new();
    cancel.cancel();
    let (sink, _) = event_sink();
    let record = service
        .run(fixture_request("AAPL"), cancel, sink)
        .await
        .unwrap();
    assert_eq!(record.report.as_ref().unwrap().status, RunStatus::Cancelled);
    assert_eq!(
        store
            .load_run("AAPL", &record.context.run_id)
            .unwrap()
            .report
            .unwrap()
            .status,
        RunStatus::Cancelled
    );
}

#[tokio::test]
async fn missing_coverage_produces_insufficient_data_not_a_guess() {
    let directory = tempfile::tempdir().unwrap();
    let store = RunStore::new(directory.path()).unwrap();
    let provider = Arc::new(MockProvider::new("mock"));
    provider.push_response(MockProvider::response(
        json!({"summary": "Insufficient public data"}).to_string(),
    ));
    let service = service(provider, Arc::new(EmptyMarket), store);
    let (sink, _) = event_sink();
    let record = service
        .run(fixture_request("AAPL"), CancellationToken::new(), sink)
        .await
        .unwrap();
    let report = record.report.unwrap();
    assert_eq!(report.status, RunStatus::Completed);
    assert_eq!(report.score, None);
    assert_eq!(report.rating, Rating::InsufficientData);
    assert!(report
        .warnings
        .iter()
        .any(|warning| warning.contains("Insufficient data")));
}

#[tokio::test]
async fn unknown_model_citations_mark_the_report_incomplete() {
    let directory = tempfile::tempdir().unwrap();
    let store = RunStore::new(directory.path()).unwrap();
    let provider = Arc::new(MockProvider::new("mock"));
    provider.push_response(MockProvider::response(
        json!({
            "summary": "Unsupported thesis [unknown]",
            "bull_case": "Unsupported upside [unknown]",
            "bear_case": "Unsupported downside [unknown]",
            "evidence_ids": ["unknown"]
        })
        .to_string(),
    ));
    let service = service(provider, Arc::new(FixtureMarketData::default()), store);
    let (sink, _) = event_sink();
    let record = service
        .run(fixture_request("AAPL"), CancellationToken::new(), sink)
        .await
        .unwrap();
    let report = record.report.unwrap();
    assert_eq!(report.status, RunStatus::Partial);
    assert!(report.score.is_some());
    assert!(report
        .warnings
        .iter()
        .any(|warning| warning.contains("unknown evidence ID")));
}

#[tokio::test]
async fn invalid_requests_do_not_create_run_directories() {
    let directory = tempfile::tempdir().unwrap();
    let store = RunStore::new(directory.path()).unwrap();
    let service = fixture_service(store.clone()).unwrap();
    for symbol in ["../secret", ".", ".."] {
        let (sink, _) = event_sink();
        let error = service
            .run(fixture_request(symbol), CancellationToken::new(), sink)
            .await
            .unwrap_err();
        assert!(matches!(error, ResearchError::Config(_)));
    }
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
}
