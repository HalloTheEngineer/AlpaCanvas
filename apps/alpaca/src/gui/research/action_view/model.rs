//! Pure grouping and summaries for the research execution log.

use alpa_research::ResearchEvent;
use chrono::{DateTime, Utc};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ActionKind {
    Model,
    Tool,
    Warning,
    Status,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ActionStatus {
    Ok,
    Failed,
    Pending,
    Info,
}

#[derive(Clone, Debug)]
pub(crate) struct ActionStep {
    pub step: Option<u64>,
    pub items: Vec<ActionItem>,
}

#[derive(Clone, Debug)]
pub(crate) struct ActionItem {
    pub timestamp: DateTime<Utc>,
    pub kind: ActionKind,
    pub status: ActionStatus,
    pub title: String,
    pub summary: String,
    pub body: ActionBody,
}

#[derive(Clone, Debug)]
pub(crate) enum ActionBody {
    Model {
        reasoning: Option<String>,
        content: String,
        tool_calls: usize,
    },
    Tool {
        call_id: String,
        arguments: String,
        result: Option<ToolResult>,
        error: Option<String>,
    },
    Text(String),
}

#[derive(Clone, Debug)]
pub(crate) enum ToolResult {
    Search {
        rows: Vec<SearchRow>,
        warnings: Vec<String>,
    },
    Read {
        title: String,
        url: String,
        source: String,
        content: String,
        warnings: Vec<String>,
    },
    Json(String),
}

#[derive(Clone, Debug)]
pub(crate) struct SearchRow {
    pub title: String,
    pub url: String,
    pub source: String,
    pub snippet: String,
}

/// Group events by agent step and stitch each tool call to its result.
pub(crate) fn build(events: &[ResearchEvent]) -> Vec<ActionStep> {
    let mut steps = Vec::new();
    let mut calls: HashMap<String, (usize, usize)> = HashMap::new();

    for event in events {
        let step = event_step(event);
        let group_index = ensure_group(&mut steps, step);
        match event.kind.as_str() {
            "llm_completed" => {
                steps[group_index].items.push(model_item(
                    event,
                    "Model output",
                    ActionStatus::Info,
                ));
            }
            "run_completed" => {
                steps[group_index].items.push(model_item(
                    event,
                    "Final response",
                    ActionStatus::Ok,
                ));
            }
            "tool_requested" => {
                let call_id = text(&event.data, "call_id").unwrap_or_default();
                let name = text(&event.data, "name").unwrap_or_else(|| "tool".to_string());
                let arguments = event.data.get("arguments").cloned().unwrap_or(Value::Null);
                let summary = argument_summary(&name, &arguments);
                let item = tool_item(
                    event,
                    &name,
                    &call_id,
                    &arguments,
                    summary,
                    ActionStatus::Pending,
                    None,
                    None,
                );
                let index = steps[group_index].items.len();
                steps[group_index].items.push(item);
                calls.insert(call_id, (group_index, index));
            }
            "research_started" => {
                let model = text(&event.data, "model").unwrap_or_else(|| "model".to_string());
                let horizon = event
                    .data
                    .get("horizon_days")
                    .and_then(value_u64)
                    .map(|days| format!(" · {days}-day horizon"))
                    .unwrap_or_default();
                steps[group_index].items.push(status_item(
                    event,
                    "Research started",
                    &format!("{model}{horizon}"),
                    ActionStatus::Info,
                ));
            }
            "research_finished" => {
                steps[group_index].items.push(status_item(
                    event,
                    "Research finished",
                    &event.message,
                    ActionStatus::Ok,
                ));
            }
            "run_failed" => {
                let error = text(&event.data, "error").unwrap_or_else(|| event.message.clone());
                steps[group_index].items.push(status_item(
                    event,
                    "Agent failed",
                    &error,
                    ActionStatus::Failed,
                ));
            }
            "warning" => {
                let message = text(&event.data, "message").unwrap_or_else(|| event.message.clone());
                steps[group_index].items.push(ActionItem {
                    timestamp: event.timestamp,
                    kind: ActionKind::Warning,
                    status: ActionStatus::Info,
                    title: "Warning".to_string(),
                    summary: message.clone(),
                    body: ActionBody::Text(message),
                });
            }
            _ => {}
        }
    }

    // Completions arrive after every request in a step, so a second pass keeps
    // the original request order while attaching results.
    for event in events {
        if event.kind != "tool_completed" && event.kind != "tool_failed" {
            continue;
        }
        let call_id = text(&event.data, "call_id").unwrap_or_default();
        let name = text(&event.data, "name").unwrap_or_else(|| "tool".to_string());
        if let Some((group, index)) = calls.get(&call_id).copied() {
            let item = &mut steps[group].items[index];
            apply_tool_result(item, &name, event);
        } else {
            let group_index = ensure_group(&mut steps, event_step(event));
            let item = tool_item(
                event,
                &name,
                &call_id,
                &Value::Null,
                String::new(),
                ActionStatus::Pending,
                None,
                None,
            );
            let index = steps[group_index].items.len();
            steps[group_index].items.push(item);
            apply_tool_result(&mut steps[group_index].items[index], &name, event);
        }
    }

    steps
}

fn ensure_group(steps: &mut Vec<ActionStep>, step: Option<u64>) -> usize {
    if steps.last().is_none_or(|group| group.step != step) {
        steps.push(ActionStep {
            step,
            items: Vec::new(),
        });
    }
    steps.len() - 1
}

fn event_step(event: &ResearchEvent) -> Option<u64> {
    event.data.get("step").and_then(value_u64)
}

fn model_item(event: &ResearchEvent, title: &str, status: ActionStatus) -> ActionItem {
    let tokens = event
        .data
        .get("usage")
        .and_then(|usage| usage.get("total_tokens"))
        .and_then(value_u64);
    let duration_ms = event
        .data
        .get("metrics")
        .and_then(|metrics| metrics.get("duration_ms"))
        .and_then(value_u64);
    let summary = match (tokens, duration_ms) {
        (Some(tokens), Some(duration)) => {
            format!(
                "{tokens} tokens · {}",
                super::super::helpers::format_duration_ms(duration)
            )
        }
        (Some(tokens), None) => format!("{tokens} tokens"),
        (None, Some(duration)) => super::super::helpers::format_duration_ms(duration),
        (None, None) => "token usage not supplied".to_string(),
    };
    ActionItem {
        timestamp: event.timestamp,
        kind: ActionKind::Model,
        status,
        title: title.to_string(),
        summary,
        body: ActionBody::Model {
            reasoning: text(&event.data, "reasoning"),
            content: text(&event.data, "content").unwrap_or_default(),
            tool_calls: event
                .data
                .get("tool_calls")
                .and_then(value_u64)
                .unwrap_or(0) as usize,
        },
    }
}

#[allow(clippy::too_many_arguments)]
fn tool_item(
    event: &ResearchEvent,
    name: &str,
    call_id: &str,
    arguments: &Value,
    summary: String,
    status: ActionStatus,
    result: Option<ToolResult>,
    error: Option<String>,
) -> ActionItem {
    ActionItem {
        timestamp: event.timestamp,
        kind: ActionKind::Tool,
        status,
        title: name.to_string(),
        summary,
        body: ActionBody::Tool {
            call_id: call_id.to_string(),
            arguments: if arguments.is_null() {
                String::new()
            } else {
                pretty_json(arguments)
            },
            result,
            error,
        },
    }
}

fn status_item(
    event: &ResearchEvent,
    title: &str,
    summary: &str,
    status: ActionStatus,
) -> ActionItem {
    ActionItem {
        timestamp: event.timestamp,
        kind: ActionKind::Status,
        status,
        title: title.to_string(),
        summary: summary.to_string(),
        body: ActionBody::Text(summary.to_string()),
    }
}

fn apply_tool_result(item: &mut ActionItem, name: &str, event: &ResearchEvent) {
    let ActionBody::Tool { result, error, .. } = &mut item.body else {
        return;
    };
    if event.kind == "tool_failed" {
        let message = text(&event.data, "error").unwrap_or_else(|| event.message.clone());
        *error = Some(message);
        item.status = ActionStatus::Failed;
        item.summary = error_summary(error.as_deref().unwrap_or("failed"));
        return;
    }
    let value = event.data.get("result").cloned().unwrap_or(Value::Null);
    let parsed = parse_tool_result(name, &value);
    item.summary = result_summary(&parsed);
    *result = Some(parsed);
    item.status = ActionStatus::Ok;
}

fn error_summary(error: &str) -> String {
    truncate(error, 90).0
}

fn parse_tool_result(name: &str, value: &Value) -> ToolResult {
    if name == "web_search" {
        if let Some(rows) = value.get("results").and_then(Value::as_array) {
            return ToolResult::Search {
                rows: rows
                    .iter()
                    .map(|row| SearchRow {
                        title: text(row, "title").unwrap_or_else(|| "Untitled result".to_string()),
                        url: text(row, "url").unwrap_or_default(),
                        source: text(row, "source").unwrap_or_default(),
                        snippet: text(row, "snippet").unwrap_or_default(),
                    })
                    .collect(),
                warnings: string_list(value.get("warnings")),
            };
        }
    }
    if name == "read_source" {
        if let Some(content) = text(value, "content") {
            return ToolResult::Read {
                title: text(value, "title").unwrap_or_else(|| "Read source".to_string()),
                url: text(value, "url").unwrap_or_default(),
                source: text(value, "source").unwrap_or_default(),
                content,
                warnings: string_list(value.get("warnings")),
            };
        }
    }
    ToolResult::Json(pretty_json(value))
}

fn result_summary(result: &ToolResult) -> String {
    match result {
        ToolResult::Search { rows, .. } => match rows.len() {
            1 => "1 result".to_string(),
            count => format!("{count} results"),
        },
        ToolResult::Read { content, .. } => format!("{} characters read", content.chars().count()),
        ToolResult::Json(_) => "completed".to_string(),
    }
}

fn argument_summary(name: &str, arguments: &Value) -> String {
    let keys: &[&str] = match name {
        "web_search" => &["query"],
        "read_source" => &["url", "evidence_id", "title"],
        _ => &["query", "url", "symbol", "evidence_id", "path"],
    };
    for key in keys {
        if let Some(value) = arguments.get(*key).and_then(Value::as_str) {
            if !value.trim().is_empty() {
                return truncate(value.trim(), 90).0;
            }
        }
    }
    let compact = arguments.to_string();
    if compact == "null" || compact == "{}" {
        String::new()
    } else {
        truncate(&compact, 90).0
    }
}

/// Cheap counts for dev status and the Details summary. This deliberately
/// avoids building the full view, which clones every tool result.
pub(crate) fn status_json(events: &[ResearchEvent]) -> Value {
    let mut steps = std::collections::BTreeSet::new();
    let mut calls = std::collections::HashSet::new();
    let mut tools = Vec::new();
    let mut tool_calls = 0_usize;
    let mut model_responses = 0_usize;
    let mut reasoning = false;
    for event in events {
        if let Some(step) = event_step(event) {
            steps.insert(step);
        }
        match event.kind.as_str() {
            "llm_completed" => {
                model_responses += 1;
                reasoning |= text(&event.data, "reasoning").is_some();
            }
            "run_completed" => model_responses += 1,
            "tool_requested" => {
                tool_calls += 1;
                if let Some(name) = text(&event.data, "name") {
                    tools.push(name);
                }
                if let Some(call) = text(&event.data, "call_id") {
                    calls.insert(call);
                }
            }
            "tool_completed" | "tool_failed" => {
                if let Some(call) = text(&event.data, "call_id") {
                    if !calls.contains(&call) {
                        tool_calls += 1;
                    }
                } else {
                    tool_calls += 1;
                }
                if let Some(name) = text(&event.data, "name") {
                    tools.push(name);
                }
            }
            _ => {}
        }
    }
    tools.sort();
    tools.dedup();
    serde_json::json!({
        "events": events.len(),
        "steps": steps.len(),
        "tool_calls": tool_calls,
        "model_responses": model_responses,
        "reasoning": reasoning,
        "tools": tools,
    })
}

pub(crate) fn truncate(value: &str, limit: usize) -> (String, bool) {
    let mut chars = value.chars();
    let prefix: String = chars.by_ref().take(limit).collect();
    (prefix, chars.next().is_some())
}

fn text(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn string_list(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn value_u64(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_i64().and_then(|value| u64::try_from(value).ok()))
        .or_else(|| value.as_str().and_then(|value| value.parse().ok()))
}

fn pretty_json(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn event(kind: &str, data: Value, step: Option<u64>) -> ResearchEvent {
        let mut data = data;
        if let Some(step) = step {
            data["step"] = json!(step);
        }
        ResearchEvent {
            run_id: "run".to_string(),
            sequence: 1,
            timestamp: Utc::now(),
            kind: kind.to_string(),
            message: String::new(),
            data,
        }
    }

    #[test]
    fn groups_steps_and_pairs_tool_results() {
        let events = vec![
            event(
                "llm_completed",
                json!({"content": "Thinking", "reasoning": "Plan", "tool_calls": 1}),
                Some(1),
            ),
            event(
                "tool_requested",
                json!({"call_id": "c1", "name": "web_search", "arguments": {"query": "AAPL"}}),
                Some(1),
            ),
            event(
                "tool_completed",
                json!({"call_id": "c1", "name": "web_search", "result": {"results": [{"title": "Apple", "url": "https://example.com", "source": "Example", "snippet": "S"}]}}),
                Some(1),
            ),
            event(
                "llm_completed",
                json!({"content": "Done", "tool_calls": 0}),
                Some(2),
            ),
        ];
        let steps = build(&events);
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0].items.len(), 2);
        let tool = &steps[0].items[1];
        assert_eq!(tool.status, ActionStatus::Ok);
        assert_eq!(tool.summary, "1 result");
        let ActionBody::Tool {
            result: Some(ToolResult::Search { rows, .. }),
            ..
        } = &tool.body
        else {
            panic!("expected search result");
        };
        assert_eq!(rows[0].title, "Apple");
        assert!(
            matches!(&steps[1].items[0].body, ActionBody::Model { content, .. } if content == "Done")
        );
    }

    #[test]
    fn keeps_provider_reasoning_only_when_present() {
        let with = build(&[event(
            "llm_completed",
            json!({"content": "x", "reasoning": "  plan  "}),
            Some(1),
        )]);
        assert!(
            matches!(&with[0].items[0].body, ActionBody::Model { reasoning: Some(value), .. } if value == "plan")
        );
        let without = build(&[event("llm_completed", json!({"content": "x"}), Some(1))]);
        assert!(matches!(
            &without[0].items[0].body,
            ActionBody::Model {
                reasoning: None,
                ..
            }
        ));
    }

    #[test]
    fn failed_tools_and_standalone_results_are_kept() {
        let events = vec![
            event(
                "tool_requested",
                json!({"call_id": "c1", "name": "read_source", "arguments": {"url": "https://example.com"}}),
                Some(1),
            ),
            event(
                "tool_failed",
                json!({"call_id": "c1", "name": "read_source", "error": "blocked"}),
                Some(1),
            ),
            event(
                "tool_completed",
                json!({"call_id": "c2", "name": "web_search", "result": {"results": []}}),
                Some(2),
            ),
        ];
        let steps = build(&events);
        assert_eq!(steps[0].items[0].status, ActionStatus::Failed);
        assert_eq!(steps[1].items[0].title, "web_search");
        assert_eq!(steps[1].items[0].status, ActionStatus::Ok);
    }

    #[test]
    fn status_counts_and_truncation_are_reported() {
        let events = vec![
            event(
                "llm_completed",
                json!({"content": "x", "tool_calls": 1}),
                Some(1),
            ),
            event(
                "tool_requested",
                json!({"call_id": "c1", "name": "web_search", "arguments": {"query": "q"}}),
                Some(1),
            ),
            event(
                "tool_completed",
                json!({"call_id": "c1", "name": "web_search", "result": {"results": []}}),
                Some(1),
            ),
        ];
        let status = status_json(&events);
        assert_eq!(status["tool_calls"], 1);
        assert_eq!(status["model_responses"], 1);
        assert_eq!(status["tools"][0], "web_search");
        assert_eq!(truncate("abcdef", 4), ("abcd".to_string(), true));
        assert_eq!(truncate("abc", 4), ("abc".to_string(), false));
    }
}
