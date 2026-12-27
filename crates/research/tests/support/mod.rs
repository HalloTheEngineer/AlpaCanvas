//! Deterministic providers shared by the research integration tests.
//!
//! This harness never ships with the app: the product only runs against the
//! configured language model and Finnhub.

//! Deterministic offline fixtures. These are never real market evidence.

use alpa_llm::{LlmProvider, LlmRequest, LlmResponse, MockProvider, ModelInfo, Role, ToolCall};
use alpa_research::{
    EarningsObservation, Evidence, EvidenceKind, MarketDataProvider, MarketSnapshot,
    RecommendationSummary, ResearchRequest, ResearchService, Result, RunStore, ScoringPolicy,
    SearchResult, SourceDocument, SourcePolicy, SourceReader, WebSearchProvider, ANALYST_FACTOR,
    EARNINGS_FACTOR,
};
use async_trait::async_trait;
use serde_json::json;
use std::{collections::BTreeMap, sync::Arc, time::Duration};
use tokio_util::sync::CancellationToken;

pub const FIXTURE_MODEL: &str = "fixture-model";
pub const FIXTURE_SOURCE_URL: &str = "https://example.test/research";

#[derive(Clone, Debug, Default)]
pub struct FixtureMarketData {
    delay: Duration,
}

impl FixtureMarketData {
    pub fn with_delay(delay: Duration) -> Self {
        Self { delay }
    }

    pub fn snapshot_for(symbol: &str) -> MarketSnapshot {
        let symbol = symbol.trim().to_ascii_uppercase();
        let mut snapshot = MarketSnapshot::empty(&symbol);
        snapshot.name = Some(format!("{symbol} Fixture Inc."));
        // Invented, deterministic price so the offline flow can exercise the
        // same price-model layout as a cloud run.
        snapshot.price = Some(100.0);
        snapshot.price_at = Some(chrono::Utc::now());
        snapshot.metrics = BTreeMap::from([
            ("13WeekPriceReturnDaily".to_string(), 8.0),
            ("26WeekPriceReturnDaily".to_string(), 12.0),
            ("52WeekPriceReturnDaily".to_string(), 18.0),
            ("monthToDatePriceReturnDaily".to_string(), 2.0),
            ("52WeekHigh".to_string(), 120.0),
            ("peTTM".to_string(), 25.0),
            ("pb".to_string(), 5.0),
            ("psTTM".to_string(), 6.0),
            ("evEbitdaTTM".to_string(), 15.0),
            ("pfcfShareTTM".to_string(), 28.0),
            ("grossMarginTTM".to_string(), 45.0),
            ("operatingMarginTTM".to_string(), 20.0),
            ("netProfitMarginTTM".to_string(), 18.0),
            ("roeTTM".to_string(), 22.0),
            ("roaTTM".to_string(), 10.0),
            ("currentRatioQuarterly".to_string(), 2.0),
            ("totalDebt/totalEquityQuarterly".to_string(), 0.8),
            ("revenueGrowthTTMYoy".to_string(), 12.0),
            ("revenueGrowthQuarterlyYoy".to_string(), 10.0),
            ("revenueGrowth3Y".to_string(), 14.0),
            ("revenueGrowth5Y".to_string(), 15.0),
            ("epsGrowthTTMYoy".to_string(), 16.0),
            ("epsGrowthQuarterlyYoy".to_string(), 14.0),
            ("epsGrowth3Y".to_string(), 13.0),
            ("epsGrowth5Y".to_string(), 12.0),
            ("3MonthADReturnStd".to_string(), 28.0),
        ]);
        snapshot.recommendation = Some(RecommendationSummary {
            strong_buy: 8,
            buy: 2,
            hold: 1,
            sell: 1,
            strong_sell: 0,
            score: Some(8.5 / 12.0),
        });
        snapshot.earnings = vec![
            EarningsObservation {
                period: "2026-09-30".to_string(),
                surprise_percent: Some(4.0),
            },
            EarningsObservation {
                period: "2026-06-30".to_string(),
                surprise_percent: Some(2.0),
            },
            EarningsObservation {
                period: "2026-03-31".to_string(),
                surprise_percent: Some(-1.0),
            },
            EarningsObservation {
                period: "2025-12-31".to_string(),
                surprise_percent: Some(3.0),
            },
        ];
        let mut profile = Evidence::new(
            "fixture:profile",
            EvidenceKind::MarketData,
            "Offline fixture",
            format!("{symbol} fictional company profile"),
            "Fictional profile for offline development only",
        );
        profile.metadata = json!({"factor": "profile", "fixture": true});
        let mut recommendation = Evidence::new(
            "fixture:recommendation",
            EvidenceKind::MarketData,
            "Offline fixture",
            "Fictional analyst recommendations",
            "8 strong buy, 2 buy, 1 hold, 1 sell, 0 strong sell; invented fixture data",
        );
        recommendation.metadata = json!({"factor": ANALYST_FACTOR, "fixture": true});
        let mut earnings = Evidence::new(
            "fixture:earnings",
            EvidenceKind::Earnings,
            "Offline fixture",
            "Fictional earnings surprises",
            "Average invented EPS surprise 2.00% across four quarters",
        );
        earnings.metadata = json!({"factor": EARNINGS_FACTOR, "fixture": true});
        let mut metrics = Evidence::new(
            "fixture:metrics",
            EvidenceKind::MarketData,
            "Offline fixture",
            "Fictional basic financial metrics",
            "Invented fundamentals used only to exercise deterministic pillars",
        );
        metrics.metadata = json!({"factor": "metrics", "fixture": true});
        let mut news = Evidence::new(
            "fixture:news",
            EvidenceKind::News,
            "Offline fixture",
            "Fictional product cycle",
            "Invented headline used only to exercise the research UI",
        );
        news.metadata = json!({"factor": "news", "fixture": true});
        snapshot.evidence = vec![profile, recommendation, earnings, metrics, news];
        snapshot.insiders = Some(alpa_research::InsiderBalance {
            buys: 4,
            sells: 2,
            bought_shares: 12_000.0,
            sold_shares: 5_000.0,
        });
        snapshot.warnings = vec![
            "Offline fixture data only — not real market evidence or investment advice".to_string(),
        ];
        snapshot
    }
}

