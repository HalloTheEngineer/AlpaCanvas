use crate::{
    LlmError, LlmProvider, LlmRequest, LlmResponse, Message, ModelInfo, OpenAiConfig,
    ResponseMetrics, Result, StreamEvent, ToolCall, ToolSpec, Usage,
};
use async_trait::async_trait;
use futures_util::StreamExt;
use reqwest::{RequestBuilder, Response, Url};
use serde_json::{json, Map, Value};
use std::{collections::BTreeMap, future::Future, time::Instant};
use tokio_util::sync::CancellationToken;

/// Thin OpenAI Chat Completions transport. The internal provider trait keeps
/// this implementation replaceable when a service needs a different protocol.
#[derive(Clone)]
pub struct OpenAiProvider {
    config: OpenAiConfig,
    client: reqwest::Client,
}

impl OpenAiProvider {
    pub fn new(config: OpenAiConfig) -> Result<Self> {
        let client = reqwest::Client::builder()
            .build()
            .map_err(|error| LlmError::Config(error.to_string()))?;
        Ok(Self { config, client })
    }

    pub fn config(&self) -> &OpenAiConfig {
        &self.config
    }

    fn endpoint(&self, path: &str) -> Result<Url> {
        Url::parse(&format!(
            "{}/{}",
            self.config.base_url.trim_end_matches('/'),
            path.trim_start_matches('/')
        ))
        .map_err(|error| LlmError::Config(format!("invalid provider endpoint: {error}")))
    }

    fn clean(&self, value: impl AsRef<str>) -> String {
        let value = value.as_ref();
        let value = if self.config.has_api_key() {
            value.replace(self.config.api_key.expose(), "[REDACTED]")
        } else {
            value.to_string()
        };
        value.chars().take(512).collect()
    }

    fn model<'a>(&'a self, request: &'a LlmRequest) -> Result<&'a str> {
        let model = request
            .model
            .as_deref()
            .unwrap_or(&self.config.model)
            .trim();
        if model.is_empty() {
            Err(LlmError::Config(
                "a non-empty model is required".to_string(),
            ))
        } else {
            Ok(model)
        }
    }

    fn message_json(message: &Message) -> Value {
        let mut value = Map::new();
        value.insert("role".to_string(), json!(message.role));
        value.insert("content".to_string(), json!(message.content));
        if let Some(call_id) = &message.tool_call_id {
            value.insert("tool_call_id".to_string(), json!(call_id));
        }
        if !message.tool_calls.is_empty() {
            value.insert(
                "tool_calls".to_string(),
                Value::Array(message.tool_calls.iter().map(tool_call_json).collect()),
            );
        }
        Value::Object(value)
    }

    fn tool_spec_json(spec: &ToolSpec) -> Value {
        json!({
            "type": "function",
            "function": {
                "name": spec.name,
                "description": spec.description,
                "parameters": spec.parameters,
            }
        })
    }

    fn request_body(&self, request: &LlmRequest) -> Result<Value> {
        let mut body = Map::new();
        body.insert("model".to_string(), json!(self.model(request)?));
        body.insert(
            "messages".to_string(),
            Value::Array(request.messages.iter().map(Self::message_json).collect()),
        );
        body.insert("stream".to_string(), json!(request.stream));
        if let Some(max_tokens) = request.max_tokens {
            body.insert("max_tokens".to_string(), json!(max_tokens));
        }
        if let Some(temperature) = request.temperature {
            body.insert("temperature".to_string(), json!(temperature));
        }
        if !request.tools.is_empty() {
            body.insert(
                "tools".to_string(),
                Value::Array(request.tools.iter().map(Self::tool_spec_json).collect()),
            );
            body.insert("tool_choice".to_string(), json!("auto"));
        }
        if request.stream {
            body.insert("stream_options".to_string(), json!({"include_usage": true}));
        }
        Ok(Value::Object(body))
    }

