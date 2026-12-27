use crate::{
    Evidence, EvidenceKind, MarketSnapshot, ReadToolOutput, ResearchError, ResearchEvent, Result,
    RunStore, SearchToolOutput,
};
use alpa_agent::{AgentEvent, EventKind, EventSink};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex, MutexGuard,
    },
};

pub type ResearchEventSink = Arc<dyn Fn(ResearchEvent) + Send + Sync>;

#[derive(Clone)]
pub(crate) struct EventRecorder {
    store: RunStore,
    symbol: String,
    run_id: String,
    sequence: Arc<AtomicU64>,
    events: Arc<Mutex<Vec<ResearchEvent>>>,
    sink: ResearchEventSink,
    failure: Arc<Mutex<Option<ResearchError>>>,
}

impl EventRecorder {
    pub(crate) fn new(
        store: RunStore,
        symbol: String,
        run_id: String,
        sink: ResearchEventSink,
    ) -> Self {
        Self {
            store,
            symbol,
            run_id,
            sequence: Arc::new(AtomicU64::new(0)),
            events: Arc::new(Mutex::new(Vec::new())),
            sink,
            failure: Arc::new(Mutex::new(None)),
        }
    }

    pub(crate) fn emit(&self, kind: &str, message: String, data: Value) -> Result<()> {
        let event = ResearchEvent {
            run_id: self.run_id(),
            sequence: self.sequence.fetch_add(1, Ordering::SeqCst) + 1,
            timestamp: chrono::Utc::now(),
            kind: kind.to_string(),
            message,
            data,
        };
        if let Err(error) = self.store.append_event(&self.symbol, &event) {
            self.record_failure(error);
            return self.check();
        }
        lock(&self.events).push(event.clone());
        (self.sink)(event);
        Ok(())
    }

    pub(crate) fn agent_sink(&self, collector: EvidenceCollector) -> EventSink {
        let recorder = self.clone();
        Arc::new(move |event: AgentEvent| {
            collector.observe(&event);
            let kind = event_kind_name(&event.kind);
            let mut data = serde_json::to_value(&event.kind)
                .unwrap_or_else(|_| json!({"error": "could not encode event data"}));
            if let Some(object) = data.as_object_mut() {
                object.insert("step".to_string(), json!(event.step));
            }
            if let Err(error) = recorder.emit(kind, event.message(), data) {
                recorder.record_failure(error);
            }
        })
    }

    pub(crate) fn events(&self) -> Vec<ResearchEvent> {
        lock(&self.events).clone()
    }

