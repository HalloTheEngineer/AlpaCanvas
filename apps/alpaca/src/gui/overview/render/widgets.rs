use crate::gui::components;
use crate::gui::theme;
use alpa_domain::format_percent;
use alpa_finnhub::{EarningsCalendar, Recommendation};
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, FlowBox, Grid, Label, Orientation};

pub(super) use components::clear;

pub(crate) fn loading(container: &GtkBox, text: &str) {
    clear(container);
    let (card, body) = components::card_with_header("LOADING", None);
    body.append(&components::muted(text));
    for _ in 0..3 {
        let skeleton = GtkBox::new(Orientation::Horizontal, 0);
        skeleton.add_css_class("overview-skeleton");
        skeleton.set_size_request(-1, 12);
        body.append(&skeleton);
    }
    container.append(&card);
}

pub(crate) fn error(container: &GtkBox, text: &str) {
    clear(container);
    container.append(&notice(text, true));
}

pub(super) fn note(container: &GtkBox, text: &str, error: bool) {
    let label = wrapped_label(text, "ui-muted");
    if error {
        label.add_css_class("error-text");
    }
    container.append(&label);
}

pub(super) fn text_label(text: &str, class: &str) -> Label {
    components::label(text, class)
}

pub(super) fn wrapped_label(text: &str, class: &str) -> Label {
    let label = components::wrapped_text(text, class);
    label.set_max_width_chars(96);
    label
}

pub(super) fn blank_card() -> (GtkBox, GtkBox) {
    let card = components::card();
    let body = GtkBox::new(Orientation::Vertical, 10);
    body.add_css_class("ui-card-body");
    body.set_hexpand(true);
    card.append(&body);
    (card, body)
}

pub(super) fn card(title: &str, subtitle: Option<&str>) -> (GtkBox, GtkBox) {
    components::card_with_header(title, subtitle)
}

pub(super) fn card_grid(cards: Vec<GtkBox>, max_columns: u32) -> FlowBox {
    let flow = components::flow_class(max_columns, "overview-card-grid");
    for card in &cards {
        components::flow_append(&flow, card);
    }
    flow
}

pub(super) fn split_grid(
    first: GtkBox,
    second: GtkBox,
    first_width: i32,
    second_width: i32,
) -> FlowBox {
    let flow = components::flow_class(2, "overview-dashboard-grid");
    flow.set_homogeneous(false);
    first.set_size_request(first_width, -1);
    second.set_size_request(second_width, -1);
    first.set_hexpand(true);
    second.set_hexpand(true);
    components::flow_append(&flow, &first);
    components::flow_append(&flow, &second);
    flow
}

pub(super) fn dashboard_grid(first: GtkBox, second: GtkBox) -> FlowBox {
    split_grid(first, second, 500, 280)
}

pub(super) fn detail_grid(rows: &[(&str, String)]) -> Grid {
    components::detail_grid(rows)
}

pub(super) fn metric_tiles(rows: &[(&str, String)]) -> Grid {
    components::metric_tiles(rows)
}

pub(super) fn metric_flow(rows: &[(&str, String)], max_columns: u32) -> FlowBox {
    let flow = components::metric_flow(rows, max_columns);
    flow.add_css_class("overview-metric-flow");
    flow
}

pub(super) fn percent_label(value: Option<f64>) -> Label {
    let label = Label::new(None);
    label.add_css_class("ui-number");
    let color = match value {
        Some(value) if value >= 0.0 => theme::up_hex(),
        Some(_) => theme::down_hex(),
        None => theme::muted_hex(),
    };
    label.set_markup(&format!(
        "<span foreground=\"{color}\">{}</span>",
        format_percent(value)
    ));
    label.set_selectable(true);
    label
}

pub(super) fn notice(text: &str, error: bool) -> GtkBox {
    components::notice(text, error)
}

pub(super) fn consensus(row: &Recommendation) -> String {
    let label = match row.score() {
        Some(score) if score >= 0.5 => "Strong buy",
        Some(score) if score >= 0.15 => "Buy",
        Some(score) if score <= -0.5 => "Strong sell",
        Some(score) if score <= -0.15 => "Sell",
        Some(_) => "Hold",
        None => "No ratings",
    };
    if row.period.is_empty() {
        label.to_string()
    } else {
        format!("{label} · {}", row.period)
    }
}

pub(super) fn quarter(entry: &EarningsCalendar) -> String {
    match (entry.year, entry.quarter) {
        (Some(year), Some(quarter)) => format!("{year} Q{quarter}"),
        _ => "—".to_string(),
    }
}

pub(super) fn ratio(value: Option<f64>) -> String {
    match value.filter(|value| value.is_finite()) {
        Some(value) => format!("{value:.2}x"),
        None => "—".to_string(),
    }
}

pub(super) fn yes_no(value: Option<bool>) -> String {
    match value {
        Some(true) => "Yes",
        Some(false) => "No",
        None => "—",
    }
    .to_string()
}

pub(super) fn truncate(text: &str, limit: usize) -> String {
    let text = text.trim();
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let mut out = text
        .chars()
        .take(limit.saturating_sub(1))
        .collect::<String>();
    out.push('…');
    out
}