    async fn send(&self, builder: RequestBuilder, cancel: CancellationToken) -> Result<Response> {
        tokio::select! {
            _ = cancel.cancelled() => Err(LlmError::Cancelled),
            result = builder.send() => result.map_err(|error| LlmError::Transport(self.clean(error.to_string()))),
        }
    }

    async fn error_response(&self, response: Response) -> LlmError {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        LlmError::Http {
            status: status.as_u16(),
            message: self.clean(body),
        }
    }

    async fn execute(
        &self,
        request: LlmRequest,
        cancel: CancellationToken,
        events: Option<async_channel::Sender<StreamEvent>>,
    ) -> Result<LlmResponse> {
        let started = Instant::now();
        let body = self.request_body(&request)?;
        let http_request = self
            .client
            .post(self.endpoint("chat/completions")?)
            .json(&body);
        let http_request = if self.config.has_api_key() {
            http_request.bearer_auth(self.config.api_key.expose())
        } else {
            http_request
        };
        let response = self.send(http_request, cancel.clone()).await?;
        if !response.status().is_success() {
            return Err(self.error_response(response).await);
        }
        if request.stream {
            self.read_stream(response, started, cancel, events).await
        } else {
            let value = tokio::select! {
                _ = cancel.cancelled() => return Err(LlmError::Cancelled),
                result = response.json::<Value>() => result.map_err(|error| LlmError::Protocol(self.clean(error.to_string()))),
            }?;
            parse_response(value, started)
        }
    }

    async fn read_stream(
        &self,
        response: Response,
        started: Instant,
        cancel: CancellationToken,
        events: Option<async_channel::Sender<StreamEvent>>,
    ) -> Result<LlmResponse> {
        let mut stream = response.bytes_stream();
        let mut buffer = String::new();
        let mut accumulator = StreamAccumulator::new(started);
        loop {
            let next = tokio::select! {
                _ = cancel.cancelled() => return Err(LlmError::Cancelled),
                next = stream.next() => next,
            };
            let Some(next) = next else {
                break;
            };
            let bytes = next.map_err(|error| LlmError::Transport(self.clean(error.to_string())))?;
            buffer.push_str(&String::from_utf8_lossy(&bytes));
            while let Some(end) = buffer.find('\n') {
                let line = buffer.drain(..=end).collect::<String>();
                for event in accumulator.push_line(&line)? {
                    send_event(&events, event).await;
                }
            }
        }
        if !buffer.trim().is_empty() {
            for event in accumulator.push_line(&buffer)? {
                send_event(&events, event).await;
            }
        }
        let (response, finished) = accumulator.finish()?;
        for event in finished {
            send_event(&events, event).await;
        }
        Ok(response)
    }

    async fn with_timeout<T>(&self, future: impl Future<Output = Result<T>>) -> Result<T> {
        match tokio::time::timeout(self.config.timeout, future).await {
            Ok(result) => result,
            Err(_) => Err(LlmError::Timeout),
        }
    }
}

#[async_trait]
impl LlmProvider for OpenAiProvider {
    fn name(&self) -> &str {
        "openai-compatible"
    }

    async fn complete(
        &self,
        request: LlmRequest,
        cancel: CancellationToken,
    ) -> Result<LlmResponse> {
        self.with_timeout(self.execute(request, cancel, None)).await
    }

    async fn stream(
        &self,
        mut request: LlmRequest,
        cancel: CancellationToken,
        events: async_channel::Sender<StreamEvent>,
    ) -> Result<LlmResponse> {
        request.stream = true;
        self.with_timeout(self.execute(request, cancel, Some(events)))
            .await
    }

