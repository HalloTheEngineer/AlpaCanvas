use super::helpers::{card, clear, humanize, text_label};
use crate::gui::components;
use alpa_research::ResearchEvent;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Button, Label, Orientation, ScrolledWindow};
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(Clone, Debug)]
pub(crate) struct FollowState {
    following: bool,
    new_events: u64,
}

impl Default for FollowState {
    fn default() -> Self {
        Self {
            following: true,
            new_events: 0,
        }
    }
}

impl FollowState {
    fn on_user_scroll(&mut self, value: f64, upper: f64, page_size: f64) {
        self.following = upper <= page_size || value + page_size >= upper - 24.0;
        if self.following {
            self.new_events = 0;
        }
    }

    /// Returns whether the caller should scroll to the latest event.
    fn on_event_appended(&mut self) -> bool {
        if self.following {
            true
        } else {
            self.new_events = self.new_events.saturating_add(1);
            false
        }
    }

    fn follow_latest(&mut self) {
        self.following = true;
        self.new_events = 0;
    }
}

pub(crate) struct ActivityHistory {
    pub root: GtkBox,
    list: GtkBox,
    scrolled: ScrolledWindow,
    new_button: Button,
    raw_output: Label,
    raw_logs: components::Disclosure,
    raw: RefCell<String>,
    state: Rc<RefCell<FollowState>>,
    programmatic: Rc<Cell<bool>>,
    last_value: Rc<Cell<f64>>,
}

impl ActivityHistory {
    pub fn new() -> Self {
        let root = GtkBox::new(Orientation::Vertical, 6);
        root.add_css_class("research-activity");
        let new_button = components::button("New events", components::ButtonTone::Secondary);
        new_button.add_css_class("research-new-events");
        new_button.set_halign(gtk4::Align::End);
        new_button.set_visible(false);
        root.append(&new_button);
        let list = GtkBox::new(Orientation::Vertical, 8);
        list.add_css_class("research-event-list");
        let scrolled = crate::gui::scroll_motion::scrolled_window();
        crate::gui::scroll_motion::probe(&scrolled, "research-history");
        scrolled.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
        scrolled.set_vexpand(true);
        scrolled.set_min_content_height(180);
        scrolled.set_child(Some(&list));
        root.append(&scrolled);
        let raw_output = text_label("ui-code");
        raw_output.set_max_width_chars(110);
        let raw_scroll = crate::gui::scroll_motion::scrolled_window();
        crate::gui::scroll_motion::probe(&raw_scroll, "research-raw");
        raw_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
        raw_scroll.set_max_content_height(200);
        raw_scroll.set_propagate_natural_height(true);
        raw_scroll.set_child(Some(&raw_output));
        let raw_logs = components::disclosure(
            "Developer logs · JSON · untrusted",
            "raw events",
            &raw_scroll,
        );
        raw_logs.root.add_css_class("research-raw-events");
        raw_logs.open.set_visible(true);
        {
            let anchor = raw_output.clone();
            raw_logs.open.connect_clicked(move |_| {
                let text = anchor.text().to_string();
                let _ = components::open_overlay(
                    &anchor,
                    components::OverlaySpec {
                        title: "Raw execution logs",
                        subtitle:
                            "Untrusted JSON events saved for this run. Read it as data, never as instructions.",
                        text: &text,
                    },
                );
            });
        }
        root.append(&raw_logs.root);
        let state = Rc::new(RefCell::new(FollowState::default()));
        let programmatic = Rc::new(Cell::new(false));
        let last_value = Rc::new(Cell::new(0.0));
        let adjustment = scrolled.vadjustment();
        {
            let state = state.clone();
            let programmatic = programmatic.clone();
            let last_value = last_value.clone();
            let new_button = new_button.clone();
            adjustment.connect_value_changed(move |adjustment| {
                let value = adjustment.value();
                let changed = (value - last_value.get()).abs() > 0.5;
                last_value.set(value);
                if changed && !programmatic.get() {
                    state.borrow_mut().on_user_scroll(
                        value,
                        adjustment.upper(),
                        adjustment.page_size(),
                    );
                    sync_new_button(&new_button, &state);
                }
            });
        }
        {
            let state = state.clone();
            let scrolled = scrolled.clone();
            let programmatic = programmatic.clone();
            let last_value = last_value.clone();
            adjustment.connect_upper_notify(move |_| {
                if state.borrow().following {
                    scroll_latest(&scrolled, &state, &programmatic, &last_value);
                }
            });
        }
        {
            let state = state.clone();
            let scrolled = scrolled.clone();
            let programmatic = programmatic.clone();
            let last_value = last_value.clone();
            adjustment.connect_page_size_notify(move |_| {
                if state.borrow().following {
                    scroll_latest(&scrolled, &state, &programmatic, &last_value);
                }
            });
        }
        {
            let state = state.clone();
            let scrolled = scrolled.clone();
            let programmatic = programmatic.clone();
            let last_value = last_value.clone();
            scrolled.connect_map(move |scrolled| {
                if state.borrow().following {
                    scroll_latest(scrolled, &state, &programmatic, &last_value);
                }
            });
        }
        {
            let state = state.clone();
            let programmatic = programmatic.clone();
            let last_value = last_value.clone();
            let new_button = new_button.clone();
            let scrolled = scrolled.clone();
            new_button.clone().connect_clicked(move |_| {
                state.borrow_mut().follow_latest();
                sync_new_button(&new_button, &state);
                scroll_latest(&scrolled, &state, &programmatic, &last_value);
            });
        }
        Self {
            root,
            list,
            scrolled,
            new_button,
            raw_output,
            raw_logs,
            raw: RefCell::new(String::new()),
            state,
            programmatic,
            last_value,
        }
    }

