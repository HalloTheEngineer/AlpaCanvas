mod evidence_pack;
mod report;

use crate::{
    build_messages, web_tool_registry, CuratedSources, Evaluation, EventRecorder,
    EvidenceCollector, ForecastRecord, MarketDataProvider, MarketSnapshot, ResearchError,
    ResearchEventSink, ResearchReport, ResearchRequest, Result, RunContext, RunRecord, RunStatus,
    RunStore, RunSummary, ScoringPolicy, SourceReader, ValuationProvider, WebSearchProvider,
};
use alpa_agent::{AgentError, AgentOutcome, AgentRequest, AgentRunner, EventSink};
use alpa_llm::LlmProvider;
use serde_json::json;
use std::{collections::BTreeSet, sync::Arc, time::Duration};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

#[derive(Clone)]
pub struct ResearchService {
    provider: Arc<dyn LlmProvider>,
    market: Arc<dyn MarketDataProvider>,
    search: Arc<dyn WebSearchProvider>,
    reader: Arc<dyn SourceReader>,
    store: RunStore,
    policy: ScoringPolicy,
    sources: CuratedSources,
    valuation: Option<Arc<dyn ValuationProvider>>,
    earnings: Option<Arc<dyn crate::EarningsProvider>>,
    debate: bool,
}

impl ResearchService {
    pub fn new(
        provider: Arc<dyn LlmProvider>,
        market: Arc<dyn MarketDataProvider>,
        search: Arc<dyn WebSearchProvider>,
        reader: Arc<dyn SourceReader>,
        sources: CuratedSources,
        store: RunStore,
        policy: ScoringPolicy,
    ) -> Result<Self> {
        policy.validate()?;
        // Validate the tool set once; each run rebuilds it so per-run search
        // budgets and toggles cannot leak between runs.
        web_tool_registry(search.clone(), reader.clone(), sources.clone())?;
        Ok(Self {
            provider,
            market,
            search,
            reader,
            store,
            policy,
            sources,
            valuation: None,
            earnings: None,
            debate: false,
        })
    }

    pub fn with_valuation(mut self, valuation: Arc<dyn ValuationProvider>) -> Self {
        self.valuation = Some(valuation);
        self
    }

    pub fn with_earnings(mut self, earnings: Arc<dyn crate::EarningsProvider>) -> Self {
        self.earnings = Some(earnings);
        self
    }

    pub fn with_debate(mut self, enabled: bool) -> Self {
        self.debate = enabled;
        self
    }

    pub fn store(&self) -> &RunStore {
        &self.store
    }

    pub fn list_runs(&self, symbol: &str) -> Result<Vec<RunSummary>> {
        self.store.list_runs(symbol)
    }

