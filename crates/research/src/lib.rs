//! Stock research workflows, evidence, scoring, and local run history.

mod debate;
mod decision;
mod earnings;
mod error;
mod events;
mod factors;
mod forecast;
mod market;
mod model;
mod price_model;
mod prompt;
mod scoring;
mod store;
mod thesis;
mod valuation;
mod web;
mod workflow;

pub use debate::{DebateReview, DebateVerdict, DEBATE_SCHEMA};
pub use decision::{
    DecisionBrief, DecisionComparison, EarningsRead, EvidenceReadiness, FactorOutlook,
    ValuationRead,
};
pub use earnings::{
    CheckVerdict, EarningsAnnouncement, EarningsCheck, EarningsProvider, EarningsQuarter,
    EarningsReport, EpsBasis, ReportBasis, SourceCheck, WebullEarnings, EARNINGS_SOURCE,
};
pub use error::{ResearchError, Result};
pub use events::ResearchEventSink;
pub(crate) use events::{EventRecorder, EvidenceCollector};
pub use factors::{compute_pillars, metric_keys, pillar_evidence, PILLAR_NAMES};
pub use forecast::{
    calibrate, BenchmarkOutcome, CalibrationReport, ForecastOutcome, ForecastRecord,
    PolicyCalibration, RealizedObservation,
};
pub use market::{FinnhubMarketData, MarketDataProvider};
pub use model::{
    symbol_is_valid, trading_days_for_calendar, EarningsObservation, Evidence, EvidenceKind,
    FactorScore, InsiderBalance, LlmSignal, MarketSnapshot, PeerSnapshot, PillarMetric,
    PillarScore, Rating, RatingSource, RecommendationSummary, ResearchEvent, ResearchReport,
    ResearchRequest, RunContext, RunRecord, RunStatus, RunSummary, MAX_RESEARCH_DURATION,
    RESEARCH_SCHEMA_VERSION, SCORING_VERSION,
};
pub use price_model::{
    PriceInput, PriceModel, PriceModelUnavailable, PriceTarget, FALLBACK_VOLATILITY,
    MAX_HORIZON_DAYS, PRICE_MODEL_VERSION,
};
pub use prompt::{build_messages, RESPONSE_SCHEMA};
pub use scoring::{
    effective_ic, evaluate, Evaluation, IcPriors, PillarWeights, ScoreBreakdown, ScoringPolicy,
    ANALYST_FACTOR, EARNINGS_FACTOR, MAX_TRADING_DAYS, MIN_TRADING_DAYS,
};
pub use store::{PrunePolicy, PruneReport, RunStore, StorageStats, SymbolActivity};
pub use thesis::{parse_thesis, ModelThesis, ThesisReview};
pub use valuation::{
    compute as compute_fair_value, FairValue, FairValueInput, FairValueModel, FairValueUnavailable,
    MacroRegime, MacroSnapshot, SecFredValuation, ValuationModel, ValuationProvider,
    ValuationScenario, FAIR_VALUE_VERSION,
};
pub use web::{
    evidence_id, web_tool_registry, BraveSearch, CuratedSources, HttpSourceReader, ReadSourceTool,
    ReadToolOutput, SearchEvidence, SearchResult, SearchToolOutput, SourceDocument, SourcePolicy,
    SourceReader, UnavailableWeb, WebSearchProvider, WebSearchTool, DEFAULT_MAX_SOURCE_BYTES,
    DEFAULT_MAX_SOURCE_CHARS,
};
pub use workflow::ResearchService;