    async fn list_models(&self, cancel: CancellationToken) -> Result<Vec<ModelInfo>> {
        self.with_timeout(async {
            let request = self.client.get(self.endpoint("models")?);
            let request = if self.config.has_api_key() {
                request.bearer_auth(self.config.api_key.expose())
            } else {
                request
            };
            let response = self.send(request, cancel.clone()).await?;
            if !response.status().is_success() {
                return Err(self.error_response(response).await);
            }
            let value = tokio::select! {
                _ = cancel.cancelled() => return Err(LlmError::Cancelled),
                result = response.json::<Value>() => result.map_err(|error| LlmError::Protocol(self.clean(error.to_string()))),
            }?;
            let rows = value
                .get("data")
                .and_then(Value::as_array)
                .ok_or_else(|| LlmError::Protocol("models response has no data array".to_string()))?;
            Ok(rows
                .iter()
                .filter_map(|row| {
                    row.get("id")
                        .and_then(Value::as_str)
                        .map(|id| ModelInfo {
                            id: id.to_string(),
                            owned_by: row
                                .get("owned_by")
                                .and_then(Value::as_str)
                                .map(str::to_string),
                        })
                })
                .collect())
        })
        .await
    }
}

fn tool_call_json(call: &ToolCall) -> Value {
    json!({
        "id": call.id,
        "type": "function",
        "function": {
            "name": call.name,
            "arguments": serde_json::to_string(&call.arguments).unwrap_or_else(|_| "{}".to_string()),
        }
    })
}

fn parse_usage(value: Option<&Value>) -> Usage {
    let Some(value) = value else {
        return Usage::default();
    };
    let number = |key: &str| value.get(key).and_then(Value::as_u64);
    Usage {
        prompt_tokens: number("prompt_tokens"),
        completion_tokens: number("completion_tokens"),
        total_tokens: number("total_tokens"),
    }
}

fn parse_arguments(value: Option<&Value>) -> Result<Value> {
    match value {
        None | Some(Value::Null) => Ok(json!({})),
        Some(Value::String(raw)) if raw.trim().is_empty() => Ok(json!({})),
        Some(Value::String(raw)) => serde_json::from_str(raw)
            .map_err(|error| LlmError::Protocol(format!("invalid tool arguments: {error}"))),
        Some(value) => Ok(value.clone()),
    }
}

fn parse_tool_call(value: &Value) -> Result<ToolCall> {
    let function = value.get("function").unwrap_or(value);
    let id = value
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let name = function
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| LlmError::Protocol("tool call has no function name".to_string()))?;
    Ok(ToolCall::new(
        id,
        name,
        parse_arguments(function.get("arguments"))?,
    ))
}

fn parse_response(value: Value, started: Instant) -> Result<LlmResponse> {
    let choice = value
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|rows| rows.first())
        .ok_or_else(|| LlmError::Protocol("response has no choices".to_string()))?;
    let message = choice.get("message").unwrap_or(choice);
    let content = message
        .get("content")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    // DeepSeek and OpenRouter expose reasoning beside the content. Other
    // providers omit it; never synthesize it.
    let reasoning = ["reasoning_content", "reasoning"]
        .iter()
        .find_map(|key| message.get(*key).and_then(Value::as_str))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let tool_calls = message
        .get("tool_calls")
        .and_then(Value::as_array)
        .map(|rows| rows.iter().map(parse_tool_call).collect::<Result<Vec<_>>>())
        .transpose()?
        .unwrap_or_default();
    let usage = parse_usage(value.get("usage"));
    let duration = started.elapsed().as_secs_f64();
    let tokens_per_second = usage
        .completion_tokens
        .filter(|tokens| *tokens > 0 && duration > 0.0)
        .map(|tokens| tokens as f64 / duration);
    Ok(LlmResponse {
        content,
        reasoning,
        tool_calls,
        finish_reason: choice
            .get("finish_reason")
            .and_then(Value::as_str)
            .map(str::to_string),
        usage,
        metrics: ResponseMetrics {
            duration_ms: started.elapsed().as_millis() as u64,
            ttft_ms: None,
            tokens_per_second,
        },
    })
}

#[derive(Default)]
struct CallAccumulator {
    id: String,
    name: String,
    arguments: String,
}

struct StreamAccumulator {
    started: Instant,
    first_token: Option<Instant>,
    content: String,
    calls: BTreeMap<usize, CallAccumulator>,
    usage: Usage,
    finish_reason: Option<String>,
}