#[async_trait]
impl MarketDataProvider for FixtureMarketData {
    fn name(&self) -> &str {
        "offline-fixture"
    }

    async fn snapshot(
        &self,
        symbol: &str,
        _horizon_days: u32,
        cancel: CancellationToken,
    ) -> Result<MarketSnapshot> {
        if !self.delay.is_zero() {
            tokio::select! {
                _ = cancel.cancelled() => return Err(alpa_research::ResearchError::Cancelled),
                _ = tokio::time::sleep(self.delay) => {},
            }
        }
        if cancel.is_cancelled() {
            return Err(alpa_research::ResearchError::Cancelled);
        }
        Ok(Self::snapshot_for(symbol))
    }
}

#[derive(Clone, Debug, Default)]
pub struct FixtureWeb;

#[async_trait]
impl WebSearchProvider for FixtureWeb {
    async fn search(&self, _query: &str, cancel: CancellationToken) -> Result<Vec<SearchResult>> {
        if cancel.is_cancelled() {
            return Err(alpa_research::ResearchError::Cancelled);
        }
        Ok(vec![SearchResult {
            title: "Fictional primary research".to_string(),
            url: FIXTURE_SOURCE_URL.to_string(),
            snippet: "Offline fixture source; invented evidence for development only".to_string(),
            source: Some("Offline fixture".to_string()),
            published_at: None,
        }])
    }
}

#[async_trait]
impl SourceReader for FixtureWeb {
    async fn read(&self, url: &str, cancel: CancellationToken) -> Result<SourceDocument> {
        if cancel.is_cancelled() {
            return Err(alpa_research::ResearchError::Cancelled);
        }
        if url != FIXTURE_SOURCE_URL {
            return Err(alpa_research::ResearchError::Web(
                "fixture reader only serves its documented fixture URL".to_string(),
            ));
        }
        Ok(SourceDocument {
            title: "Fictional issuer research".to_string(),
            url: FIXTURE_SOURCE_URL.to_string(),
            source: "Offline fixture".to_string(),
            content: "This fictional disclosure exists only to test evidence collection and citation handling. It is not a real filing or real investment research.".to_string(),
            published_at: None,
            warnings: vec!["Offline fixture content".to_string()],
        })
    }
}