    pub(crate) fn check(&self) -> Result<()> {
        match lock(&self.failure).take() {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    pub(crate) fn record_failure(&self, error: ResearchError) {
        let mut failure = lock(&self.failure);
        if failure.is_none() {
            *failure = Some(error);
        }
    }

    fn run_id(&self) -> String {
        self.run_id.clone()
    }
}

#[derive(Clone, Default)]
pub(crate) struct EvidenceCollector {
    inner: Arc<Mutex<CollectorInner>>,
}

#[derive(Default)]
struct CollectorInner {
    evidence: BTreeMap<String, Evidence>,
    warnings: Vec<String>,
}

impl EvidenceCollector {
    pub(crate) fn extend_market(&self, market: &MarketSnapshot) {
        let mut inner = lock(&self.inner);
        for evidence in &market.evidence {
            insert_evidence(&mut inner.evidence, evidence.clone());
        }
    }

    pub(crate) fn observe(&self, event: &AgentEvent) {
        match &event.kind {
            EventKind::ToolCompleted {
                call_id,
                name,
                result,
            } if name == "web_search" => {
                match serde_json::from_value::<SearchToolOutput>(result.clone()) {
                    Ok(output) => {
                        let mut inner = lock(&self.inner);
                        inner.warnings.extend(output.warnings);
                        for row in output.results {
                            let mut evidence = Evidence::new(
                                row.evidence_id,
                                EvidenceKind::WebSearch,
                                row.source,
                                row.title,
                                row.snippet,
                            );
                            evidence.url = safe_url(&row.url);
                            evidence.published_at = row.published_at;
                            evidence.metadata = json!({
                                "factor": "web_search",
                                "tool_call_id": call_id,
                                "untrusted": true,
                            });
                            insert_evidence(&mut inner.evidence, evidence);
                        }
                    }
                    Err(error) => lock(&self.inner)
                        .warnings
                        .push(format!("Could not collect web_search evidence: {error}")),
                }
            }
            EventKind::ToolCompleted {
                call_id,
                name,
                result,
            } if name == "read_source" => {
                match serde_json::from_value::<ReadToolOutput>(result.clone()) {
                    Ok(output) => {
                        let mut inner = lock(&self.inner);
                        inner.warnings.extend(output.warnings);
                        if !output.untrusted {
                            inner.warnings.push(
                                "Read-source output was not marked untrusted and was excluded"
                                    .to_string(),
                            );
                            return;
                        }
                        let kind = if output
                            .url
                            .parse::<reqwest::Url>()
                            .ok()
                            .and_then(|url| url.host_str().map(str::to_string))
                            .is_some_and(|host| host == "sec.gov" || host.ends_with(".sec.gov"))
                        {
                            EvidenceKind::Filing
                        } else {
                            EvidenceKind::WebSearch
                        };
                        let mut evidence = Evidence::new(
                            output.evidence_id,
                            kind,
                            output.source,
                            output.title,
                            output.content,
                        );
                        evidence.url = safe_url(&output.url);
                        evidence.published_at = output.published_at;
                        evidence.metadata = json!({
                            "factor": "read_source",
                            "tool_call_id": call_id,
                            "untrusted": true,
                        });
                        insert_evidence(&mut inner.evidence, evidence);
                    }
                    Err(error) => lock(&self.inner)
                        .warnings
                        .push(format!("Could not collect read_source evidence: {error}")),
                }
            }
            EventKind::ToolFailed { name, error, .. } => {
                lock(&self.inner)
                    .warnings
                    .push(format!("Tool {name} failed: {error}"));
            }
            _ => {}
        }
    }

    pub(crate) fn evidence(&self) -> Vec<Evidence> {
        lock(&self.inner).evidence.values().cloned().collect()
    }

    pub(crate) fn warnings(&self) -> Vec<String> {
        lock(&self.inner).warnings.clone()
    }
}

fn insert_evidence(evidence: &mut BTreeMap<String, Evidence>, next: Evidence) {
    let is_search_snippet =
        |item: &Evidence| item.metadata.get("factor").and_then(Value::as_str) == Some("web_search");
    let replace = evidence.get(&next.id).is_none_or(|current| {
        match (is_search_snippet(current), is_search_snippet(&next)) {
            (true, false) => true,
            (false, true) => false,
            _ => next.summary.len() >= current.summary.len(),
        }
    });
    if replace {
        evidence.insert(next.id.clone(), next);
    }
}

fn safe_url(value: &str) -> Option<String> {
    (value.len() <= 2048)
        .then(|| reqwest::Url::parse(value).ok())
        .flatten()
        .filter(|url| url.scheme() == "https" && url.host_str().is_some())
        .map(|url| url.to_string())
}

fn event_kind_name(kind: &EventKind) -> &'static str {
    match kind {
        EventKind::RunStarted { .. } => "run_started",
        EventKind::LlmRequested { .. } => "llm_requested",
        EventKind::LlmCompleted { .. } => "llm_completed",
        EventKind::ToolRequested { .. } => "tool_requested",
        EventKind::ToolCompleted { .. } => "tool_completed",
        EventKind::ToolFailed { .. } => "tool_failed",
        EventKind::Warning { .. } => "warning",
        EventKind::RunCompleted { .. } => "run_completed",
        EventKind::RunFailed { .. } => "run_failed",
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SearchEvidence, SearchToolOutput};
    use alpa_agent::AgentEvent;

    #[test]
    fn full_source_wins_over_a_longer_search_snippet() {
        let mut collection = BTreeMap::new();
        let mut snippet = Evidence::new(
            "item",
            EvidenceKind::WebSearch,
            "search",
            "title",
            "longer search result",
        );
        snippet.metadata = json!({"factor": "web_search"});
        let source = Evidence::new("item", EvidenceKind::Filing, "filing", "title", "source");
        insert_evidence(&mut collection, snippet.clone());
        insert_evidence(&mut collection, source);
        insert_evidence(&mut collection, snippet);
        assert_eq!(collection["item"].summary, "source");
    }

    #[test]
    fn tool_outputs_become_deduplicated_evidence() {
        let collector = EvidenceCollector::default();
        let search = SearchToolOutput {
            results: vec![SearchEvidence {
                evidence_id: "web:1".to_string(),
                title: "Filing".to_string(),
                url: "https://sec.gov/filing".to_string(),
                source: "SEC".to_string(),
                snippet: "Snippet".to_string(),
                published_at: None,
            }],
            warnings: Vec::new(),
        };
        let event = AgentEvent::new(
            "run-1",
            1,
            EventKind::ToolCompleted {
                call_id: "call-1".to_string(),
                name: "web_search".to_string(),
                result: serde_json::to_value(search).unwrap(),
            },
        );
        collector.observe(&event);
        collector.observe(&event);
        assert_eq!(collector.evidence().len(), 1);
        assert!(collector.evidence().iter().any(|item| item.id == "web:1"));
    }
}
