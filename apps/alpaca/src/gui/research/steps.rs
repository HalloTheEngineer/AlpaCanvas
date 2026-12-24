//! Step views for the research flow: symbol selection and execution.

use super::helpers::{card, section_heading, text_label};
use crate::gui::components::{self, ButtonTone};
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Button, Entry, FlowBox, Label, Orientation};
use std::rc::Rc;

/// Step 1: choose the symbol that the run will analyse.
pub(crate) struct SymbolStep {
    pub root: GtkBox,
    pub entry: Entry,
    pub continue_button: Button,
    pub error: Label,
    picks: FlowBox,
    picks_label: Label,
}

impl SymbolStep {
    pub fn new() -> Self {
        let root = card("research-symbol-step");
        root.set_halign(gtk4::Align::Fill);
        root.set_valign(gtk4::Align::Start);
        root.append(&section_heading("1 · Choose a stock"));
        let detail = text_label("ui-detail");
        detail.set_text(
            "Research runs are read-only and saved locally. Pick a symbol to open previous runs or start a new one.",
        );
        detail.set_max_width_chars(100);
        root.append(&detail);

        let row = GtkBox::new(Orientation::Horizontal, 8);
        let entry = components::text_entry("Symbol · AAPL", 14);
        entry.set_hexpand(true);
        entry.set_activates_default(true);
        row.append(&entry);
        let continue_button = components::button("Continue", ButtonTone::Primary);
        row.append(&continue_button);
        root.append(&row);

        let error = components::label("", components::ROW_DETAIL_CLASS);
        error.add_css_class("research-step-error");
        error.set_visible(false);
        error.set_wrap(true);
        root.append(&error);

        let picks_label = text_label("ui-field-label");
        picks_label.set_text("QUICK PICKS");
        picks_label.set_margin_top(6);
        root.append(&picks_label);
        let picks = components::filter_bar(8);
        root.append(&picks);

        Self {
            root,
            entry,
            continue_button,
            error,
            picks,
            picks_label,
        }
    }

    pub fn set_picks(&self, symbols: &[String], on_pick: Rc<dyn Fn(&str)>) {
        while let Some(child) = self.picks.first_child() {
            self.picks.remove(&child);
        }
        let unique = dedup(symbols);
        self.picks_label.set_visible(!unique.is_empty());
        self.picks.set_visible(!unique.is_empty());
        for symbol in unique {
            let button = components::button(symbol.as_str(), ButtonTone::Secondary);
            button.add_css_class("research-pick");
            let on_pick = on_pick.clone();
            button.connect_clicked(move |_| on_pick(&symbol));
            self.picks.append(&button);
        }
    }

    pub fn show_error(&self, message: &str) {
        self.error.set_text(message);
        self.error.set_visible(true);
    }

    pub fn clear_error(&self) {
        self.error.set_text("");
        self.error.set_visible(false);
    }
}

/// Step 3: a run in progress, with the live timeline supplied by the panel.
pub(crate) struct ExecutionStep {
    pub root: GtkBox,
    pub title: Label,
    pub summary: Label,
    pub cancel: Button,
}

impl ExecutionStep {
    pub fn new(timeline: &GtkBox) -> Self {
        let root = card("research-execution-step");
        root.append(&section_heading("3 · Research execution"));
        let title = text_label("ui-title");
        title.set_text("Research");
        title.set_selectable(false);
        root.append(&title);
        let summary = text_label("ui-detail");
        summary.set_text("Starting…");
        summary.set_max_width_chars(100);
        root.append(&summary);
        let cancel = components::button("Cancel research", ButtonTone::Danger);
        cancel.set_halign(gtk4::Align::End);
        root.append(&cancel);
        timeline.set_vexpand(true);
        root.append(timeline);
        Self {
            root,
            title,
            summary,
            cancel,
        }
    }
}

fn dedup(symbols: &[String]) -> Vec<String> {
    let mut unique = Vec::new();
    for symbol in symbols {
        let symbol = symbol.trim().to_ascii_uppercase();
        if symbol.is_empty() || unique.contains(&symbol) {
            continue;
        }
        unique.push(symbol);
        if unique.len() == 12 {
            break;
        }
    }
    unique
}