    pub async fn run(
        &self,
        request: ResearchRequest,
        cancel: CancellationToken,
        emit: ResearchEventSink,
    ) -> Result<RunRecord> {
        request.validate()?;
        self.policy.validate()?;
        let now = chrono::Utc::now();
        let run_id = RunStore::new_run_id(now)?;
        let mut normalized = request.clone();
        normalized.symbol = request.symbol.trim().to_ascii_uppercase();
        let tools = web_tool_registry(
            self.search.clone(),
            self.reader.clone(),
            self.sources.clone(),
        )?;
        let source_reading_enabled = tools.get("read_source").is_some();
        let tools = if request.web_search {
            tools
        } else {
            tools.without("web_search")
        };
        let web_search_enabled = tools.get("web_search").is_some();
        let mut context = RunContext::new(
            &normalized,
            run_id.clone(),
            now,
            self.sources.domains(),
            web_search_enabled,
        );
        context.scoring_version = self.policy.version.clone();
        context.web_search_enabled = web_search_enabled;
        context.source_reading_enabled = source_reading_enabled;
        let mut record = self.store.create_run(&context, &[])?;
        record.report = Some(ResearchReport::new(&context, RunStatus::Running));
        self.store.save_report(&record)?;

        let recorder = EventRecorder::new(
            self.store.clone(),
            context.symbol.clone(),
            run_id.clone(),
            emit,
        );
        recorder.emit(
            "research_started",
            format!(
                "Research started for {} with {}",
                context.symbol, context.model
            ),
            json!({"model": context.model, "horizon_days": context.horizon_days}),
        )?;
        record.events = recorder.events();
        self.store.save_snapshot(&record)?;

        let collector = EvidenceCollector::default();
        let agent_sink = recorder.agent_sink(collector.clone());
        let started = Instant::now();
        let reserve = finalization_reserve(request.max_duration);
        let agent_deadline = started + request.max_duration.saturating_sub(reserve);
        let hard_deadline = started + request.max_duration;
        let report_cancel = cancel.clone();
        let execution = self
            .execute(
                &context,
                &request,
                tools,
                cancel,
                agent_deadline,
                hard_deadline,
                collector.clone(),
                agent_sink,
            )
            .await?;
        recorder.check()?;
        let status = execution_status(&execution, hard_deadline);
        let mut report = self
            .build_report(
                &context,
                &execution,
                &collector,
                status,
                report_cancel,
                hard_deadline,
                &recorder,
            )
            .await;
        let comparison = evidence_pack::compare_previous(&self.store, &context, &report);
        if let Some(brief) = &mut report.decision {
            brief.previous = comparison;
        }
        let finished_message = format!(
            "Research {} for {}{}",
            report.status.label(),
            report.symbol,
            report
                .score
                .map(|score| format!(" · score {score}"))
                .unwrap_or_default()
        );
        let finished_data = json!({
            "status": report.status,
            "score": report.score,
            "rating": report.rating,
        });

        if let Some(forecast) = ForecastRecord::from_report(&report, &self.policy.version) {
            if let Err(error) = self.store.save_forecast(&forecast) {
                report.warnings.push(format!(
                    "Forecast ledger was not saved; calibration will miss this run: {error}"
                ));
            }
        }
        record.market = execution.market.clone();
        record.history = execution.messages.clone();
        record.events = recorder.events();
        record.report = Some(report);
        self.store
            .save_history(&context.symbol, &run_id, &record.history)?;
        self.store
            .save_market(&context.symbol, &run_id, &record.market)?;
        self.store.save_report(&record)?;

        recorder.emit("research_finished", finished_message, finished_data)?;
        record.events = recorder.events();
        self.store.save_snapshot(&record)?;
        Ok(record)
    }

