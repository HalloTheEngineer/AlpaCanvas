use crate::{
    build_messages, debate, evaluate, parse_thesis, web_tool_registry, CuratedSources,
    DebateReview, Evaluation, EventRecorder, EvidenceCollector, ForecastRecord, MarketDataProvider,
    MarketSnapshot, Rating, RatingSource, ResearchError, ResearchEventSink, ResearchReport,
    ResearchRequest, Result, RunContext, RunRecord, RunStatus, RunStore, RunSummary, ScoringPolicy,
    SourceReader, ValuationProvider, WebSearchProvider, RESPONSE_SCHEMA,
};
use alpa_agent::{AgentError, AgentOutcome, AgentRequest, AgentRunner, EventSink};
use alpa_llm::{LlmProvider, LlmRequest, Message, Role};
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
            debate: false,
        })
    }

    pub fn with_valuation(mut self, valuation: Arc<dyn ValuationProvider>) -> Self {
        self.valuation = Some(valuation);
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
        collector.extend_market(&execution.market);
        self.store
            .save_market(&context.symbol, &context.run_id, &execution.market)?;
        self.load_valuation_data(context, &cancel, hard_deadline, &mut execution)
            .await;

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
            let annual = provider.annual(&context.symbol, as_of).await;
            let macro_data = provider.macro_data(as_of).await;
            (annual, macro_data)
        };
        let loaded = tokio::select! {
            _ = cancel.cancelled() => None,
            result = tokio::time::timeout_at(hard_deadline, future) => Some(result),
        };
        match loaded {
            None => {}
            Some(Err(_)) => execution
                .warnings
                .push("SEC and FRED data timed out; fair value is unavailable".to_string()),
            Some(Ok((annual, macro_data))) => {
                execution.macro_data = Some(macro_data);
                match annual {
                    Ok(fundamentals) => execution.fundamentals = Some(fundamentals),
                    Err(error) => execution
                        .warnings
                        .push(format!("SEC fundamentals unavailable: {error}")),
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn build_report(
        &self,
        context: &RunContext,
        execution: &Execution,
        collector: &EvidenceCollector,
        mut status: RunStatus,
        cancel: CancellationToken,
        hard_deadline: Instant,
        recorder: &EventRecorder,
    ) -> ResearchReport {
        let debate_cancel = cancel.clone();
        let mut report = ResearchReport::new(context, RunStatus::Running);
        let horizon_trading_days = context.horizon_trading_days();
        let mut evaluation = evaluate(&execution.market, &[], &self.policy, horizon_trading_days);
        apply_evaluation(&mut report, &evaluation);
        report.evidence = collector.evidence();
        report.usage = execution.agent.usage.clone();
        report.metrics = execution.agent.metrics.clone();
        report.steps = execution.agent.steps;
        report.tool_calls = execution.agent.tool_calls;
        report.model_output = bounded(execution.agent.content.clone(), 32_000);
        if report.model_output.is_empty() {
            report.model_output = execution
                .messages
                .iter()
                .rev()
                .find(|message| message.role == Role::Assistant)
                .map(|message| bounded(message.content.clone(), 32_000))
                .unwrap_or_default();
        }

        let mut warnings = Vec::new();
        warnings.extend(execution.market.warnings.clone());
        warnings.extend(execution.warnings.clone());
        warnings.extend(collector.warnings());
        if let Some(failure) = &execution.failure {
            warnings.push(failure.message());
        }
        if execution.failure.is_none() {
            let known = collector.known_ids();
            let mut parsed = parse_thesis(&report.model_output, &known, report.score);
            if matches!(parsed, Err(ResearchError::Protocol(_))) {
                match self
                    .reformat_thesis(&report.model_output, hard_deadline, cancel)
                    .await
                {
                    Some(reformatted) => match parse_thesis(&reformatted, &known, report.score) {
                        Ok(review) => {
                            warnings.push(
                                "Model output was reformatted into the required JSON schema"
                                    .to_string(),
                            );
                            report.model_output = bounded(reformatted, 32_000);
                            parsed = Ok(review);
                        }
                        Err(error) => {
                            warnings.push(format!("Thesis reformat retry failed: {error}"));
                        }
                    },
                    None => warnings.push(
                        "Thesis reformat retry was skipped because no finalization time remained"
                            .to_string(),
                    ),
                }
            }
            match parsed {
                Ok(review) => {
                    warnings.extend(review.warnings);
                    if !review.valid && status == RunStatus::Completed {
                        status = RunStatus::Partial;
                    }
                    report.summary = review.thesis.summary;
                    report.bull_case = review.thesis.bull_case;
                    report.bear_case = review.thesis.bear_case;
                    report.catalysts = review.thesis.catalysts;
                    report.risks = review.thesis.risks;
                    report.signals = review.thesis.signals;
                    if !report.signals.is_empty() {
                        evaluation = evaluate(
                            &execution.market,
                            &report.signals,
                            &self.policy,
                            horizon_trading_days,
                        );
                        apply_evaluation(&mut report, &evaluation);
                    }
                }
                Err(error) => {
                    if status == RunStatus::Completed {
                        status = RunStatus::Partial;
                    }
                    warnings.push(error.to_string());
                }
            }
        }
        if self.debate && execution.failure.is_none() && !report.summary.is_empty() {
            match self
                .review_thesis(&report, hard_deadline, debate_cancel, recorder)
                .await
            {
                Ok(review) => {
                    if !review.unsupported_claims.is_empty() {
                        warnings.push(format!(
                            "Red-team review flagged {} unsupported claim(s)",
                            review.unsupported_claims.len()
                        ));
                    }
                    if review.verdict == crate::DebateVerdict::Challenge {
                        warnings.push("Red-team review challenges the thesis".to_string());
                    }
                    report.debate = Some(review);
                }
                Err(error) => warnings.push(format!("Red-team review skipped: {error}")),
            }
        }
        warnings.extend(evaluation.breakdown.warnings.iter().cloned());
        if let (Some(fundamentals), Some(macro_data)) =
            (&execution.fundamentals, &execution.macro_data)
        {
            let model = crate::compute_fair_value(&execution.market, fundamentals, macro_data);
            if let crate::FairValueModel::Available(value) = &model {
                report.macro_snapshot = Some(value.macro_snapshot.clone());
                report.expected_return = Some(value.expected_return);
                report.rating = Rating::from_expected_return(Some(value.expected_return));
                report.rating_source = RatingSource::ExpectedReturn;
                warnings.extend(value.warnings.clone());
            } else {
                warnings.push(
                    "Fair value unavailable; rating uses the relative factor score".to_string(),
                );
                warnings.extend(model.unavailable_reasons().iter().cloned());
                if let Some(macro_data) = execution.macro_data.as_ref() {
                    report.macro_snapshot = Some(crate::MacroSnapshot::from_fred(macro_data));
                }
            }
            report.fair_value = Some(model);
        } else if self.valuation.is_some() {
            warnings
                .push("Fair value unavailable; rating uses the relative factor score".to_string());
            if let Some(macro_data) = execution.macro_data.as_ref() {
                report.macro_snapshot = Some(crate::MacroSnapshot::from_fred(macro_data));
            }
            let mut reasons = Vec::new();
            if execution.fundamentals.is_none() {
                reasons.push(
                    "SEC annual fundamentals were unavailable; check the network and set ALPA_DATA_USER_AGENT to a contact string"
                        .to_string(),
                );
            }
            if execution.macro_data.is_none() {
                reasons.push("FRED macro data was unavailable".to_string());
            }
            if reasons.is_empty() {
                reasons.push("Valuation inputs were incomplete".to_string());
            }
            report.fair_value = Some(crate::FairValueModel::Unavailable(
                crate::FairValueUnavailable { reasons },
            ));
        }
        report.price_model = Some(crate::price_model::compute(
            &execution.market,
            &report.pillars,
            evaluation.composite_z,
            report.score,
            report.confidence,
            report.coverage,
            horizon_trading_days,
            &self.policy,
        ));
        if report.summary.is_empty() {
            report.summary = execution
                .failure
                .as_ref()
                .map(|failure| format!("Research did not complete: {}", failure.message()))
                .unwrap_or_else(|| "Research ended without a readable thesis".to_string());
        }
        report.warnings = deduplicate(warnings);
        report.status = status;
        report.completed_at = Some(chrono::Utc::now());
        report
    }

    async fn review_thesis(
        &self,
        report: &ResearchReport,
        hard_deadline: Instant,
        cancel: CancellationToken,
        recorder: &EventRecorder,
    ) -> std::result::Result<DebateReview, String> {
        let deadline = hard_deadline
            .checked_sub(Duration::from_secs(5))
            .ok_or_else(|| "no finalization time remained".to_string())?;
        if deadline.saturating_duration_since(Instant::now()) < Duration::from_secs(12) {
            return Err("not enough finalization time remained".to_string());
        }
        let thesis = json!({
            "summary": report.summary,
            "bull_case": report.bull_case,
            "bear_case": report.bear_case,
            "catalysts": report.catalysts,
            "risks": report.risks,
        });
        let evidence = report
            .evidence
            .iter()
            .take(40)
            .map(|evidence| {
                format!(
                    "{} | {} | {}",
                    evidence.id,
                    evidence.title,
                    evidence.summary.chars().take(240).collect::<String>()
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        let user = format!(
            "Symbol: {}\nThesis JSON:\n{}\n\nCollected evidence:\n{}",
            report.symbol,
            bounded(thesis.to_string(), 16_000),
            bounded(evidence, 16_000)
        );
        let mut last_error = String::new();
        for (attempt, budget) in [(1_u32, 4_000_u32), (2, 6_000)] {
            if deadline.saturating_duration_since(Instant::now()) < Duration::from_secs(8) {
                if attempt > 1 {
                    last_error = "not enough finalization time remained for a retry".to_string();
                }
                break;
            }
            let retry_note = if attempt > 1 {
                "\nThe previous reply was not usable. Reply with one JSON object only."
            } else {
                ""
            };
            let request = LlmRequest {
                model: None,
                messages: vec![
                    Message::system(format!(
                        "You are a red-team reviewer for an equity research thesis. Challenge unsupported claims, missing evidence, and weak causal links. Use only the supplied thesis and evidence. Do not invent sources, numbers, ratings, or prices. Return only one JSON object matching this schema, with no markdown fence or extra fields:\n{}{retry_note}",
                        crate::DEBATE_SCHEMA
                    )),
                    Message::user(user.clone()),
                ],
                tools: Vec::new(),
                max_tokens: Some(budget),
                temperature: Some(0.2),
                stream: false,
            };
            let started = Instant::now();
            let response = match tokio::time::timeout_at(
                deadline,
                self.provider.complete(request, cancel.clone()),
            )
            .await
            {
                Err(_) => {
                    last_error = "the review call timed out".to_string();
                    break;
                }
                Ok(Err(error)) => {
                    last_error = error.to_string();
                    break;
                }
                Ok(Ok(response)) => response,
            };
            let duration_ms = started.elapsed().as_millis() as u64;
            let content = response.content.trim().to_string();
            if content.is_empty() {
                last_error = empty_review_message(&response);
            } else {
                match debate::parse(&content) {
                    Ok(review) => {
                        let _ = recorder.emit(
                            "debate_completed",
                            format!("Red-team review: {}", review.verdict.label()),
                            json!({
                                "status": "completed",
                                "verdict": review.verdict,
                                "confidence": review.confidence,
                                "duration_ms": duration_ms,
                                "finish_reason": response.finish_reason,
                                "attempt": attempt,
                                "preview": bounded(content, 200),
                            }),
                        );
                        return Ok(review);
                    }
                    Err(error) => last_error = error.to_string(),
                }
            }
        }
        if last_error.is_empty() {
            last_error = "the review call did not run".to_string();
        }
        let _ = recorder.emit(
            "debate_completed",
            format!("Red-team review skipped: {last_error}"),
            json!({"status": "skipped", "reason": last_error}),
        );
        Err(last_error)
    }

    async fn reformat_thesis(
        &self,
        raw: &str,
        hard_deadline: Instant,
        cancel: CancellationToken,
    ) -> Option<String> {
        if hard_deadline.saturating_duration_since(Instant::now()) < Duration::from_secs(10) {
            return None;
        }
        let request = LlmRequest {
            model: None,
            messages: vec![
                Message::system(format!(
                    "Reformat the supplied research JSON into exactly this schema. Do not add, remove, or change claims or citations. Output only the JSON object.\n{RESPONSE_SCHEMA}"
                )),
                Message::user(bounded(raw.to_string(), 24_000)),
            ],
            tools: Vec::new(),
            max_tokens: Some(4_000),
            temperature: Some(0.0),
            stream: false,
        };
        let response =
            tokio::time::timeout_at(hard_deadline, self.provider.complete(request, cancel))
                .await
                .ok()?
                .ok()?;
        Some(response.content).filter(|content| !content.trim().is_empty())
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
    fundamentals: Option<alpa_sec::AnnualFundamentals>,
    macro_data: Option<alpa_fred::MacroData>,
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