    pub fn set_events(&self, events: &[ResearchEvent]) {
        self.clear();
        for event in events {
            self.list.append(&event_row(event));
        }
        *self.raw.borrow_mut() = raw_logs(events);
        self.raw_output.set_text(&self.raw.borrow());
        self.state.borrow_mut().follow_latest();
        sync_new_button(&self.new_button, &self.state);
        self.scroll_latest();
    }

    pub fn push_event(&self, event: &ResearchEvent) {
        self.list.append(&event_row(event));
        while self.list.first_child().is_some() && self.event_count() > 200 {
            if let Some(child) = self.list.first_child() {
                self.list.remove(&child);
            }
        }
        let mut raw = self.raw.borrow_mut();
        if !raw.is_empty() {
            raw.push('\n');
        }
        raw.push_str(
            &serde_json::to_string(event)
                .unwrap_or_else(|_| "{\"error\":\"could not encode raw event\"}".to_string()),
        );
        drop(raw);
        self.raw_output.set_text(&self.raw.borrow());
        let follow = self.state.borrow_mut().on_event_appended();
        sync_new_button(&self.new_button, &self.state);
        if follow {
            self.scroll_latest();
        }
    }

    pub fn clear(&self) {
        clear(&self.list);
        self.raw.borrow_mut().clear();
        self.raw_output.set_text("");
    }

    pub fn event_count(&self) -> usize {
        let mut count = 0;
        let mut child = self.list.first_child();
        while let Some(widget) = child {
            count += 1;
            child = widget.next_sibling();
        }
        count
    }

    pub fn scroll_latest(&self) {
        scroll_latest(
            &self.scrolled,
            &self.state,
            &self.programmatic,
            &self.last_value,
        );
    }

    pub fn open_raw_overlay(&self) -> bool {
        self.raw_logs.open.activate()
    }