    #[allow(clippy::too_many_arguments)]
    async fn execute(
        &self,
        context: &RunContext,
        request: &ResearchRequest,
        tools: alpa_agent::ToolRegistry,
        cancel: CancellationToken,
        agent_deadline: Instant,
        hard_deadline: Instant,
        collector: EvidenceCollector,
        agent_sink: EventSink,
    ) -> Result<Execution> {
        let mut execution = Execution::default();
        match (context.web_search_enabled, context.source_reading_enabled) {
            (false, false) => execution
                .warnings
                .push("Web search and source reading are disabled for this run".to_string()),
            (true, false) => execution
                .warnings
                .push("Curated source reading is disabled for this run".to_string()),
            (false, true) => execution.warnings.push(
                "Web search is unavailable; only curated source reading is enabled".to_string(),
            ),
            (true, true) => {}
        }
        let mut market_warnings = Vec::new();
        let market_result = tokio::select! {
            _ = cancel.cancelled() => Err(ExecutionFailure::Cancelled),
            result = tokio::time::timeout_at(
                hard_deadline,
                self.market.snapshot(&context.symbol, context.horizon_days, cancel.clone()),
            ) => match result {
                Ok(Ok(market)) => Ok(market),
                Ok(Err(ResearchError::Cancelled)) => Err(ExecutionFailure::Cancelled),
                Ok(Err(ResearchError::DeadlineExceeded)) => Err(ExecutionFailure::DeadlineExceeded),
                Ok(Err(error)) => {
                    market_warnings.push(format!("Market data unavailable: {error}"));
                    Ok(MarketSnapshot::empty(&context.symbol))
                }
                Err(_) => Err(ExecutionFailure::DeadlineExceeded),
            },
        };
        let market = match market_result {
            Ok(market) => market,
            Err(failure) => {
                execution.failure = Some(failure);
                execution.warnings.extend(market_warnings);
                return Ok(execution);
            }
        };
        execution.market = market;
        execution.warnings.extend(market_warnings);
        let valuation_deadline = agent_deadline.min(Instant::now() + Duration::from_secs(20));
        self.load_earnings_data(context, &cancel, valuation_deadline, &mut execution)
            .await;
        self.load_valuation_data(context, &cancel, valuation_deadline, &mut execution)
            .await;
        evidence_pack::prepare(&mut execution);
        collector.extend_market(&execution.market);
        self.store
            .save_market(&context.symbol, &context.run_id, &execution.market)?;
        if execution.fundamentals.is_some() || execution.macro_data.is_some() {
            self.store.save_valuation_inputs(
                context,
                execution.fundamentals.as_ref(),
                execution.macro_data.as_ref(),
            )?;
        }

        let messages = match build_messages(context, &execution.market) {
            Ok(messages) => messages,
            Err(error) => {
                execution.failure = Some(ExecutionFailure::Research(error.to_string()));
                return Ok(execution);
            }
        };
        execution.messages = messages.clone();
        self.store
            .save_history(&context.symbol, &context.run_id, &messages)?;
        if cancel.is_cancelled() {
            execution.failure = Some(ExecutionFailure::Cancelled);
            return Ok(execution);
        }
        let now = Instant::now();
        if now >= agent_deadline {
            execution.failure = Some(ExecutionFailure::DeadlineExceeded);
            return Ok(execution);
        }

        let mut agent_request =
            AgentRequest::new(context.run_id.clone(), context.model.clone(), messages);
        agent_request.max_steps = request.max_steps;
        agent_request.max_tool_calls = request.max_tool_calls;
        agent_request.max_duration = agent_deadline.saturating_duration_since(now);
        let runner = AgentRunner::new(self.provider.clone(), tools);
        let run = runner.run_detailed(agent_request, cancel, agent_sink).await;
        execution.messages = run.outcome.messages.clone();
        execution.failure = run.error.map(ExecutionFailure::Agent);
        execution.agent = run.outcome;
        self.store
            .save_history(&context.symbol, &context.run_id, &execution.messages)?;
        Ok(execution)
    }

    async fn load_earnings_data(
        &self,
        context: &RunContext,
        cancel: &CancellationToken,
        hard_deadline: Instant,
        execution: &mut Execution,
    ) {
        let Some(provider) = self.earnings.as_ref() else {
            return;
        };
        let future = provider.earnings(&context.symbol, context.created_at);
        let result = tokio::select! {
            _ = cancel.cancelled() => return,
            result = tokio::time::timeout_at(hard_deadline, future) => result,
        };
        match result {
            Ok(Ok(report)) => execution.earnings = Some(report),
            Ok(Err(error)) => execution
                .warnings
                .push(format!("Webull earnings unavailable: {error}")),
            Err(_) => execution
                .warnings
                .push("Webull earnings exceeded the data budget".to_string()),
        }
    }

    async fn load_valuation_data(
        &self,
        context: &RunContext,
        cancel: &CancellationToken,
        hard_deadline: Instant,
        execution: &mut Execution,
    ) {
        let Some(provider) = self.valuation.as_ref() else {
            return;
        };
        let as_of = context.created_at;
        let future = async {
            tokio::join!(
                tokio::time::timeout_at(hard_deadline, provider.annual(&context.symbol, as_of)),
                tokio::time::timeout_at(hard_deadline, provider.macro_data(as_of)),
            )
        };
        let (annual, macro_data) = tokio::select! {
            _ = cancel.cancelled() => return,
            result = future => result,
        };
        match annual {
            Ok(Ok(fundamentals)) => execution.fundamentals = Some(fundamentals),
            Ok(Err(error)) => execution
                .warnings
                .push(format!("SEC fundamentals unavailable: {error}")),
            Err(_) => execution
                .warnings
                .push("SEC fundamentals exceeded the data budget".to_string()),
        }
        match macro_data {
            Ok(data) => execution.macro_data = Some(data),
            Err(_) => execution
                .warnings
                .push("FRED macro data exceeded the data budget".to_string()),
        }
    }
}

