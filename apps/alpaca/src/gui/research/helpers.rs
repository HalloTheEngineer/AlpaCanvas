use crate::gui::components;
use crate::gui::finance;
use crate::research::ResearchMode;
use alpa_research::{
    symbol_is_valid, EvidenceKind, Rating, ResearchEvent, RunSummary, FIXTURE_MODEL,
};
use gtk4::{Box as GtkBox, DropDown, Label};
use std::cell::Cell;
use std::rc::Rc;

pub(super) fn control(label: &str, widget: &gtk4::Widget) -> GtkBox {
    components::field(label, widget)
}

pub(super) fn mode_from_dropdown(dropdown: &DropDown) -> ResearchMode {
    if dropdown.selected() == 1 {
        ResearchMode::Cloud
    } else {
        ResearchMode::Fixture
    }
}

pub(super) fn normalize_symbol(value: &str) -> Option<String> {
    let symbol = value.trim().to_ascii_uppercase();
    symbol_is_valid(&symbol).then_some(symbol)
}

pub(super) fn upsert_run(runs: &mut Vec<RunSummary>, summary: RunSummary) {
    runs.retain(|run| run.run_id != summary.run_id);
    runs.push(summary);
    runs.sort_by(|left, right| {
        right
            .created_at
            .cmp(&left.created_at)
            .then_with(|| right.run_id.cmp(&left.run_id))
    });
}

pub(super) fn is_fixture_model(model: &str) -> bool {
    model == FIXTURE_MODEL
}

pub(super) fn mode_label(model: &str) -> &'static str {
    if is_fixture_model(model) {
        "Offline fixture"
    } else {
        "Cloud + Finnhub"
    }
}

pub(super) fn format_score(score: Option<i32>) -> String {
    score.map_or_else(
        || "—".to_string(),
        |score| {
            if score > 0 {
                format!("+{score}")
            } else {
                score.to_string()
            }
        },
    )
}

pub(super) fn format_duration_ms(milliseconds: u64) -> String {
    if milliseconds < 1_000 {
        format!("{milliseconds} ms")
    } else if milliseconds < 60_000 {
        format!("{:.1} s", milliseconds as f64 / 1_000.0)
    } else {
        let seconds = milliseconds / 1_000;
        format!("{}m {:02}s", seconds / 60, seconds % 60)
    }
}

pub(super) fn evidence_kind_label(kind: EvidenceKind) -> &'static str {
    match kind {
        EvidenceKind::MarketData => "Market data",
        EvidenceKind::News => "News",
        EvidenceKind::Earnings => "Earnings",
        EvidenceKind::Filing => "Filing",
        EvidenceKind::WebSearch => "Web search",
        EvidenceKind::ModelDerived => "Model derived",
    }
}

/// Coarse phase for the execution header, derived from recorded events.
pub(super) fn phase_label(events: &[ResearchEvent]) -> &'static str {
    let mut phase = "Ready";
    let mut collected = false;
    for event in events {
        match event.kind.as_str() {
            "research_started" | "run_started" => {
                collected = false;
                phase = "Preparing";
            }
            "tool_requested" | "tool_completed" | "tool_failed" => {
                collected = true;
                phase = if tool_name(event) == Some("read_source") {
                    "Reading sources"
                } else {
                    "Searching"
                };
            }
            "llm_requested" | "llm_completed" => {
                phase = if collected {
                    "Synthesizing"
                } else {
                    "Analyzing"
                };
            }
            "research_finished" => phase = "Scoring",
            "run_failed" => phase = "Failed",
            _ => {}
        }
    }
    phase
}

fn tool_name(event: &ResearchEvent) -> Option<&str> {
    for kind in ["tool_requested", "tool_completed", "tool_failed"] {
        if let Some(name) = event
            .data
            .get(kind)
            .and_then(|data| data.get("name"))
            .and_then(serde_json::Value::as_str)
        {
            return Some(name);
        }
    }
    None
}

pub(super) fn humanize(value: &str) -> String {
    let mut result = value.replace('_', " ");
    if let Some(first) = result.get(..1).map(str::to_ascii_uppercase) {
        result.replace_range(..1, &first);
    }
    result
}

pub(super) fn text_label(class: &str) -> Label {
    components::wrapped(class)
}

pub(super) fn section_heading(text: &str) -> Label {
    components::section(text)
}

pub(super) fn card(class: &str) -> GtkBox {
    components::card_class(class)
}

pub(super) fn clear(box_: &GtkBox) {
    components::clear(box_);
}

pub(super) fn set_rating(label: &Label, value: &Rc<Cell<Option<Rating>>>, rating: Option<Rating>) {
    value.set(rating);
    refresh_rating(label, value);
}

pub(super) fn rating_label(rating: Rating, class: &str) -> Label {
    finance::rating_badge(rating, class)
}

pub(super) fn watch_rating(label: &Label, value: &Rc<Cell<Option<Rating>>>) {
    finance::watch_rating(label, value);
}

fn refresh_rating(label: &Label, value: &Rc<Cell<Option<Rating>>>) {
    finance::refresh_rating(label, value);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbols_are_normalized_without_allowing_paths() {
        assert_eq!(normalize_symbol(" aapl ").as_deref(), Some("AAPL"));
        assert_eq!(normalize_symbol("BRK.B").as_deref(), Some("BRK.B"));
        assert_eq!(normalize_symbol("../AAPL"), None);
        assert_eq!(normalize_symbol("."), None);
        assert_eq!(normalize_symbol(".."), None);
        assert_eq!(normalize_symbol("NASDAQ:AAPL"), None);
    }

    #[test]
    fn phases_follow_the_recorded_events() {
        fn event(sequence: u64, kind: &str, data: serde_json::Value) -> ResearchEvent {
            ResearchEvent {
                run_id: "run".to_string(),
                sequence,
                timestamp: chrono::Utc::now(),
                kind: kind.to_string(),
                message: String::new(),
                data,
            }
        }
        assert_eq!(phase_label(&[]), "Ready");
        let mut events = vec![event(1, "research_started", serde_json::json!({}))];
        assert_eq!(phase_label(&events), "Preparing");
        events.push(event(
            2,
            "tool_completed",
            serde_json::json!({"tool_completed": {"name": "web_search"}}),
        ));
        assert_eq!(phase_label(&events), "Searching");
        events.push(event(
            3,
            "tool_completed",
            serde_json::json!({"tool_completed": {"name": "read_source"}}),
        ));
        assert_eq!(phase_label(&events), "Reading sources");
        events.push(event(4, "llm_requested", serde_json::json!({})));
        assert_eq!(phase_label(&events), "Synthesizing");
        events.push(event(5, "research_finished", serde_json::json!({})));
        assert_eq!(phase_label(&events), "Scoring");
        let failed = vec![event(1, "run_failed", serde_json::json!({}))];
        assert_eq!(phase_label(&failed), "Failed");
    }

    #[test]
    fn scores_keep_the_signed_scale_and_duration_is_not_model_latency() {
        assert_eq!(format_score(Some(40)), "+40");
        assert_eq!(format_score(Some(-20)), "-20");
        assert_eq!(format_score(None), "—");
        assert_eq!(format_duration_ms(8_904), "8.9 s");
        assert_eq!(format_duration_ms(65_000), "1m 05s");
        assert!(is_fixture_model(FIXTURE_MODEL));
        assert!(!is_fixture_model("deepseek-v4-1-flash-1017"));
    }
}
