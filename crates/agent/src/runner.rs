use crate::{
    AgentError, AgentEvent, AgentOutcome, AgentRequest, AgentRun, EventKind, Result, ToolRegistry,
};
use alpa_llm::{LlmError, LlmProvider, LlmRequest, Message, Usage};
use serde_json::Value;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

pub type EventSink = Arc<dyn Fn(AgentEvent) + Send + Sync>;

#[derive(Clone)]
pub struct AgentRunner {
    provider: Arc<dyn LlmProvider>,
    tools: ToolRegistry,
}

impl AgentRunner {
    pub fn new(provider: Arc<dyn LlmProvider>, tools: ToolRegistry) -> Self {
        Self { provider, tools }
    }

    pub async fn run(
        &self,
        request: AgentRequest,
        cancel: CancellationToken,
        emit: EventSink,
    ) -> Result<AgentOutcome> {
        let run = self.run_detailed(request, cancel, emit).await;
        match run.error {
            Some(error) => Err(error),
            None => Ok(run.outcome),
        }
    }

    /// Run the agent and retain partial output regardless of how it terminates.
    pub async fn run_detailed(
        &self,
        request: AgentRequest,
        cancel: CancellationToken,
        emit: EventSink,
    ) -> AgentRun {
        let run_id = request.run_id.clone();
        let deadline = tokio::time::Instant::now() + request.max_duration;
        let mut outcome = AgentOutcome::default();
        let result = tokio::select! {
            _ = cancel.cancelled() => Err(AgentError::Cancelled),
            result = tokio::time::timeout_at(
                deadline,
                self.run_inner(request, cancel.clone(), emit.clone(), &mut outcome),
            ) => match result {
                Ok(result) => result,
                Err(_) => Err(AgentError::DeadlineExceeded),
            },
        };
        let error = match result {
            Ok(()) => {
                emit(AgentEvent::new(
                    run_id,
                    outcome.steps,
                    EventKind::RunCompleted {
                        content: preview(&outcome.content, 4_000),
                    },
                ));
                None
            }
            Err(error) => {
                emit(AgentEvent::new(
                    run_id,
                    outcome.steps,
                    EventKind::RunFailed {
                        error: error.to_string(),
                    },
                ));
                Some(error)
            }
        };
        AgentRun { outcome, error }
    }