impl StreamAccumulator {
    fn new(started: Instant) -> Self {
        Self {
            started,
            first_token: None,
            content: String::new(),
            calls: BTreeMap::new(),
            usage: Usage::default(),
            finish_reason: None,
        }
    }

    fn push_line(&mut self, line: &str) -> Result<Vec<StreamEvent>> {
        let Some(raw) = line.trim().strip_prefix("data:") else {
            return Ok(Vec::new());
        };
        let raw = raw.trim();
        if raw.is_empty() || raw == "[DONE]" {
            return Ok(Vec::new());
        }
        let value: Value = serde_json::from_str(raw)
            .map_err(|error| LlmError::Protocol(format!("invalid SSE data: {error}")))?;
        self.push_value(&value)
    }

    fn push_value(&mut self, value: &Value) -> Result<Vec<StreamEvent>> {
        let mut events = Vec::new();
        if let Some(usage) = value.get("usage").filter(|value| !value.is_null()) {
            self.usage = parse_usage(Some(usage));
        }
        let Some(choices) = value.get("choices").and_then(Value::as_array) else {
            return Ok(events);
        };
        for choice in choices {
            if let Some(reason) = choice.get("finish_reason").and_then(Value::as_str) {
                self.finish_reason = Some(reason.to_string());
            }
            let delta = choice.get("delta").unwrap_or(choice);
            if let Some(text) = delta.get("content").and_then(Value::as_str) {
                if !text.is_empty() {
                    self.first_token.get_or_insert_with(Instant::now);
                    self.content.push_str(text);
                    events.push(StreamEvent::Delta {
                        text: text.to_string(),
                    });
                }
            }
            if let Some(calls) = delta.get("tool_calls").and_then(Value::as_array) {
                for call in calls {
                    self.first_token.get_or_insert_with(Instant::now);
                    let index = call.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                    let function = call.get("function").unwrap_or(call);
                    let accumulated = self.calls.entry(index).or_default();
                    if let Some(id) = call.get("id").and_then(Value::as_str) {
                        accumulated.id.push_str(id);
                    }
                    if let Some(name) = function.get("name").and_then(Value::as_str) {
                        accumulated.name.push_str(name);
                    }
                    if let Some(arguments) = function.get("arguments").and_then(Value::as_str) {
                        accumulated.arguments.push_str(arguments);
                    }
                }
            }
        }
        Ok(events)
    }

    fn finish(self) -> Result<(LlmResponse, Vec<StreamEvent>)> {
        let mut tool_calls = Vec::new();
        let mut events = Vec::new();
        for (_, call) in self.calls {
            let arguments = if call.arguments.trim().is_empty() {
                json!({})
            } else {
                serde_json::from_str(&call.arguments).map_err(|error| {
                    LlmError::Protocol(format!("invalid streamed tool arguments: {error}"))
                })?
            };
            let call = ToolCall::new(call.id, call.name, arguments);
            events.push(StreamEvent::ToolCall { call: call.clone() });
            tool_calls.push(call);
        }
        events.push(StreamEvent::Usage {
            usage: self.usage.clone(),
        });
        events.push(StreamEvent::Done);
        let duration = self.started.elapsed().as_secs_f64();
        let tokens_per_second = match (self.first_token, self.usage.completion_tokens) {
            (Some(first), Some(tokens)) if tokens > 0 => {
                let elapsed = first.elapsed().as_secs_f64();
                (elapsed > 0.0).then_some(tokens as f64 / elapsed)
            }
            _ => None,
        };
        let response = LlmResponse {
            content: self.content,
            reasoning: None,
            tool_calls,
            finish_reason: self.finish_reason,
            usage: self.usage,
            metrics: ResponseMetrics {
                duration_ms: (duration * 1000.0) as u64,
                ttft_ms: self
                    .first_token
                    .map(|first| first.duration_since(self.started).as_millis() as u64),
                tokens_per_second,
            },
        };
        Ok((response, events))
    }
}

