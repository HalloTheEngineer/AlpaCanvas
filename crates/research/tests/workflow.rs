use alpa_llm::{LlmProvider, MockProvider};
use alpa_research::{
    CuratedSources, EarningsProvider, EarningsReport, MarketDataProvider, MarketSnapshot, Rating,
    RatingSource, ResearchError, ResearchEvent, ResearchEventSink, ResearchService, Result,
    RunStatus, RunStore, ScoringPolicy, SourceReader, UnavailableWeb, ValuationProvider,
    WebSearchProvider,
};
use async_trait::async_trait;
use serde_json::json;
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use support::{fixture_request, fixture_service, FixtureMarketData};

struct FakeValuation;

#[async_trait]
impl ValuationProvider for FakeValuation {
    async fn annual(
        &self,
        symbol: &str,
        _as_of: chrono::DateTime<chrono::Utc>,
    ) -> alpa_sec::Result<alpa_sec::AnnualFundamentals> {
        let years = (0..5)
            .map(|index| {
                let revenue = 800.0 * 1.10_f64.powi(index);
                alpa_sec::AnnualYear {
                    fiscal_year: 2021 + index,
                    revenue: Some(revenue),
                    net_income: Some(revenue * 0.10),
                    operating_income: Some(revenue * 0.15),
                    pretax_income: Some(revenue * 0.126_58),
                    tax_expense: Some(revenue * 0.026_58),
                    depreciation_amortization: Some(revenue * 0.03),
                    capex: Some(revenue * 0.04),
                    operating_cash_flow: Some(revenue * 0.13),
                    equity: Some(400.0 + index as f64 * 50.0),
                    assets: Some(900.0 + index as f64 * 50.0),
                    cash: Some(100.0),
                    debt: Some(200.0),
                    shares: Some(100.0),
                    dividends: Some(revenue * 0.02),
                    ..alpa_sec::AnnualYear::default()
                }
            })
            .collect();
        Ok(alpa_sec::AnnualFundamentals {
            symbol: symbol.to_string(),
            cik: 1,
            entity_name: "Fake Valuation Inc.".to_string(),
            years,
            quarters: Vec::new(),
            balance: None,
            ttm: None,
            warnings: Vec::new(),
        })
    }

    async fn macro_data(&self, _as_of: chrono::DateTime<chrono::Utc>) -> alpa_fred::MacroData {
        alpa_fred::MacroData {
            risk_free: Some(0.04),
            breakeven_inflation: Some(0.025),
            credit_spread: Some(0.015),
            cpi_yoy: Some(0.03),
            gdp_growth: Some(0.02),
            unemployment: Some(0.04),
            vix: Some(18.0),
            ..alpa_fred::MacroData::default()
        }
    }
}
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
    let brief = second.report.unwrap().decision_brief();
    assert_eq!(brief.previous.unwrap().run_id, first.context.run_id);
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

#[tokio::test]
async fn decision_keeps_valuation_and_factor_outlook_separate() {
    let directory = tempfile::tempdir().unwrap();
    let store = RunStore::new(directory.path()).unwrap();
    let service = fixture_service(store.clone())
        .unwrap()
        .with_valuation(Arc::new(FakeValuation));
    let (sink, _) = event_sink();
    let record = service
        .run(fixture_request("AAPL"), CancellationToken::new(), sink)
        .await
        .unwrap();
    let report = record.report.unwrap();
    assert_eq!(report.rating_source, RatingSource::Relative);
    assert_eq!(report.rating, Rating::from_score(report.score));
    let brief = report.decision_brief();
    assert!(brief.fair_value_gap.is_some());
    assert_eq!(
        brief.outlook,
        alpa_research::FactorOutlook::from_score(report.score)
    );
    assert!(report.evidence.iter().any(|item| item.id == "sec:annual"));
    assert!(report
        .evidence
        .iter()
        .any(|item| item.id == "valuation:local"));
    assert!(store
        .root()
        .join("AAPL")
        .join(&report.run_id)
        .join("valuation-inputs.json")
        .exists());
    let fair_value = report
        .fair_value
        .as_ref()
        .and_then(|model| model.available())
        .expect("fair value");
    assert!(fair_value.base > 0.0);
    assert!(!fair_value.models.is_empty());
}