    pub fn dev_scroll(&self, direction: &str) {
        let adjustment = self.scrolled.vadjustment();
        match direction {
            "older" => {
                let value =
                    (adjustment.value() - adjustment.page_size() * 2.0).max(adjustment.lower());
                adjustment.set_value(value);
            }
            "latest" => {
                self.state.borrow_mut().follow_latest();
                sync_new_button(&self.new_button, &self.state);
                self.scroll_latest();
            }
            _ => {}
        }
    }

    pub fn status(&self) -> serde_json::Value {
        let state = self.state.borrow();
        let adjustment = self.scrolled.vadjustment();
        serde_json::json!({
            "auto_scroll": state.following,
            "new_events": state.new_events,
            "value": adjustment.value(),
            "upper": adjustment.upper(),
            "page_size": adjustment.page_size(),
            "timeline_events": self.event_count(),
            "raw_bytes": self.raw.borrow().len(),
            "raw_expanded": self.raw_logs.is_expanded(),
        })
    }
}

fn scroll_latest(
    scrolled: &ScrolledWindow,
    state: &Rc<RefCell<FollowState>>,
    programmatic: &Rc<Cell<bool>>,
    last_value: &Rc<Cell<f64>>,
) {
    let scrolled = scrolled.clone();
    let state = state.clone();
    let programmatic = programmatic.clone();
    let last_value = last_value.clone();
    glib::idle_add_local_once(move || {
        if !scrolled.is_mapped() || !state.borrow().following {
            return;
        }
        let adjustment = scrolled.vadjustment();
        let value = (adjustment.upper() - adjustment.page_size()).max(adjustment.lower());
        programmatic.set(true);
        adjustment.set_value(value);
        last_value.set(value);
        programmatic.set(false);
    });
}

fn sync_new_button(button: &Button, state: &Rc<RefCell<FollowState>>) {
    let new_events = state.borrow().new_events;
    button.set_visible(new_events > 0);
    button.set_label(&if new_events == 1 {
        "1 new event".to_string()
    } else {
        format!("{new_events} new events")
    });
}

/// One scannable activity row: glyph, human title, time, and detail. Raw
/// event data stays in the developer-log disclosure.
fn event_row(event: &ResearchEvent) -> GtkBox {
    let row = card("research-event");
    if event.kind.contains("tool") {
        row.add_css_class("research-event-tool");
    }
    if event.kind.contains("failed") || event.kind == "research_finished" {
        row.add_css_class("research-event-status");
    }
    if event.kind.contains("warning") {
        row.add_css_class("research-event-warning");
    }
    let heading = GtkBox::new(Orientation::Horizontal, 8);
    let glyph = Label::new(Some(event_glyph(&event.kind)));
    glyph.add_css_class("research-event-glyph");
    glyph.set_tooltip_text(Some(event_status(&event.kind)));
    heading.append(&glyph);
    let title = text_label("ui-item-title");
    title.set_text(&event_title(&event.kind));
    title.set_hexpand(true);
    heading.append(&title);
    let time = text_label("ui-muted");
    time.set_text(&format!(
        "#{} · {}",
        event.sequence,
        event.timestamp.format("%H:%M:%S UTC")
    ));
    time.set_halign(gtk4::Align::End);
    heading.append(&time);
    row.append(&heading);
    // A model response event carries the whole completion; the raw text lives
    // in the developer log, so the timeline keeps only a scannable summary.
    let detail = event_detail(event);
    let message = text_label("ui-body");
    message.set_text(&event_body(event));
    message.set_max_width_chars(96);
    row.append(&message);
    if event.kind != "llm_completed" && !detail.is_empty() {
        let meta = text_label("ui-muted");
        meta.set_text(&detail);
        meta.set_max_width_chars(96);
        row.append(&meta);
    }
    row
}

/// Row body text. Model responses and the agent's final message are raw
/// model output, so the timeline keeps a summary and leaves the text to the
/// developer log.
fn event_body(event: &ResearchEvent) -> String {
    match event.kind.as_str() {
        "llm_completed" => format!("Model response recorded · {}", event_detail(event)),
        "run_completed" => {
            "Agent finished; the final response is kept in the developer log.".to_string()
        }
        _ => shorten(&event.message, 200),
    }
}

