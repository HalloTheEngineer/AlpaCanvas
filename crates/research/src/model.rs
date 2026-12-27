use crate::Result;
use alpa_llm::{Message, ResponseMetrics, Usage};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, time::Duration};

pub const RESEARCH_SCHEMA_VERSION: u32 = 5;
pub const SCORING_VERSION: &str = "research-score-v2";
pub const MAX_RESEARCH_DURATION: Duration = Duration::from_secs(30 * 60);

/// Return whether a symbol is safe to use as one local directory component.
pub fn symbol_is_valid(symbol: &str) -> bool {
    !symbol.is_empty()
        && symbol.len() <= 32
        && symbol != "."
        && symbol != ".."
        && symbol
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

#[cfg(test)]
mod symbol_tests {
    use super::symbol_is_valid;

    #[test]
    fn symbols_are_single_safe_directory_components() {
        assert!(symbol_is_valid("AAPL"));
        assert!(symbol_is_valid("BRK.B"));
        assert!(symbol_is_valid("BRK-B"));
        assert!(!symbol_is_valid("."));
        assert!(!symbol_is_valid(".."));
        assert!(!symbol_is_valid("../AAPL"));
        assert!(!symbol_is_valid(" AAPL "));
        assert!(!symbol_is_valid(""));
    }
}

#[derive(Clone, Debug)]
pub struct ResearchRequest {
    pub symbol: String,
    pub model: String,
    pub horizon_days: u32,
    pub max_duration: Duration,
    pub max_steps: usize,
    pub max_tool_calls: usize,
    /// Forecaster horizon in trading days (5-252). When absent it is derived
    /// from `horizon_days` so existing callers keep working.
    pub horizon_trading_days: Option<u32>,
    /// Enables the web_search tool for this run when the service has one.
    pub web_search: bool,
}

impl ResearchRequest {
    pub fn new(symbol: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            symbol: symbol.into(),
            model: model.into(),
            horizon_days: 365,
            max_duration: MAX_RESEARCH_DURATION,
            max_steps: 12,
            max_tool_calls: 24,
            horizon_trading_days: None,
            web_search: true,
        }
    }

    pub fn validate(&self) -> Result<()> {
        let symbol = self.symbol.trim();
        if !symbol_is_valid(symbol) {
            return Err(crate::ResearchError::Config(
                "symbol must be 1-32 letters, digits, '.', '-' or '_'".to_string(),
            ));
        }
        if self.model.trim().is_empty() || self.model.trim().len() > 200 {
            return Err(crate::ResearchError::Config(
                "model must be 1-200 characters".to_string(),
            ));
        }
        if self.horizon_days == 0 {
            return Err(crate::ResearchError::Config(
                "research horizon must be positive".to_string(),
            ));
        }
        if let Some(days) = self.horizon_trading_days {
            if !(1..=252).contains(&days) {
                return Err(crate::ResearchError::Config(
                    "trading-day horizon must be between 1 and 252".to_string(),
                ));
            }
        }
        if self.max_duration.is_zero() || self.max_duration > MAX_RESEARCH_DURATION {
            return Err(crate::ResearchError::Config(
                "research duration must be between zero and 30 minutes".to_string(),
            ));
        }
        if self.max_steps == 0 || self.max_tool_calls == 0 {
            return Err(crate::ResearchError::Config(
                "step and tool-call limits must be positive".to_string(),
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RunContext {
    pub schema_version: u32,
    pub run_id: String,
    pub symbol: String,
    pub model: String,
    pub horizon_days: u32,
    pub created_at: DateTime<Utc>,
    pub deadline_at: DateTime<Utc>,
    pub max_steps: usize,
    pub max_tool_calls: usize,
    /// Forecast horizon in trading days. Absent in runs saved before v3.
    #[serde(default)]
    pub horizon_trading_days: Option<u32>,
    pub scoring_version: String,
    pub curated_sources: Vec<String>,
    #[serde(default)]
    pub web_search_enabled: bool,
    #[serde(default)]
    pub source_reading_enabled: bool,
}

impl RunContext {
    pub fn new(
        request: &ResearchRequest,
        run_id: String,
        now: DateTime<Utc>,
        sources: Vec<String>,
        web: bool,
    ) -> Self {
        let duration = chrono::Duration::from_std(request.max_duration)
            .unwrap_or_else(|_| chrono::Duration::minutes(30));
        Self {
            schema_version: RESEARCH_SCHEMA_VERSION,
            run_id,
            symbol: request.symbol.trim().to_ascii_uppercase(),
            model: request.model.clone(),
            horizon_days: request.horizon_days,
            created_at: now,
            deadline_at: now + duration,
            max_steps: request.max_steps,
            max_tool_calls: request.max_tool_calls,
            horizon_trading_days: Some(
                request
                    .horizon_trading_days
                    .unwrap_or_else(|| trading_days_for_calendar(request.horizon_days)),
            ),
            scoring_version: SCORING_VERSION.to_string(),
            curated_sources: sources,
            web_search_enabled: web,
            source_reading_enabled: web,
        }
    }

    /// Trading-day horizon used by this run.
    pub fn horizon_trading_days(&self) -> u32 {
        self.horizon_trading_days
            .unwrap_or_else(|| trading_days_for_calendar(self.horizon_days))
    }
}

/// Convert a calendar-day horizon to the equivalent trading-day horizon.
pub fn trading_days_for_calendar(days: u32) -> u32 {
    ((f64::from(days) * 252.0 / 365.0).round() as u32).clamp(1, 252)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    Running,
    Completed,
    Partial,
    TimedOut,
    Cancelled,
    Failed,
}

impl RunStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Running => "Running",
            Self::Completed => "Completed",
            Self::Partial => "Incomplete",
            Self::TimedOut => "Timed out",
            Self::Cancelled => "Cancelled",
            Self::Failed => "Failed",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rating {
    StrongBuy,
    Buy,
    Neutral,
    Sell,
    StrongSell,
    InsufficientData,
}

impl Rating {
    pub fn from_score(score: Option<i32>) -> Self {
        match score {
            Some(score) if score >= 60 => Self::StrongBuy,
            Some(score) if score >= 20 => Self::Buy,
            Some(score) if score <= -60 => Self::StrongSell,
            Some(score) if score <= -20 => Self::Sell,
            Some(_) => Self::Neutral,
            None => Self::InsufficientData,
        }
    }

    /// Expected total return from today's price to the base fair value.
    /// Thresholds are deliberately wider than the relative score bands.
    pub fn from_expected_return(value: Option<f64>) -> Self {
        match value.filter(|value| value.is_finite()) {
            Some(value) if value >= 0.25 => Self::StrongBuy,
            Some(value) if value >= 0.10 => Self::Buy,
            Some(value) if value <= -0.25 => Self::StrongSell,
            Some(value) if value <= -0.10 => Self::Sell,
            Some(_) => Self::Neutral,
            None => Self::InsufficientData,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::StrongBuy => "Strong Buy",
            Self::Buy => "Buy",
            Self::Neutral => "Neutral",
            Self::Sell => "Sell",
            Self::StrongSell => "Strong Sell",
            Self::InsufficientData => "Insufficient Data",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RatingSource {
    #[default]
    Relative,
    ExpectedReturn,
}

impl RatingSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::Relative => "Relative factor score",
            Self::ExpectedReturn => "Expected return to fair value",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceKind {
    MarketData,
    News,
    Earnings,
    Filing,
    WebSearch,
    ModelDerived,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Evidence {
    pub id: String,
    pub kind: EvidenceKind,
    pub source: String,
    pub title: String,
    pub url: Option<String>,
    pub published_at: Option<DateTime<Utc>>,
    pub retrieved_at: DateTime<Utc>,
    pub summary: String,
    #[serde(default)]
    pub metadata: Value,
}

impl Evidence {
    pub fn new(
        id: impl Into<String>,
        kind: EvidenceKind,
        source: impl Into<String>,
        title: impl Into<String>,
        summary: impl Into<String>,
    ) -> Self {
        Self {
            id: bounded(id.into(), 200),
            kind,
            source: bounded(source.into(), 200),
            title: bounded(title.into(), 500),
            url: None,
            published_at: None,
            retrieved_at: Utc::now(),
            summary: bounded(summary.into(), 2_000),
            metadata: Value::Null,
        }
    }
}

fn bounded(value: String, limit: usize) -> String {
    let mut chars = value.chars();
    let prefix = chars.by_ref().take(limit).collect::<String>();
    if chars.next().is_some() {
        format!("{prefix}…")
    } else {
        prefix
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RecommendationSummary {
    pub strong_buy: i64,
    pub buy: i64,
    pub hold: i64,
    pub sell: i64,
    pub strong_sell: i64,
    pub score: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EarningsObservation {
    pub period: String,
    pub surprise_percent: Option<f64>,
}

/// Cross-sectional peer data used to standardize the deterministic pillars.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PeerSnapshot {
    pub symbol: String,
    #[serde(default)]
    pub metrics: BTreeMap<String, f64>,
}

/// Aggregated open-market insider activity used by the structured pillar.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct InsiderBalance {
    pub buys: u32,
    pub sells: u32,
    #[serde(default)]
    pub bought_shares: f64,
    #[serde(default)]
    pub sold_shares: f64,
}

/// A structured, schema-validated signal returned by the language model.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LlmSignal {
    /// `llm_event` or `llm_moat`.
    pub pillar: String,
    /// Direction and strength, roughly a z-score in -3..3.
    pub score_raw: f64,
    /// Self-reported evidence strength in 0..1.
    pub confidence: f64,
    #[serde(default)]
    pub horizon_trading_days: Option<u32>,
    #[serde(default)]
    pub event_flags: Vec<String>,
    #[serde(default)]
    pub evidence: Vec<String>,
    #[serde(default)]
    pub source_doc_hash: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PillarMetric {
    pub key: String,
    pub label: String,
    pub raw: f64,
    /// Standardized value after orientation, winsorized to -3..3.
    pub z: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PillarScore {
    pub name: String,
    pub label: String,
    /// Horizon-weighted pillar z-score, absent when the pillar has no data.
    pub z: Option<f64>,
    /// 0..1 data completeness for this pillar.
    pub confidence: f64,
    /// Horizon weight assigned by the scoring policy.
    pub weight: f64,
    /// Contribution to the composite z before the tanh transform.
    pub contribution: f64,
    #[serde(default)]
    pub metrics: Vec<PillarMetric>,
    pub summary: String,
    #[serde(default)]
    pub evidence_ids: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MarketSnapshot {
    pub symbol: String,
    pub name: Option<String>,
    /// Latest traded price when the provider supplies one.
    #[serde(default)]
    pub price: Option<f64>,
    /// Provider timestamp for the latest price, when supplied.
    #[serde(default)]
    pub price_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub metrics: BTreeMap<String, f64>,
    /// Peer metric maps for cross-sectional standardization; best effort.
    #[serde(default)]
    pub peers: Vec<PeerSnapshot>,
    /// Open-market insider activity in the recent window.
    #[serde(default)]
    pub insiders: Option<InsiderBalance>,
    pub recommendation: Option<RecommendationSummary>,
    #[serde(default)]
    pub earnings: Vec<EarningsObservation>,
    /// Announced quarters from the Finnhub calendar, if a key is configured.
    #[serde(default)]
    pub announcements: Vec<crate::earnings::EarningsAnnouncement>,
    #[serde(default)]
    pub evidence: Vec<Evidence>,
    #[serde(default)]
    pub warnings: Vec<String>,
}

impl MarketSnapshot {
    pub fn empty(symbol: impl Into<String>) -> Self {
        Self {
            symbol: symbol.into(),
            ..Self::default()
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FactorScore {
    pub name: String,
    pub value: Option<f64>,
    pub weight: f64,
    pub confidence: f64,
    pub summary: String,
    #[serde(default)]
    pub evidence_ids: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ResearchReport {
    pub schema_version: u32,
    pub run_id: String,
    pub symbol: String,
    pub status: RunStatus,
    pub score: Option<i32>,
    pub rating: Rating,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<crate::DecisionBrief>,
    pub confidence: f64,
    pub coverage: f64,
    pub summary: String,
    pub bull_case: String,
    pub bear_case: String,
    #[serde(default)]
    pub catalysts: Vec<String>,
    #[serde(default)]
    pub risks: Vec<String>,
    /// Legacy per-pillar factor cards; kept so older reports stay readable.
    #[serde(default)]
    pub factors: Vec<FactorScore>,
    /// Deterministic v2 pillars with z-scores and horizon weights.
    #[serde(default)]
    pub pillars: Vec<PillarScore>,
    /// Horizon-weighted composite z before the tanh transform.
    #[serde(default)]
    pub composite_z: Option<f64>,
    /// Forecast horizon in trading days used by the v2 policy.
    #[serde(default)]
    pub horizon_trading_days: Option<u32>,
    /// Structured LLM signals that fed the event and moat pillars.
    #[serde(default)]
    pub signals: Vec<LlmSignal>,
    /// Deterministic absolute valuation when SEC/FRED data is available.
    #[serde(default)]
    pub fair_value: Option<crate::FairValueModel>,
    /// Macro panel used by the valuation layer.
    #[serde(default)]
    pub macro_snapshot: Option<crate::MacroSnapshot>,
    /// Base fair value divided by the current price, plus dividends.
    #[serde(default)]
    pub expected_return: Option<f64>,
    /// Webull guest earnings calendar: reported quarters and the next event.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub earnings: Option<crate::EarningsReport>,
    /// Which policy produced `rating`.
    #[serde(default)]
    pub rating_source: RatingSource,
    /// Optional red-team review of the thesis.
    #[serde(default)]
    pub debate: Option<crate::DebateReview>,
    /// Deterministic price scenario; absent for runs created before the model.
    #[serde(default)]
    pub price_model: Option<crate::PriceModel>,
    #[serde(default)]
    pub evidence: Vec<Evidence>,
    #[serde(default)]
    pub warnings: Vec<String>,
    pub model: String,
    pub model_output: String,
    #[serde(default)]
    pub usage: Usage,
    #[serde(default)]
    pub metrics: ResponseMetrics,
    pub steps: usize,
    pub tool_calls: usize,
    pub created_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
}

impl ResearchReport {
    /// Normalize earnings percentages before writing or presenting a report.
    /// Older saved reports can still hold a raw figure for an unconfirmed
    /// basis, so the same rule is applied when they are read back.
    pub fn sanitize_earnings(&mut self) {
        if let Some(earnings) = self.earnings.as_mut() {
            earnings.sanitize_surprises();
        }
        if let Some(brief) = self.decision.as_mut() {
            crate::decision::suppress_legacy_surprise(brief);
        }
    }

    pub fn new(context: &RunContext, status: RunStatus) -> Self {
        Self {
            schema_version: RESEARCH_SCHEMA_VERSION,
            run_id: context.run_id.clone(),
            symbol: context.symbol.clone(),
            status,
            score: None,
            rating: Rating::InsufficientData,
            decision: None,
            confidence: 0.0,
            coverage: 0.0,
            summary: String::new(),
            bull_case: String::new(),
            bear_case: String::new(),
            catalysts: Vec::new(),
            risks: Vec::new(),
            factors: Vec::new(),
            pillars: Vec::new(),
            composite_z: None,
            horizon_trading_days: Some(context.horizon_trading_days()),
            signals: Vec::new(),
            fair_value: None,
            macro_snapshot: None,
            expected_return: None,
            earnings: None,
            rating_source: RatingSource::Relative,
            debate: None,
            price_model: None,
            evidence: Vec::new(),
            warnings: Vec::new(),
            model: context.model.clone(),
            model_output: String::new(),
            usage: Usage::default(),
            metrics: ResponseMetrics::default(),
            steps: 0,
            tool_calls: 0,
            created_at: context.created_at,
            completed_at: (status != RunStatus::Running).then(Utc::now),
        }
    }

    pub fn rating_label(&self) -> &'static str {
        self.rating.label()
    }

    /// Trading-day horizon used by the report, derived for older runs.
    pub fn horizon_trading_days(&self) -> u32 {
        self.horizon_trading_days
            .unwrap_or_else(|| trading_days_for_calendar(365))
    }

    /// Rebuild the narrative from the stored model output without another
    /// model call. Only incomplete runs with parsable output are changed.
    pub fn repair_thesis_from_output(&mut self) -> bool {
        if self.status != RunStatus::Partial || self.model_output.trim().is_empty() {
            return false;
        }
        let review = if self.decision.is_some() {
            let known = crate::thesis::decision_evidence_ids(&self.evidence);
            crate::thesis::parse_grounded_thesis(&self.model_output, &known, self.score)
        } else {
            let known = self.evidence.iter().map(|item| item.id.clone()).collect();
            crate::thesis::parse_thesis(&self.model_output, &known, self.score)
        };
        let Ok(review) = review else {
            return false;
        };
        self.summary = review.thesis.summary;
        self.bull_case = review.thesis.bull_case;
        self.bear_case = review.thesis.bear_case;
        self.catalysts = review.thesis.catalysts;
        self.risks = review.thesis.risks;
        self.warnings.retain(|warning| {
            !warning.starts_with("research protocol error:")
                && !warning.starts_with("Thesis reformat retry")
                && !warning.starts_with("Model cited unknown evidence ID")
                && !warning.starts_with("Model supplied too many evidence citations")
                && !warning.starts_with("A rated thesis")
                && !warning.starts_with("Model thesis")
                && !warning.starts_with("Rated thesis")
                && !warning.starts_with("Evidence ")
                && !warning.contains("claim needs an exact inline evidence citation")
                && !warning.starts_with("Narrative repaired")
                && !warning.starts_with("Repaired narrative")
        });
        self.warnings
            .push("Narrative repaired from saved model output".to_string());
        self.warnings.extend(review.warnings);
        if !review.valid {
            self.warnings.push(
                "Repaired narrative has citation warnings; review them before relying on it"
                    .to_string(),
            );
        } else if !self.summary.is_empty()
            && !self.bull_case.is_empty()
            && !self.bear_case.is_empty()
        {
            self.status = RunStatus::Completed;
            if let Some(brief) = &mut self.decision {
                brief.next_check = self.catalysts.first().cloned();
                brief
                    .reasons
                    .retain(|reason| reason != "The thesis or research run is incomplete");
                brief
                    .reasons
                    .push("The repaired thesis has not been reviewed again".to_string());
            }
        }
        let mut seen = std::collections::BTreeSet::new();
        self.warnings.retain(|warning| seen.insert(warning.clone()));
        true
    }

    /// Why a run is not Completed, in user-facing terms.
    pub fn status_reason(&self) -> Option<String> {
        if self.status == RunStatus::Completed {
            return None;
        }
        if self
            .warnings
            .iter()
            .any(|warning| warning.starts_with("research protocol error:"))
        {
            return Some(
                "The model's final answer was not valid JSON; the valuation and factor score still come from local evidence."
                    .to_string(),
            );
        }
        if self
            .warnings
            .iter()
            .any(|warning| warning.starts_with("Market data unavailable:"))
        {
            return Some(
                "Market data was incomplete, so coverage or the price model may be limited."
                    .to_string(),
            );
        }
        match self.status {
            RunStatus::Cancelled => {
                Some("The run was cancelled; the partial report is saved.".to_string())
            }
            RunStatus::TimedOut => {
                Some("The run reached its deadline; the partial report is saved.".to_string())
            }
            RunStatus::Failed => {
                Some("The run failed before a complete thesis could be produced.".to_string())
            }
            RunStatus::Partial => {
                if let Some(warning) = self
                    .warnings
                    .iter()
                    .find(|warning| warning.starts_with("Model cited unknown evidence ID"))
                {
                    return Some(format!(
                        "{warning}. Review the citation or repair the narrative."
                    ));
                }
                if let Some(warning) = self
                    .warnings
                    .iter()
                    .find(|warning| warning.contains("search query budget exhausted"))
                {
                    return Some(format!(
                        "{warning}. The factor score still uses the evidence collected before the limit."
                    ));
                }
                if let Some(warning) = self.warnings.iter().find(|warning| {
                    warning.starts_with("A rated thesis")
                        || warning.starts_with("Model thesis")
                        || warning.starts_with("Rated thesis")
                        || warning.contains("claim needs an exact inline evidence citation")
                }) {
                    return Some(warning.clone());
                }
                self.warnings.first().cloned()
            }
            RunStatus::Running | RunStatus::Completed => None,
        }
    }
}

#[cfg(test)]
mod report_tests;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ResearchEvent {
    pub run_id: String,
    pub sequence: u64,
    pub timestamp: DateTime<Utc>,
    pub kind: String,
    pub message: String,
    #[serde(default)]
    pub data: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RunSummary {
    pub run_id: String,
    pub symbol: String,
    pub model: String,
    pub created_at: DateTime<Utc>,
    pub deadline_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub status: RunStatus,
    pub score: Option<i32>,
    pub rating: Rating,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RunRecord {
    pub context: RunContext,
    #[serde(default)]
    pub events: Vec<ResearchEvent>,
    #[serde(default)]
    pub history: Vec<Message>,
    #[serde(default)]
    pub market: MarketSnapshot,
    pub report: Option<ResearchReport>,
}

impl RunRecord {
    pub fn new(context: RunContext) -> Self {
        Self {
            market: MarketSnapshot::empty(&context.symbol),
            context,
            events: Vec::new(),
            history: Vec::new(),
            report: None,
        }
    }
}

impl RunRecord {
    pub fn summary(&self) -> RunSummary {
        let report = self.report.as_ref();
        RunSummary {
            run_id: self.context.run_id.clone(),
            symbol: self.context.symbol.clone(),
            model: self.context.model.clone(),
            created_at: self.context.created_at,
            deadline_at: self.context.deadline_at,
            completed_at: report.and_then(|report| report.completed_at),
            status: report
                .map(|report| report.status)
                .unwrap_or(RunStatus::Running),
            score: report.and_then(|report| report.score),
            rating: report
                .map(|report| report.rating)
                .unwrap_or(Rating::InsufficientData),
        }
    }
}