#[tokio::test]
async fn an_empty_red_team_response_is_retried_and_reported() {
    let directory = tempfile::tempdir().unwrap();
    let store = RunStore::new(directory.path()).unwrap();
    let service = fixture_service(store).unwrap().with_debate(true);
    let (sink, _) = event_sink();
    let record = service
        .run(fixture_request("AAPL"), CancellationToken::new(), sink)
        .await
        .unwrap();
    let report = record.report.unwrap();
    assert!(report.debate.is_none());
    assert!(report
        .warnings
        .iter()
        .any(|warning| warning.contains("Red-team review skipped")));
    let events = record
        .events
        .iter()
        .filter(|event| event.kind == "debate_completed")
        .collect::<Vec<_>>();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].data["status"], "skipped");
    assert!(events[0].data["reason"].as_str().unwrap().contains("empty"));
}

struct FakeEarnings;

#[async_trait]
impl EarningsProvider for FakeEarnings {
    async fn earnings(
        &self,
        symbol: &str,
        as_of: chrono::DateTime<chrono::Utc>,
    ) -> Result<EarningsReport> {
        use alpa_webull::EarningsEvent;
        let date = |value: &str| chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").unwrap();
        Ok(EarningsReport::from_events(
            symbol,
            as_of,
            vec![
                EarningsEvent {
                    symbol: symbol.to_string(),
                    fiscal_year: 2026,
                    fiscal_quarter: 3,
                    release_date: date("2026-11-05"),
                    release_at: None,
                    actual_eps: Some(0.07),
                    estimated_eps: Some(0.01),
                    actual_revenue: Some(269_875_000.0),
                    estimated_revenue: Some(266_461_750.0),
                    estimate_date: Some(date("2026-11-05")),
                    upcoming: false,
                    time_period: Some(1),
                },
                EarningsEvent {
                    symbol: symbol.to_string(),
                    fiscal_year: 2026,
                    fiscal_quarter: 4,
                    release_date: date("2027-02-24"),
                    release_at: None,
                    actual_eps: None,
                    estimated_eps: Some(0.39),
                    actual_revenue: None,
                    estimated_revenue: Some(399_880_670.0),
                    estimate_date: Some(date("2026-12-11")),
                    upcoming: true,
                    time_period: Some(1),
                },
            ],
        ))
    }
}

#[tokio::test]
async fn earnings_evidence_is_attached_without_changing_the_score() {
    let directory = tempfile::tempdir().unwrap();
    let store = RunStore::new(directory.path()).unwrap();
    let service = fixture_service(store)
        .unwrap()
        .with_earnings(Arc::new(FakeEarnings));
    let (sink, _) = event_sink();
    let record = service
        .run(fixture_request("AAPL"), CancellationToken::new(), sink)
        .await
        .unwrap();
    let report = record.report.unwrap();
    let earnings = report.earnings.as_ref().expect("earnings calendar");
    assert_eq!(earnings.next.as_ref().unwrap().label(), "FY2026 Q4");
    assert_eq!(earnings.recent[0].label(), "FY2026 Q3");
    assert!(report
        .evidence
        .iter()
        .any(|item| item.id == "webull:earnings:2026Q4:upcoming"));
    assert!(report
        .evidence
        .iter()
        .any(|item| item.id == "webull:earnings:2026Q3"));
    assert_eq!(report.rating_source, RatingSource::Relative);
    let brief = report.decision_brief();
    assert!(brief
        .next_check
        .as_deref()
        .is_some_and(|check| check.contains("2027-02-24")));
    assert!(brief.earnings.is_some());
}
