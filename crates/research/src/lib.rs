//! Stock research workflows, evidence, scoring, and local run history.

mod error;
mod events;
mod fixture;
mod market;
mod model;
mod price_model;
mod prompt;
mod scoring;
mod store;
mod thesis;
mod web;
mod workflow;

pub use error::{ResearchError, Result};
pub use events::ResearchEventSink;
pub(crate) use events::{EventRecorder, EvidenceCollector};
pub use fixture::{
    fixture_request, fixture_service, FixtureLlmProvider, FixtureMarketData, FixtureWeb,
    FIXTURE_MODEL, FIXTURE_SOURCE_URL,
};
pub use market::{FinnhubMarketData, MarketDataProvider};
pub use model::{
    symbol_is_valid, EarningsObservation, Evidence, EvidenceKind, FactorScore, MarketSnapshot,
    Rating, RecommendationSummary, ResearchEvent, ResearchReport, ResearchRequest, RunContext,
    RunRecord, RunStatus, RunSummary, MAX_RESEARCH_DURATION, RESEARCH_SCHEMA_VERSION,
    SCORING_VERSION,
};
pub use price_model::{
    PriceInput, PriceModel, PriceModelUnavailable, PriceTarget, MAX_HORIZON_DAYS,
    PRICE_MODEL_VERSION,
};
pub use prompt::{build_messages, RESPONSE_SCHEMA};
pub use scoring::{
    factors_for_snapshot, score_factors, ScoreBreakdown, ScoringPolicy, ANALYST_FACTOR,
    EARNINGS_FACTOR,
};
pub use store::{PrunePolicy, PruneReport, RunStore, StorageStats, SymbolActivity};
pub use thesis::{parse_thesis, ModelThesis, ThesisReview};
pub use web::{
    evidence_id, web_tool_registry, BraveSearch, CuratedSources, HttpSourceReader, ReadSourceTool,
    ReadToolOutput, SearchEvidence, SearchResult, SearchToolOutput, SourceDocument, SourcePolicy,
    SourceReader, UnavailableWeb, WebSearchProvider, WebSearchTool, DEFAULT_MAX_SOURCE_BYTES,
    DEFAULT_MAX_SOURCE_CHARS,
};
pub use workflow::ResearchService;
