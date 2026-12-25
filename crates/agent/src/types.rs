use crate::AgentError;
use alpa_llm::{Message, ResponseMetrics, Usage};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

pub const DEFAULT_MAX_STEPS: usize = 12;
pub const DEFAULT_MAX_TOOL_CALLS: usize = 24;
pub const DEFAULT_MAX_DURATION: Duration = Duration::from_secs(30 * 60);

#[derive(Clone, Debug)]
pub struct AgentRequest {
    pub run_id: String,
    pub model: String,
    pub messages: Vec<Message>,
    pub max_steps: usize,
    pub max_tool_calls: usize,
    pub max_duration: Duration,
    pub max_tokens: Option<u32>,
    pub temperature: Option<f32>,
}

impl AgentRequest {
    pub fn new(
        run_id: impl Into<String>,
        model: impl Into<String>,
        messages: Vec<Message>,
    ) -> Self {
        Self {
            run_id: run_id.into(),
            model: model.into(),
            messages,
            max_steps: DEFAULT_MAX_STEPS,
            max_tool_calls: DEFAULT_MAX_TOOL_CALLS,
            max_duration: DEFAULT_MAX_DURATION,
            max_tokens: Some(4096),
            temperature: Some(0.1),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct AgentOutcome {
    pub content: String,
    pub steps: usize,
    pub tool_calls: usize,
    pub usage: Usage,
    pub metrics: ResponseMetrics,
    /// Initial prompt plus all assistant and tool messages accepted so far.
    /// Retained even when the run ends with an error.
    pub messages: Vec<Message>,
}

#[derive(Debug)]
pub struct AgentRun {
    pub outcome: AgentOutcome,
    pub error: Option<AgentError>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentEvent {
    pub run_id: String,
    pub step: usize,
    #[serde(flatten)]
    pub kind: EventKind,
}

impl AgentEvent {
    pub fn new(run_id: impl Into<String>, step: usize, kind: EventKind) -> Self {
        Self {
            run_id: run_id.into(),
            step,
            kind,
        }
    }

    pub fn message(&self) -> String {
        match &self.kind {
            EventKind::RunStarted { model } => format!("Starting research with {model}"),
            EventKind::LlmRequested { model } => format!("Requesting model {model}"),
            EventKind::LlmCompleted {
                content,
                tool_calls,
                ..
            } => {
                if *tool_calls > 0 {
                    format!("Model requested {tool_calls} tool call(s)")
                } else if content.is_empty() {
                    "Model completed".to_string()
                } else {
                    preview(content, 240)
                }
            }
            EventKind::ToolRequested { name, .. } => format!("Calling tool {name}"),
            EventKind::ToolCompleted { name, .. } => format!("Tool {name} completed"),
            EventKind::ToolFailed { name, error, .. } => format!("Tool {name} failed: {error}"),
            EventKind::Warning { message } => message.clone(),
            EventKind::RunCompleted { content } => {
                if content.is_empty() {
                    "Agent run completed".to_string()
                } else {
                    preview(content, 240)
                }
            }
            EventKind::RunFailed { error } => format!("Agent run failed: {error}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EventKind {
    RunStarted {
        model: String,
    },
    LlmRequested {
        model: String,
    },
    LlmCompleted {
        content: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reasoning: Option<String>,
        tool_calls: usize,
        usage: Usage,
        metrics: ResponseMetrics,
    },
    ToolRequested {
        call_id: String,
        name: String,
        arguments: Value,
    },
    ToolCompleted {
        call_id: String,
        name: String,
        result: Value,
    },
    ToolFailed {
        call_id: String,
        name: String,
        error: String,
    },
    Warning {
        message: String,
    },
    RunCompleted {
        content: String,
    },
    RunFailed {
        error: String,
    },
}

pub fn preview(value: &str, limit: usize) -> String {
    let mut chars = value.chars();
    let prefix = chars.by_ref().take(limit).collect::<String>();
    if chars.next().is_some() {
        format!("{prefix}…")
    } else {
        prefix
    }
}