async fn send_event(events: &Option<async_channel::Sender<StreamEvent>>, event: StreamEvent) {
    if let Some(events) = events {
        let _ = events.send(event).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ApiKey, OpenAiConfig, Role};

    #[test]
    fn config_redacts_credentials() {
        let config = OpenAiConfig::new("https://example.test/v1", "model", "secret-key").unwrap();
        let debug = format!("{config:?}");
        assert!(!debug.contains("secret-key"));
        assert!(debug.contains("[REDACTED]"));
        assert_eq!(config.api_key.expose(), "secret-key");
        let optional =
            OpenAiConfig::new_with_optional_key("http://127.0.0.1:11434/v1", "", None).unwrap();
        let provider = OpenAiProvider::new(optional).unwrap();
        assert_eq!(provider.clean("plain error"), "plain error");
        let _ = ApiKey::new("another-secret");
    }

    #[test]
    fn parses_non_streaming_tool_calls() {
        let arguments = serde_json::to_string(&json!({"query": "AAPL"})).unwrap();
        let value = json!({
            "choices": [{
                "message": {
                    "content": null,
                    "tool_calls": [{
                        "id": "call-1",
                        "type": "function",
                        "function": {"name": "web_search", "arguments": arguments}
                    }]
                },
                "finish_reason": "tool_calls"
            }],
            "usage": {"prompt_tokens": 10, "completion_tokens": 4, "total_tokens": 14}
        });
        let response = parse_response(value, Instant::now()).unwrap();
        assert_eq!(response.tool_calls.len(), 1);
        assert_eq!(response.tool_calls[0].name, "web_search");
        assert_eq!(response.tool_calls[0].arguments["query"], "AAPL");
        assert_eq!(response.usage.total_tokens, Some(14));
    }

    #[test]
    fn parses_provider_reasoning_beside_content() {
        for key in ["reasoning_content", "reasoning"] {
            let value = json!({
                "choices": [{
                    "message": {
                        "content": "The answer",
                        key: "  First inspect earnings.  ",
                    },
                    "finish_reason": "stop"
                }]
            });
            let response = parse_response(value, Instant::now()).unwrap();
            assert_eq!(
                response.reasoning.as_deref(),
                Some("First inspect earnings."),
                "{key}"
            );
        }
        let value = json!({
            "choices": [{"message": {"content": "No reasoning", "reasoning": 7}}]
        });
        assert_eq!(
            parse_response(value, Instant::now()).unwrap().reasoning,
            None
        );
    }

    #[test]
    fn aggregates_streamed_content_and_tool_arguments() {
        let mut stream = StreamAccumulator::new(Instant::now());
        let content = json!({"choices": [{"delta": {"content": "Hello"}}]});
        let first = stream.push_line(&format!("data: {content}\n")).unwrap();
        assert_eq!(first.len(), 1);

        let full_arguments = serde_json::to_string(&json!({"query": "AAPL"})).unwrap();
        let split = full_arguments.find("AAPL").unwrap();
        let arguments = full_arguments[..split].to_string();
        let call = json!({"choices": [{"delta": {"tool_calls": [{
            "index": 0,
            "id": "c1",
            "function": {"name": "web_search", "arguments": arguments}
        }]}}]});
        stream.push_line(&format!("data: {call}\n")).unwrap();

        let fragment = full_arguments[split..].to_string();
        let call = json!({"choices": [{"delta": {"tool_calls": [{
            "index": 0,
            "function": {"arguments": fragment}
        }]}}]});
        stream.push_line(&format!("data: {call}\n")).unwrap();

        let (response, _) = stream.finish().unwrap();
        assert_eq!(response.content, "Hello");
        assert_eq!(response.tool_calls[0].arguments["query"], "AAPL");
    }

    #[test]
    fn role_serialization_is_openai_compatible() {
        assert_eq!(serde_json::to_value(Role::Tool).unwrap(), json!("tool"));
    }
}
