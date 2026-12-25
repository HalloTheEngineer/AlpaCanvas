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
    /// Provider timestamp for the latest price, when supplied.
    #[serde(default)]
    pub price_at: Option<DateTime<Utc>>,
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

    /// Rebuild the narrative from the stored model output without another
    /// model call. Only incomplete runs with parsable output are changed.
    pub fn repair_thesis_from_output(&mut self) -> bool {
        if self.status != RunStatus::Partial || self.model_output.trim().is_empty() {
            return false;
        }
        let known = self
            .evidence
            .iter()
            .map(|evidence| evidence.id.clone())
            .collect();
        let Ok(review) = crate::thesis::parse_thesis(&self.model_output, &known, self.score) else {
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
                "The model's final answer was not valid JSON; the rating and score still come from local evidence."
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
                        "{warning}. The rating still uses the evidence collected before the limit."
                    ));
                }
                if let Some(warning) = self.warnings.iter().find(|warning| {
                    warning.starts_with("A rated thesis")
                        || warning.starts_with("Model thesis")
                        || warning.starts_with("Rated thesis")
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
mod report_tests {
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
            scoring_version: SCORING_VERSION.to_string(),
            curated_sources: Vec::new(),
            web_search_enabled: false,
            source_reading_enabled: false,
        }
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
            "search query budget exhausted; finalize with the evidence already collected"
                .to_string(),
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