fn apply_evaluation(report: &mut ResearchReport, evaluation: &Evaluation) {
    report.factors = evaluation.factors.clone();
    report.pillars = evaluation.pillars.clone();
    report.composite_z = evaluation.composite_z;
    report.score = evaluation.breakdown.score;
    report.rating = evaluation.breakdown.rating;
    report.confidence = evaluation.breakdown.confidence;
    report.coverage = evaluation.breakdown.coverage;
}

#[derive(Default)]
struct Execution {
    market: MarketSnapshot,
    earnings: Option<crate::EarningsReport>,
    fundamentals: Option<alpa_sec::AnnualFundamentals>,
    macro_data: Option<alpa_fred::MacroData>,
    fair_value: Option<crate::FairValueModel>,
    messages: Vec<alpa_llm::Message>,
    agent: AgentOutcome,
    failure: Option<ExecutionFailure>,
    warnings: Vec<String>,
}

#[derive(Debug)]
enum ExecutionFailure {
    Cancelled,
    DeadlineExceeded,
    Agent(AgentError),
    Research(String),
}

impl ExecutionFailure {
    fn status(&self, steps: usize) -> RunStatus {
        match self {
            Self::Cancelled => RunStatus::Cancelled,
            Self::DeadlineExceeded => RunStatus::TimedOut,
            Self::Research(_) => RunStatus::Failed,
            Self::Agent(AgentError::Cancelled) => RunStatus::Cancelled,
            Self::Agent(AgentError::DeadlineExceeded) => RunStatus::TimedOut,
            Self::Agent(AgentError::StepLimit(_) | AgentError::ToolLimit(_)) => RunStatus::Partial,
            Self::Agent(_) if steps > 0 => RunStatus::Partial,
            Self::Agent(_) => RunStatus::Failed,
        }
    }

    fn message(&self) -> String {
        match self {
            Self::Cancelled => "Research run cancelled".to_string(),
            Self::DeadlineExceeded => "Research run exceeded its maximum duration".to_string(),
            Self::Agent(error) => error.to_string(),
            Self::Research(error) => error.clone(),
        }
    }
}

fn execution_status(execution: &Execution, hard_deadline: Instant) -> RunStatus {
    if let Some(failure) = &execution.failure {
        return failure.status(execution.agent.steps);
    }
    if Instant::now() >= hard_deadline {
        RunStatus::TimedOut
    } else {
        RunStatus::Completed
    }
}

fn finalization_reserve(duration: Duration) -> Duration {
    (duration / 10).min(Duration::from_secs(60))
}

fn deduplicate(warnings: Vec<String>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    warnings
        .into_iter()
        .filter(|warning| seen.insert(warning.clone()))
        .collect()
}

fn empty_review_message(response: &alpa_llm::LlmResponse) -> String {
    let finish = response.finish_reason.as_deref().unwrap_or("unknown");
    let reasoning = if response.reasoning.is_some() {
        " with reasoning content"
    } else {
        ""
    };
    format!("the review response was empty (finish: {finish}{reasoning})")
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finalization_reserve_is_bounded() {
        assert_eq!(
            finalization_reserve(Duration::from_secs(30 * 60)),
            Duration::from_secs(60)
        );
        assert_eq!(
            finalization_reserve(Duration::from_secs(10)),
            Duration::from_secs(1)
        );
    }

    #[test]
    fn warnings_are_deduplicated_without_reordering() {
        assert_eq!(
            deduplicate(vec!["a".to_string(), "b".to_string(), "a".to_string()]),
            vec!["a", "b"]
        );
    }
}