    async fn run_inner(
        &self,
        request: AgentRequest,
        cancel: CancellationToken,
        emit: EventSink,
        outcome: &mut AgentOutcome,
    ) -> Result<()> {
        let run_id = request.run_id.clone();
        outcome.messages = request.messages.clone();
        emit(AgentEvent::new(
            run_id.clone(),
            0,
            EventKind::RunStarted {
                model: request.model.clone(),
            },
        ));
        loop {
            if outcome.steps >= request.max_steps {
                return Err(AgentError::StepLimit(request.max_steps));
            }
            if cancel.is_cancelled() {
                return Err(AgentError::Cancelled);
            }
            outcome.steps += 1;
            let step = outcome.steps;
            emit(AgentEvent::new(
                run_id.clone(),
                step,
                EventKind::LlmRequested {
                    model: request.model.clone(),
                },
            ));
            let response = self
                .provider
                .complete(
                    LlmRequest {
                        model: Some(request.model.clone()),
                        messages: outcome.messages.clone(),
                        tools: self.tools.definitions(),
                        max_tokens: request.max_tokens,
                        temperature: request.temperature,
                        stream: false,
                    },
                    cancel.clone(),
                )
                .await
                .map_err(|error| match error {
                    LlmError::Cancelled => AgentError::Cancelled,
                    other => AgentError::Llm(other),
                })?;
            merge_usage(&mut outcome.usage, &response.usage);
            outcome.metrics = response.metrics.clone();
            emit(AgentEvent::new(
                run_id.clone(),
                step,
                EventKind::LlmCompleted {
                    content: preview(&response.content, 4_000),
                    reasoning: response
                        .reasoning
                        .as_deref()
                        .map(|value| preview(value, 4_000)),
                    tool_calls: response.tool_calls.len(),
                    usage: response.usage.clone(),
                    metrics: response.metrics.clone(),
                },
            ));
            outcome.messages.push(Message::assistant(
                response.content.clone(),
                response.tool_calls.clone(),
            ));
            if response.tool_calls.is_empty() {
                outcome.content = response.content;
                return Ok(());
            }

            for call in response.tool_calls {
                if outcome.tool_calls >= request.max_tool_calls {
                    return Err(AgentError::ToolLimit(request.max_tool_calls));
                }
                outcome.tool_calls += 1;
                let Some(tool) = self.tools.get(&call.name) else {
                    let error = format!("tool {} is not registered", call.name);
                    emit(AgentEvent::new(
                        run_id.clone(),
                        step,
                        EventKind::ToolFailed {
                            call_id: call.id.clone(),
                            name: call.name.clone(),
                            error: error.clone(),
                        },
                    ));
                    outcome
                        .messages
                        .push(Message::tool(call.id, json_error(&error)));
                    continue;
                };
                emit(AgentEvent::new(
                    run_id.clone(),
                    step,
                    EventKind::ToolRequested {
                        call_id: call.id.clone(),
                        name: call.name.clone(),
                        arguments: bounded_value(&call.arguments),
                    },
                ));
                match tool.call(call.arguments.clone(), cancel.clone()).await {
                    Ok(result) => {
                        emit(AgentEvent::new(
                            run_id.clone(),
                            step,
                            EventKind::ToolCompleted {
                                call_id: call.id.clone(),
                                name: call.name.clone(),
                                result: bounded_value(&result),
                            },
                        ));
                        outcome
                            .messages
                            .push(Message::tool(call.id, preview(&result.to_string(), 16_000)));
                    }
                    Err(AgentError::Cancelled) => return Err(AgentError::Cancelled),
                    Err(AgentError::DeadlineExceeded) => {
                        return Err(AgentError::DeadlineExceeded);
                    }
                    Err(error) => {
                        let message = error.to_string();
                        emit(AgentEvent::new(
                            run_id.clone(),
                            step,
                            EventKind::ToolFailed {
                                call_id: call.id.clone(),
                                name: call.name.clone(),
                                error: message.clone(),
                            },
                        ));
                        outcome
                            .messages
                            .push(Message::tool(call.id, json_error(&message)));
                    }
                }
            }
        }
    }
}

fn merge_usage(total: &mut Usage, next: &Usage) {
    fn add(left: &mut Option<u64>, right: Option<u64>) {
        *left = Some(left.unwrap_or(0).saturating_add(right.unwrap_or(0)));
    }
    add(&mut total.prompt_tokens, next.prompt_tokens);
    add(&mut total.completion_tokens, next.completion_tokens);
    add(&mut total.total_tokens, next.total_tokens);
}

fn json_error(message: &str) -> String {
    serde_json::json!({"error": message}).to_string()
}