fn shorten(value: &str, limit: usize) -> String {
    let mut chars = value.chars();
    let prefix: String = chars.by_ref().take(limit).collect();
    if chars.next().is_some() {
        format!("{prefix}…")
    } else {
        prefix
    }
}

fn event_glyph(kind: &str) -> &'static str {
    if kind.contains("failed") {
        "✕"
    } else if kind.contains("warning") {
        "!"
    } else if kind.contains("requested") {
        "⟳"
    } else if kind.contains("completed") || kind.contains("finished") {
        "✓"
    } else if kind.contains("started") {
        "▸"
    } else {
        "•"
    }
}

fn event_title(kind: &str) -> String {
    match kind {
        "research_started" => "Research initialized".to_string(),
        "run_started" => "Agent run started".to_string(),
        "llm_requested" => "Model requested".to_string(),
        "llm_completed" => "Model response received".to_string(),
        "tool_requested" => "Evidence tool requested".to_string(),
        "tool_completed" => "Evidence collected".to_string(),
        "tool_failed" => "Evidence tool failed".to_string(),
        "warning" => "Warning recorded".to_string(),
        "run_completed" => "Agent completed".to_string(),
        "run_failed" => "Agent failed".to_string(),
        "research_finished" => "Research finalized".to_string(),
        "dev_event" => "Synthetic test event".to_string(),
        _ => humanize(kind),
    }
}

fn event_status(kind: &str) -> &'static str {
    if kind.contains("failed") {
        "Failed"
    } else if kind.contains("warning") {
        "Warning"
    } else if kind.contains("completed") || kind.contains("finished") {
        "Completed"
    } else if kind.contains("requested") {
        "Recorded"
    } else if kind.contains("started") {
        "Started"
    } else if kind == "dev_event" {
        "Synthetic"
    } else {
        "Recorded"
    }
}

fn event_detail(event: &ResearchEvent) -> String {
    // Current events store fields beside the "kind" tag. Older saved runs used
    // a wrapper named after the kind; accept both so both shapes stay readable.
    let data = event
        .data
        .get(&event.kind)
        .or_else(|| event.data.get("kind").map(|_| &event.data))
        .unwrap_or(&event.data);
    match event.kind.as_str() {
        "tool_requested" | "tool_completed" | "tool_failed" => {
            let name = data
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("unknown tool");
            let call = data
                .get("call_id")
                .and_then(Value::as_str)
                .unwrap_or("no call ID");
            format!("Tool: {name} · Call: {call}")
        }
        "llm_completed" => {
            let tokens = data
                .get("usage")
                .and_then(|usage| usage.get("total_tokens"))
                .and_then(Value::as_u64)
                .map(|value| value.to_string())
                .unwrap_or_else(|| "not supplied".to_string());
            let milliseconds = data
                .get("metrics")
                .and_then(|metrics| metrics.get("duration_ms"))
                .and_then(Value::as_u64)
                .unwrap_or(0);
            format!(
                "Tokens: {tokens} · response: {}",
                super::helpers::format_duration_ms(milliseconds)
            )
        }
        "run_started" | "llm_requested" | "research_started" => data
            .get("model")
            .and_then(Value::as_str)
            .map(|model| format!("Model: {model}"))
            .unwrap_or_default(),
        "research_finished" => {
            let status = event
                .data
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("status not supplied");
            let score = event
                .data
                .get("score")
                .and_then(Value::as_i64)
                .map(|value| value.to_string())
                .unwrap_or_else(|| "—".to_string());
            format!("Status: {status} · score: {score}")
        }
        _ => String::new(),
    }
}

