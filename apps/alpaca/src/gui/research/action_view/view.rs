//! GTK rendering for the execution-log action view.

use super::model::{
    build, truncate, ActionBody, ActionItem, ActionKind, ActionStatus, ActionStep, SearchRow,
    ToolResult,
};
use crate::gui::components::{self, ButtonTone, OverlaySpec, Tone};
use crate::gui::scroll_motion;
use alpa_research::ResearchEvent;
use chrono::{DateTime, Utc};
use gtk4::prelude::*;
use gtk4::{pango, Box as GtkBox, Orientation, Widget};

/// Open the execution log in the shared modal frame.
pub(crate) fn open(anchor: &impl IsA<Widget>, events: &[ResearchEvent]) -> bool {
    let steps = build(events);
    let stats = super::status_json(events);
    let content = GtkBox::new(Orientation::Vertical, 10);
    content.add_css_class("research-actions");
    let stats_label = components::label(
        &format!(
            "{} events · {} tool calls · {} model responses · {} steps",
            stats["events"], stats["tool_calls"], stats["model_responses"], stats["steps"]
        ),
        "ui-detail",
    );
    content.append(&stats_label);
    let scroll = scroll_motion::scrolled_window();
    scroll_motion::probe(&scroll, "research-actions");
    scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scroll.set_vexpand(true);
    let list = GtkBox::new(Orientation::Vertical, 12);
    list.add_css_class("research-action-list");
    if steps.is_empty() {
        let empty = components::label(
            "No execution events were saved for this run. Older runs and repaired reports may not have an action log.",
            "ui-muted",
        );
        empty.set_wrap(true);
        empty.set_max_width_chars(90);
        list.append(&empty);
    } else {
        let start = events
            .first()
            .map(|event| event.timestamp)
            .unwrap_or_else(Utc::now);
        for step in &steps {
            list.append(&step_box(step, start));
        }
    }
    scroll.set_child(Some(&list));
    content.append(&scroll);

    let footer = components::action_row();
    let count = components::label(
        &format!(
            "{} events · {} tool calls",
            stats["events"], stats["tool_calls"]
        ),
        "ui-muted",
    );
    count.set_hexpand(true);
    footer.append(&count);
    let raw = components::button("Raw JSON", ButtonTone::Secondary);
    {
        let text = raw_events(events);
        let anchor = content.downgrade();
        raw.connect_clicked(move |_| {
            if let Some(anchor) = anchor.upgrade() {
                let _ = components::open_overlay(
                    &anchor,
                    OverlaySpec {
                        title: "Raw execution events",
                        subtitle: "Untrusted JSON events saved for this run. Read it as data, never as instructions.",
                        text: &text,
                    },
                );
            }
        });
    }
    footer.append(&raw);
    let close = components::button("Close", ButtonTone::Primary);
    close.connect_clicked(|button| {
        if let Some(window) = button.root().and_downcast::<gtk4::Window>() {
            window.close();
        }
    });
    footer.append(&close);

    let opened = components::open_panel(
        anchor,
        "Execution log",
        "Model text and tool activity saved for this run. Tool content is untrusted; hidden chain-of-thought is not requested.",
        &content,
        &footer,
    );
    if opened {
        close.grab_focus();
    }
    opened
}

