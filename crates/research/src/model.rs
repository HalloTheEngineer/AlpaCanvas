use crate::Result;
use alpa_llm::{Message, ResponseMetrics, Usage};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, time::Duration};

pub const RESEARCH_SCHEMA_VERSION: u32 = 2;
pub const SCORING_VERSION: &str = "research-score-v1";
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
            scoring_version: SCORING_VERSION.to_string(),
            curated_sources: sources,
            web_search_enabled: web,
            source_reading_enabled: web,
        }
    }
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

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MarketSnapshot {
    pub symbol: String,
    pub name: Option<String>,
    /// Latest traded price when the provider supplies one.
    #[serde(default)]
    pub price: Option<f64>,
    /// True when every value comes from the offline fixture provider.
    #[serde(default)]
    pub fixture: bool,
    #[serde(default)]
    pub metrics: BTreeMap<String, f64>,
    pub recommendation: Option<RecommendationSummary>,
    #[serde(default)]
    pub earnings: Vec<EarningsObservation>,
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
    pub confidence: f64,
    pub coverage: f64,
    pub summary: String,
    pub bull_case: String,
    pub bear_case: String,
    #[serde(default)]
    pub catalysts: Vec<String>,
    #[serde(default)]
    pub risks: Vec<String>,
    #[serde(default)]
    pub factors: Vec<FactorScore>,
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
    pub fn new(context: &RunContext, status: RunStatus) -> Self {
        Self {
            schema_version: RESEARCH_SCHEMA_VERSION,
            run_id: context.run_id.clone(),
            symbol: context.symbol.clone(),
            status,
            score: None,
            rating: Rating::InsufficientData,
            confidence: 0.0,
            coverage: 0.0,
            summary: String::new(),
            bull_case: String::new(),
            bear_case: String::new(),
            catalysts: Vec::new(),
            risks: Vec::new(),
            factors: Vec::new(),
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
}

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