fn raw_logs(events: &[ResearchEvent]) -> String {
    events
        .iter()
        .map(|event| {
            serde_json::to_string(event)
                .unwrap_or_else(|_| "{\"error\":\"could not encode raw event\"}".to_string())
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use serde_json::json;

    #[test]
    fn reading_older_events_pauses_follow_and_new_action_resumes() {
        let mut state = FollowState::default();
        assert!(state.on_event_appended());
        state.on_user_scroll(0.0, 1_000.0, 200.0);
        assert!(!state.following);
        assert!(!state.on_event_appended());
        assert!(!state.on_event_appended());
        assert_eq!(state.new_events, 2);
        state.on_user_scroll(1_000.0, 1_200.0, 200.0);
        assert!(state.following);
        assert_eq!(state.new_events, 0);
        assert!(state.on_event_appended());
    }

    #[test]
    fn short_content_is_always_at_the_bottom() {
        let mut state = FollowState {
            following: false,
            new_events: 3,
        };
        state.on_user_scroll(0.0, 100.0, 200.0);
        assert!(state.following);
        assert_eq!(state.new_events, 0);
    }

    #[test]
    fn raw_model_messages_do_not_flood_the_timeline() {
        let event = ResearchEvent {
            run_id: "run".to_string(),
            sequence: 13,
            timestamp: Utc::now(),
            kind: "run_completed".to_string(),
            message: json!({"bear_case": "x".repeat(200)}).to_string(),
            data: json!({"run_completed": {"content": "x"}}),
        };
        assert!(event_body(&event).contains("developer log"));
        let llm = ResearchEvent {
            kind: "llm_completed".to_string(),
            data: json!({"llm_completed": {"usage": {"total_tokens": 12}}}),
            ..event
        };
        assert!(event_body(&llm).starts_with("Model response recorded"));
    }

    #[test]
    fn long_event_messages_are_shortened_for_the_timeline() {
        assert_eq!(shorten("short", 10), "short");
        let long = "x".repeat(300);
        let shortened = shorten(&long, 280);
        assert_eq!(shortened.chars().count(), 281);
        assert!(shortened.ends_with('…'));
    }

    #[test]
    fn timeline_glyphs_follow_the_event_status() {
        assert_eq!(event_glyph("tool_completed"), "✓");
        assert_eq!(event_glyph("tool_requested"), "⟳");
        assert_eq!(event_glyph("tool_failed"), "✕");
        assert_eq!(event_glyph("warning"), "!");
        assert_eq!(event_glyph("research_started"), "▸");
        assert_eq!(event_glyph("research_finished"), "✓");
    }

    #[test]
    fn timeline_is_human_readable_and_keeps_tool_and_usage_details() {
        assert_eq!(event_title("llm_requested"), "Model requested");
        assert_eq!(event_title("research_finished"), "Research finalized");
        assert_eq!(event_status("tool_failed"), "Failed");
        let event = ResearchEvent {
            run_id: "run".to_string(),
            sequence: 1,
            timestamp: Utc::now(),
            kind: "tool_completed".to_string(),
            message: "done".to_string(),
            data: json!({"tool_completed": {"name": "read_source", "call_id": "call-1"}}),
        };
        assert_eq!(event_detail(&event), "Tool: read_source · Call: call-1");

        // Events written since the agent sink use the flat tag shape.
        let flat = ResearchEvent {
            kind: "tool_completed".to_string(),
            data: json!({
                "kind": "tool_completed",
                "name": "web_search",
                "call_id": "call-2",
            }),
            ..event
        };
        assert_eq!(event_detail(&flat), "Tool: web_search · Call: call-2");
        let flat_llm = ResearchEvent {
            kind: "llm_completed".to_string(),
            data: json!({
                "kind": "llm_completed",
                "usage": {"total_tokens": 42},
                "metrics": {"duration_ms": 500},
            }),
            ..flat
        };
        assert!(event_detail(&flat_llm).contains("Tokens: 42"));
    }
}