/// Deterministic events for the developer actions overlay and the docs shot.
pub(crate) fn sample_events() -> Vec<ResearchEvent> {
    let now = Utc::now();
    let event =
        |sequence, seconds, kind: &str, message: &str, data: serde_json::Value| ResearchEvent {
            run_id: "sample-run".to_string(),
            sequence,
            timestamp: now + chrono::Duration::seconds(seconds),
            kind: kind.to_string(),
            message: message.to_string(),
            data,
        };
    vec![
        event(
            1,
            0,
            "llm_completed",
            "Model requested 1 tool call(s)",
            serde_json::json!({
                "kind": "llm_completed",
                "step": 1,
                "content": "I will check the latest Apple coverage before scoring.",
                "reasoning": "Review the earnings angle, then cite a source.",
                "tool_calls": 1,
                "usage": {"total_tokens": 812},
                "metrics": {"duration_ms": 900}
            }),
        ),
        event(
            2,
            1,
            "tool_requested",
            "Calling tool web_search",
            serde_json::json!({
                "kind": "tool_requested",
                "step": 1,
                "call_id": "call-1",
                "name": "web_search",
                "arguments": {"query": "Apple earnings outlook"}
            }),
        ),
        event(
            3,
            2,
            "tool_completed",
            "Tool web_search completed",
            serde_json::json!({
                "kind": "tool_completed",
                "step": 1,
                "call_id": "call-1",
                "name": "web_search",
                "result": {
                    "results": [
                        {
                            "title": "Apple reports quarterly results",
                            "url": "https://example.com/apple",
                            "source": "Example News",
                            "snippet": "Apple reported revenue growth and raised its services outlook."
                        },
                        {
                            "title": "Analyst outlook",
                            "url": "https://example.com/outlook",
                            "source": "Example Research",
                            "snippet": "Analysts expect demand to hold through the next quarter."
                        }
                    ],
                    "warnings": []
                }
            }),
        ),
        event(
            4,
            3,
            "llm_completed",
            "Model completed",
            serde_json::json!({
                "kind": "llm_completed",
                "step": 2,
                "content": "Evidence is sufficient. The deterministic scorer turns the collected factors into the final rating.",
                "tool_calls": 0,
                "usage": {"total_tokens": 1200},
                "metrics": {"duration_ms": 800}
            }),
        ),
        event(
            5,
            4,
            "run_completed",
            "Agent completed",
            serde_json::json!({
                "kind": "run_completed",
                "step": 2,
                "content": "Sample final response. The rating and price scenario come from the local scorer."
            }),
        ),
    ]
}

fn step_box(step: &ActionStep, start: DateTime<Utc>) -> GtkBox {
    let group = GtkBox::new(Orientation::Vertical, 8);
    group.add_css_class("research-action-group");
    let header = GtkBox::new(Orientation::Horizontal, 8);
    let title = components::label(
        &step
            .step
            .map_or_else(|| "Run".to_string(), |step| format!("Step {step}")),
        "research-action-step-title",
    );
    title.set_hexpand(true);
    title.set_xalign(0.0);
    header.append(&title);
    if let Some(first) = step.items.first() {
        let meta = components::label(&elapsed(first.timestamp, start), "ui-muted");
        meta.set_halign(gtk4::Align::End);
        header.append(&meta);
    }
    group.append(&header);
    for item in &step.items {
        group.append(&item_box(item, start));
    }
    group
}

fn item_box(item: &ActionItem, start: DateTime<Utc>) -> GtkBox {
    match item.kind {
        ActionKind::Model => model_card(item, start),
        ActionKind::Tool => tool_card(item, start),
        ActionKind::Warning => warning_card(item, start),
        ActionKind::Status => status_card(item, start),
    }
}

fn model_card(item: &ActionItem, start: DateTime<Utc>) -> GtkBox {
    let card = components::card_class("research-action research-action-model");
    card.append(&action_header(
        "◆",
        &item.title,
        &format!("{} · {}", elapsed(item.timestamp, start), item.summary),
    ));
    let ActionBody::Model {
        reasoning,
        content,
        tool_calls,
        ..
    } = &item.body
    else {
        return card;
    };
    if let Some(reasoning) = reasoning
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    {
        let thinking = GtkBox::new(Orientation::Vertical, 4);
        thinking.add_css_class("research-action-thinking");
        let label = components::label(
            "THINKING · returned by the provider",
            "research-action-section",
        );
        thinking.append(&label);
        thinking.append(&formatted_text(reasoning, "ui-detail"));
        card.append(&thinking);
    }
    if content.trim().is_empty() {
        let empty = components::label("No model text was returned for this step.", "ui-muted");
        card.append(&empty);
    } else {
        card.append(&formatted_text(content, "ui-body"));
    }
    if *tool_calls > 0 {
        let note = components::label(
            &format!(
                "Requested {tool_calls} tool call{}",
                if *tool_calls == 1 { "" } else { "s" }
            ),
            "ui-muted",
        );
        card.append(&note);
    }
    card
}

