use crate::gui::theme;
use alpa_domain::format_percent;
use alpa_finnhub::{EarningsCalendar, Recommendation};
use gtk4::prelude::*;
use gtk4::{pango, Align, Box as GtkBox, Label, Orientation};

pub(super) fn clear(container: &GtkBox) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }
}

pub(crate) fn loading(container: &GtkBox, text: &str) {
    clear(container);
    let (card, body) = card("LOADING", None);
    body.append(&wrapped_label(text, "overview-empty"));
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
    let label = wrapped_label(text, "settings-row-detail");
    if error {
        label.add_css_class("error-text");
    }
    container.append(&label);
}

pub(super) fn text_label(text: &str, class: &str) -> Label {
    let label = Label::new(Some(text));
    label.add_css_class(class);
    label.set_xalign(0.0);
    label
}

pub(super) fn wrapped_label(text: &str, class: &str) -> Label {
    let label = text_label(text, class);
    label.set_wrap(true);
    label.set_max_width_chars(96);
    label
}

fn card_parts() -> (GtkBox, GtkBox) {
    let card = GtkBox::new(Orientation::Vertical, 10);
    card.add_css_class("overview-card");
    card.set_size_request(260, -1);
    card.set_hexpand(true);
    card.set_halign(Align::Fill);
    card.set_valign(Align::Start);
    let body = GtkBox::new(Orientation::Vertical, 10);
    body.add_css_class("overview-card-body");
    body.set_hexpand(true);
    (card, body)
}

pub(super) fn blank_card() -> (GtkBox, GtkBox) {
    let (card, body) = card_parts();
    card.append(&body);
    (card, body)
}

pub(super) fn card(title: &str, subtitle: Option<&str>) -> (GtkBox, GtkBox) {
    let (card, body) = card_parts();
    let header = GtkBox::new(Orientation::Horizontal, 10);
    header.set_hexpand(true);
    let title_label = text_label(title, "overview-card-title");
    title_label.set_hexpand(true);
    header.append(&title_label);
    if let Some(subtitle) = subtitle {
        let subtitle_label = text_label(subtitle, "overview-card-subtitle");
        subtitle_label.set_halign(Align::End);
        subtitle_label.set_xalign(1.0);
        subtitle_label.set_ellipsize(pango::EllipsizeMode::End);
        subtitle_label.set_max_width_chars(48);
        subtitle_label.set_tooltip_text(Some(subtitle));
        header.append(&subtitle_label);
    }
    card.append(&header);
    card.append(&body);
    (card, body)
}

fn append_flow_child(flow: &gtk4::FlowBox, card: &GtkBox, index: usize) {
    flow.append(card);
    if let Some(child) = flow.child_at_index(index as i32) {
        child.add_css_class("overview-flow-child");
        child.set_hexpand(true);
        child.set_halign(Align::Fill);
    }
}

pub(super) fn card_grid(cards: Vec<GtkBox>, max_columns: u32) -> gtk4::FlowBox {
    let flow = gtk4::FlowBox::new();
    flow.add_css_class("overview-card-grid");
    flow.set_selection_mode(gtk4::SelectionMode::None);
    flow.set_column_spacing(14);
    flow.set_row_spacing(14);
    flow.set_homogeneous(true);
    flow.set_min_children_per_line(1);
    flow.set_max_children_per_line(max_columns);
    flow.set_hexpand(true);
    for (index, card) in cards.iter().enumerate() {
        append_flow_child(&flow, card, index);
    }
    flow
}

pub(super) fn split_grid(
    first: GtkBox,
    second: GtkBox,
    first_width: i32,
    second_width: i32,
) -> gtk4::FlowBox {
    let flow = gtk4::FlowBox::new();
    flow.add_css_class("overview-dashboard-grid");
    flow.set_selection_mode(gtk4::SelectionMode::None);
    flow.set_column_spacing(14);
    flow.set_row_spacing(14);
    flow.set_homogeneous(false);
    flow.set_min_children_per_line(1);
    flow.set_max_children_per_line(2);
    flow.set_hexpand(true);
    first.set_size_request(first_width, -1);
    second.set_size_request(second_width, -1);
    first.set_hexpand(true);
    second.set_hexpand(true);
    append_flow_child(&flow, &first, 0);
    append_flow_child(&flow, &second, 1);
    flow
}

pub(super) fn dashboard_grid(first: GtkBox, second: GtkBox) -> gtk4::FlowBox {
    split_grid(first, second, 500, 280)
}

pub(super) fn detail_grid(rows: &[(&str, String)]) -> gtk4::Grid {
    let grid = gtk4::Grid::new();
    grid.add_css_class("overview-detail-grid");
    grid.set_column_spacing(14);
    grid.set_row_spacing(9);
    grid.set_hexpand(true);
    for (index, (name, value)) in rows.iter().enumerate() {
        let key = text_label(name, "overview-detail-label");
        key.set_wrap(true);
        key.set_hexpand(true);
        let value_label = text_label(value, "overview-detail-value overview-number");
        value_label.set_xalign(1.0);
        value_label.set_halign(Align::End);
        value_label.set_hexpand(true);
        value_label.set_selectable(true);
        value_label.set_ellipsize(pango::EllipsizeMode::End);
        value_label.set_tooltip_text(Some(value));
        grid.attach(&key, 0, index as i32, 1, 1);
        grid.attach(&value_label, 1, index as i32, 1, 1);
    }
    grid
}

fn metric_tile(name: &str, value: &str) -> GtkBox {
    let tile = GtkBox::new(Orientation::Vertical, 3);
    tile.add_css_class("overview-metric-tile");
    tile.set_hexpand(true);
    tile.append(&text_label(name, "overview-metric-label"));
    let value_label = text_label(value, "overview-metric-value overview-number");
    value_label.set_selectable(true);
    value_label.set_ellipsize(pango::EllipsizeMode::End);
    value_label.set_tooltip_text(Some(value));
    tile.append(&value_label);
    tile
}

pub(super) fn metric_tiles(rows: &[(&str, String)]) -> gtk4::Grid {
    let grid = gtk4::Grid::new();
    grid.add_css_class("overview-metric-grid");
    grid.set_column_spacing(8);
    grid.set_row_spacing(8);
    grid.set_column_homogeneous(true);
    grid.set_hexpand(true);
    for (index, (name, value)) in rows.iter().enumerate() {
        let tile = metric_tile(name, value);
        grid.attach(&tile, (index % 2) as i32, (index / 2) as i32, 1, 1);
    }
    grid
}

pub(super) fn metric_flow(rows: &[(&str, String)], max_columns: u32) -> gtk4::FlowBox {
    let flow = gtk4::FlowBox::new();
    flow.add_css_class("overview-metric-flow");
    flow.set_selection_mode(gtk4::SelectionMode::None);
    flow.set_column_spacing(8);
    flow.set_row_spacing(8);
    flow.set_homogeneous(true);
    flow.set_min_children_per_line(1);
    flow.set_max_children_per_line(max_columns);
    flow.set_hexpand(true);
    for (index, (name, value)) in rows.iter().enumerate() {
        let tile = metric_tile(name, value);
        tile.set_size_request(220, -1);
        append_flow_child(&flow, &tile, index);
    }
    flow
}

pub(super) fn percent_label(value: Option<f64>) -> Label {
    let label = Label::new(None);
    label.add_css_class("overview-number");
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
    let (card, body) = blank_card();
    card.add_css_class("overview-notice");
    if error {
        card.add_css_class("overview-notice-error");
    }
    let label = wrapped_label(text, "overview-empty");
    if error {
        label.add_css_class("error-text");
    }
    body.append(&label);
    card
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