fn bounded_value(value: &Value) -> Value {
    match value {
        Value::String(text) => Value::String(preview(text, 4_000)),
        Value::Array(rows) => {
            Value::Array(rows.iter().take(50).map(bounded_value).collect::<Vec<_>>())
        }
        Value::Object(rows) => Value::Object(
            rows.iter()
                .take(50)
                .map(|(key, value)| (key.clone(), bounded_value(value)))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn preview(value: &str, limit: usize) -> String {
    crate::types::preview(value, limit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AgentTool, ToolRegistry};
    use alpa_llm::{MockProvider, ToolCall, ToolSpec};
    use async_trait::async_trait;
    use serde_json::json;
    use std::sync::Mutex;

    struct EchoTool;

    #[async_trait]
    impl AgentTool for EchoTool {
        fn spec(&self) -> ToolSpec {
            ToolSpec::new(
                "echo",
                "Echo a value",
                json!({"type": "object", "properties": {"value": {"type": "string"}}}),
            )
        }

        async fn call(&self, arguments: Value, _cancel: CancellationToken) -> Result<Value> {
            Ok(json!({"echo": arguments["value"]}))
        }
    }

    fn events() -> (EventSink, Arc<Mutex<Vec<AgentEvent>>>) {
        let events = Arc::new(Mutex::new(Vec::new()));
        let captured = events.clone();
        let sink: EventSink = Arc::new(move |event| {
            captured.lock().unwrap().push(event);
        });
        (sink, events)
    }

    #[tokio::test]
    async fn executes_only_registered_tools_and_finishes() {
        let provider = Arc::new(MockProvider::new("mock"));
        provider.push_response(alpa_llm::LlmResponse {
            tool_calls: vec![ToolCall::new("call-1", "echo", json!({"value": "AAPL"}))],
            ..alpa_llm::LlmResponse::default()
        });
        provider.push_response(MockProvider::response("finished"));
        let tools = ToolRegistry::new().with_tool(Arc::new(EchoTool)).unwrap();
        let runner = AgentRunner::new(provider, tools);
        let (sink, events) = events();
        let outcome = runner
            .run(
                AgentRequest::new("run-1", "model", vec![Message::user("Research")]),
                CancellationToken::new(),
                sink,
            )
            .await
            .unwrap();
        assert_eq!(outcome.content, "finished");
        assert_eq!(outcome.steps, 2);
        assert_eq!(outcome.tool_calls, 1);
        assert_eq!(outcome.messages.len(), 4);
        let events = events.lock().unwrap();
        assert!(events
            .iter()
            .any(|event| matches!(event.kind, EventKind::ToolCompleted { .. })));
        assert!(events
            .iter()
            .any(|event| matches!(event.kind, EventKind::RunCompleted { .. })));
    }

    #[tokio::test]
    async fn unknown_tools_are_never_executed() {
        let provider = Arc::new(MockProvider::new("mock"));
        provider.push_response(alpa_llm::LlmResponse {
            tool_calls: vec![ToolCall::new(
                "call-1",
                "shell",
                json!({"command": "false"}),
            )],
            ..alpa_llm::LlmResponse::default()
        });
        provider.push_response(MockProvider::response("recovered"));
        let runner = AgentRunner::new(provider, ToolRegistry::new());
        let (sink, events) = events();
        let outcome = runner
            .run(
                AgentRequest::new("run-2", "model", vec![]),
                CancellationToken::new(),
                sink,
            )
            .await
            .unwrap();
        assert_eq!(outcome.content, "recovered");
        assert!(events
            .lock()
            .unwrap()
            .iter()
            .any(|event| matches!(event.kind, EventKind::ToolFailed { .. })));
    }

    #[tokio::test]
    async fn cancellation_is_terminal() {
        let runner = AgentRunner::new(Arc::new(MockProvider::new("mock")), ToolRegistry::new());
        let (sink, _) = events();
        let cancel = CancellationToken::new();
        cancel.cancel();
        let error = runner
            .run(AgentRequest::new("run-3", "model", vec![]), cancel, sink)
            .await
            .unwrap_err();
        assert!(matches!(error, AgentError::Cancelled));
    }

    #[tokio::test]
    async fn step_limit_is_enforced_with_partial_history() {
        let provider = Arc::new(MockProvider::new("mock"));
        provider.push_response(alpa_llm::LlmResponse {
            tool_calls: vec![ToolCall::new("call-1", "echo", json!({}))],
            ..alpa_llm::LlmResponse::default()
        });
        let tools = ToolRegistry::new().with_tool(Arc::new(EchoTool)).unwrap();
        let runner = AgentRunner::new(provider, tools);
        let (sink, _) = events();
        let mut request = AgentRequest::new("run-4", "model", vec![Message::user("Research")]);
        request.max_steps = 1;
        let run = runner
            .run_detailed(request, CancellationToken::new(), sink)
            .await;
        assert!(matches!(run.error, Some(AgentError::StepLimit(1))));
        assert_eq!(run.outcome.messages.len(), 3);
        assert_eq!(run.outcome.messages[1].tool_calls.len(), 1);
        assert_eq!(run.outcome.messages[2].role, alpa_llm::Role::Tool);
    }
}