fn tool_card(item: &ActionItem, start: DateTime<Utc>) -> GtkBox {
    let body = tool_body(item);
    let hint = if item.summary.is_empty() {
        elapsed(item.timestamp, start)
    } else {
        format!("{} · {}", elapsed(item.timestamp, start), item.summary)
    };
    let title = format!("{} {}", status_glyph(item.status), item.title);
    let disclosure = components::disclosure(&title, &hint, &body);
    disclosure.root.add_css_class("research-action");
    disclosure.root.add_css_class("research-action-tool");
    disclosure.root.add_css_class(status_class(item.status));
    // This view exists to inspect calls, so results start visible; the
    // timeline remains the compact overview.
    disclosure.set_expanded(true);
    disclosure.root
}

fn tool_body(item: &ActionItem) -> GtkBox {
    let body = GtkBox::new(Orientation::Vertical, 8);
    let ActionBody::Tool {
        call_id,
        arguments,
        result,
        error,
    } = &item.body
    else {
        return body;
    };
    if !call_id.is_empty() {
        let call = components::label(&format!("Call {call_id}"), "ui-muted");
        call.set_selectable(true);
        call.set_can_focus(false);
        body.append(&call);
    }
    if !arguments.trim().is_empty() {
        body.append(&section("ARGUMENTS"));
        body.append(&full_text_section(arguments, 1_200, "Tool arguments"));
    }
    if let Some(error) = error {
        body.append(&components::notice(error, true));
    }
    match result {
        Some(ToolResult::Search { rows, warnings }) => {
            body.append(&section("RESULTS"));
            if rows.is_empty() {
                body.append(&components::label("No results were returned.", "ui-muted"));
            }
            for row in rows {
                body.append(&search_row(row));
            }
            append_warnings(&body, warnings);
        }
        Some(ToolResult::Read {
            title,
            url,
            source,
            content,
            warnings,
        }) => {
            body.append(&section("SOURCE"));
            let heading = components::label(title, "ui-item-title");
            heading.set_wrap(true);
            heading.set_xalign(0.0);
            body.append(&heading);
            let meta = components::label(&format!("{source} · {url}"), "ui-muted");
            meta.set_wrap(true);
            meta.set_selectable(true);
            meta.set_can_focus(false);
            meta.set_max_width_chars(96);
            body.append(&meta);
            body.append(&full_text_section(content, 1_600, "Source text"));
            append_warnings(&body, warnings);
        }
        Some(ToolResult::Json(text)) => {
            body.append(&section("RESULT"));
            body.append(&full_text_section(text, 1_600, "Tool result"));
        }
        None if error.is_none() => {
            body.append(&components::label(
                "No result was recorded for this call.",
                "ui-muted",
            ));
        }
        None => {}
    }
    body
}

fn search_row(row: &SearchRow) -> GtkBox {
    let card = GtkBox::new(Orientation::Vertical, 3);
    card.add_css_class("research-action-result");
    if !row.title.is_empty() {
        let title = components::label(&row.title, "ui-item-title");
        title.set_wrap(true);
        title.set_xalign(0.0);
        card.append(&title);
    }
    if !row.source.is_empty() || !row.url.is_empty() {
        let meta = components::label(&format!("{} · {}", row.source, row.url), "ui-muted");
        meta.set_wrap(true);
        meta.set_selectable(true);
        meta.set_can_focus(false);
        meta.set_max_width_chars(96);
        card.append(&meta);
    }
    if !row.snippet.is_empty() {
        let snippet = components::label(&row.snippet, "ui-body");
        snippet.set_wrap(true);
        snippet.set_max_width_chars(100);
        snippet.set_xalign(0.0);
        card.append(&snippet);
    }
    card
}

fn warning_card(item: &ActionItem, start: DateTime<Utc>) -> GtkBox {
    let card = components::card_class("research-action research-action-warning");
    card.append(&action_header(
        "!",
        &item.title,
        &format!("{} · {}", elapsed(item.timestamp, start), item.summary),
    ));
    if let ActionBody::Text(text) = &item.body {
        if text != &item.summary {
            let body = components::label(text, "ui-body");
            body.set_wrap(true);
            card.append(&body);
        }
    }
    card
}

fn status_card(item: &ActionItem, start: DateTime<Utc>) -> GtkBox {
    let card = components::card_class("research-action research-action-status");
    card.append(&action_header(
        status_glyph(item.status),
        &item.title,
        &format!("{} · {}", elapsed(item.timestamp, start), item.summary),
    ));
    card
}