#[derive(Debug, Default)]
pub struct FixtureLlmProvider;

#[async_trait]
impl LlmProvider for FixtureLlmProvider {
    fn name(&self) -> &str {
        "offline-fixture"
    }

    async fn complete(
        &self,
        request: LlmRequest,
        cancel: CancellationToken,
    ) -> alpa_llm::Result<LlmResponse> {
        if cancel.is_cancelled() {
            return Err(alpa_llm::LlmError::Cancelled);
        }
        let tool_messages = request
            .messages
            .iter()
            .filter(|message| message.role == Role::Tool)
            .count();
        let mut response = match tool_messages {
            0 => MockProvider::response(""),
            1 => MockProvider::response(""),
            _ => MockProvider::response(fixture_thesis()),
        };
        match tool_messages {
            0 => {
                response.tool_calls = vec![ToolCall::new(
                    "fixture-search",
                    "web_search",
                    json!({"query": "fictional primary research"}),
                )];
                response.finish_reason = Some("tool_calls".to_string());
            }
            1 => {
                response.tool_calls = vec![ToolCall::new(
                    "fixture-read",
                    "read_source",
                    json!({"url": FIXTURE_SOURCE_URL}),
                )];
                response.finish_reason = Some("tool_calls".to_string());
            }
            _ => response.finish_reason = Some("stop".to_string()),
        }
        Ok(response)
    }

    async fn list_models(&self, _cancel: CancellationToken) -> alpa_llm::Result<Vec<ModelInfo>> {
        Ok(vec![ModelInfo {
            id: FIXTURE_MODEL.to_string(),
            owned_by: Some("offline-fixture".to_string()),
        }])
    }
}

pub fn fixture_service(store: RunStore) -> Result<ResearchService> {
    let sources = alpa_research::CuratedSources::new(vec![SourcePolicy::new(
        "example.test",
        "Offline fixture",
    )?])?;
    let web = Arc::new(FixtureWeb);
    let search: Arc<dyn WebSearchProvider> = web.clone();
    let reader: Arc<dyn SourceReader> = web;
    ResearchService::new(
        Arc::new(FixtureLlmProvider),
        Arc::new(FixtureMarketData::default()),
        search,
        reader,
        sources,
        store,
        ScoringPolicy::default(),
    )
}

pub fn fixture_request(symbol: &str) -> ResearchRequest {
    ResearchRequest::new(symbol, FIXTURE_MODEL)
}

fn fixture_thesis() -> String {
    let web_id = alpa_research::evidence_id(FIXTURE_SOURCE_URL);
    json!({
        "summary": "Fictional balanced thesis [fixture:recommendation] with fixture earnings evidence [fixture:earnings].",
        "bull_case": format!("Invented upside scenario [{web_id}]."),
        "bear_case": "Invented downside scenario [fixture:earnings].",
        "catalysts": [format!("Fictional product cycle [{web_id}]")],
        "risks": ["Fictional execution risk [fixture:recommendation]"],
        "evidence_ids": ["fixture:recommendation", "fixture:earnings", web_id],
        "signals": [
            {
                "pillar": "llm_event",
                "score_raw": 0.8,
                "confidence": 0.7,
                "horizon_trading_days": 63,
                "event_flags": ["product_cycle"],
                "evidence": ["fixture:news"]
            },
            {
                "pillar": "llm_moat",
                "score_raw": 0.6,
                "confidence": 0.6,
                "evidence": [web_id]
            }
        ],
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_score_inputs_are_deterministic() {
        let first = FixtureMarketData::snapshot_for("aapl");
        let second = FixtureMarketData::snapshot_for("AAPL");
        assert_eq!(first.recommendation, second.recommendation);
        assert_eq!(first.earnings, second.earnings);
        let evaluation = alpa_research::evaluate(&first, &[], &ScoringPolicy::default(), 63);
        assert_eq!(evaluation.pillars.len(), 7);
        assert_eq!(evaluation.breakdown.coverage, 0.70);
        assert!(evaluation.composite_z.is_some());
        assert!(evaluation.breakdown.score.is_some());
    }
}