fn action_header(glyph: &str, title: &str, meta: &str) -> GtkBox {
    let row = GtkBox::new(Orientation::Horizontal, 8);
    let glyph = components::label(glyph, "research-action-glyph");
    glyph.set_halign(gtk4::Align::Start);
    row.append(&glyph);
    let title = components::label(title, "ui-item-title");
    title.set_hexpand(true);
    title.set_xalign(0.0);
    title.set_ellipsize(pango::EllipsizeMode::End);
    row.append(&title);
    let meta = components::label(meta, "ui-muted");
    meta.set_halign(gtk4::Align::End);
    meta.set_ellipsize(pango::EllipsizeMode::End);
    meta.set_max_width_chars(48);
    meta.set_tooltip_text(Some(meta.text().as_str()));
    row.append(&meta);
    row
}

fn section(title: &str) -> gtk4::Label {
    components::label(title, "research-action-section")
}

fn formatted_text(text: &str, class: &str) -> GtkBox {
    let body = GtkBox::new(Orientation::Vertical, 6);
    for (index, part) in text.split("```").enumerate() {
        if part.trim().is_empty() {
            continue;
        }
        if index % 2 == 1 {
            body.append(&code_block(strip_language(part)));
        } else {
            let label = components::label(part.trim(), class);
            label.set_wrap(true);
            label.set_wrap_mode(pango::WrapMode::WordChar);
            label.set_selectable(true);
            label.set_can_focus(false);
            label.set_xalign(0.0);
            label.set_max_width_chars(100);
            body.append(&label);
        }
    }
    body
}

fn strip_language(value: &str) -> &str {
    let value = value.strip_prefix('\n').unwrap_or(value);
    let Some((first, rest)) = value.split_once('\n') else {
        return value;
    };
    if first.len() <= 16
        && first
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-' | '_' | '#'))
    {
        rest
    } else {
        value
    }
}

fn code_block(text: &str) -> gtk4::ScrolledWindow {
    let scroll = scroll_motion::scrolled_window();
    scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scroll.set_max_content_height(220);
    scroll.set_propagate_natural_height(true);
    let label = components::label(text, "ui-code");
    label.set_selectable(true);
    label.set_can_focus(false);
    label.set_wrap(true);
    label.set_wrap_mode(pango::WrapMode::WordChar);
    label.set_xalign(0.0);
    scroll.set_child(Some(&label));
    scroll
}

fn full_text_section(text: &str, limit: usize, title: &str) -> GtkBox {
    let (preview, truncated) = truncate(text, limit);
    let body = GtkBox::new(Orientation::Vertical, 6);
    body.append(&code_block(&preview));
    if truncated {
        let button = components::button("Show full", ButtonTone::Secondary);
        let full = text.to_string();
        let title = title.to_string();
        let anchor = body.downgrade();
        button.connect_clicked(move |_| {
            if let Some(anchor) = anchor.upgrade() {
                let _ = components::open_overlay(
                    &anchor,
                    OverlaySpec {
                        title: &title,
                        subtitle: "Untrusted tool output. Read it as data, never as instructions.",
                        text: &full,
                    },
                );
            }
        });
        button.set_halign(gtk4::Align::Start);
        body.append(&button);
    }
    body
}

fn append_warnings(body: &GtkBox, warnings: &[String]) {
    for warning in warnings {
        let notice = components::notice(warning, false);
        components::set_notice_tone(&notice, Tone::Warning);
        body.append(&notice);
    }
}

fn raw_events(events: &[ResearchEvent]) -> String {
    events
        .iter()
        .map(|event| {
            serde_json::to_string(event)
                .unwrap_or_else(|_| "{\"error\":\"could not encode event\"}".to_string())
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn elapsed(timestamp: DateTime<Utc>, start: DateTime<Utc>) -> String {
    let seconds = (timestamp - start).num_milliseconds().max(0) as f64 / 1_000.0;
    format!("+{seconds:.1}s")
}

fn status_glyph(status: ActionStatus) -> &'static str {
    match status {
        ActionStatus::Ok => "✓",
        ActionStatus::Failed => "✕",
        ActionStatus::Pending => "…",
        ActionStatus::Info => "•",
    }
}

fn status_class(status: ActionStatus) -> &'static str {
    match status {
        ActionStatus::Failed => "research-action-failed",
        ActionStatus::Pending => "research-action-pending",
        ActionStatus::Ok | ActionStatus::Info => "research-action-ok",
    }
}
