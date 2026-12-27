//! Step views for the research flow: symbol selection and execution.

use super::helpers::{card, format_score, outlook_label, section_heading, text_label};
use crate::gui::components::{self, ButtonTone, Tone};
use alpa_research::RunSummary;
use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Entry, FlowBox, Label, Orientation, ProgressBar};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Opens a saved run from the recent-runs shortcut: (symbol, run ID).
pub(crate) type RecentHandler = Rc<dyn Fn(&str, &str)>;

/// Step 1: choose the symbol that the run will analyse.
pub(crate) struct SymbolStep {
    pub root: GtkBox,
    pub entry: Entry,
    pub continue_button: Button,
    pub error: Label,
    picks: FlowBox,
    picks_label: Label,
    recent: GtkBox,
    recent_label: Label,
    recent_count: Cell<usize>,
    picks_state: RefCell<Vec<(String, usize)>>,
}

impl SymbolStep {
    pub fn new() -> Self {
        let root = card("research-symbol-step");
        root.set_halign(gtk4::Align::Fill);
        root.set_valign(gtk4::Align::Start);
        root.append(&section_heading("Choose a stock"));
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
        let picks = components::filter_bar(12);
        root.append(&picks);

        let recent_label = text_label("ui-field-label");
        recent_label.set_text("RECENT RUNS · ANY SYMBOL");
        recent_label.set_margin_top(6);
        recent_label.set_visible(false);
        root.append(&recent_label);
        let recent = GtkBox::new(Orientation::Vertical, 6);
        recent.add_css_class("research-recent");
        root.append(&recent);

        Self {
            root,
            entry,
            continue_button,
            error,
            picks,
            picks_label,
            recent,
            recent_label,
            recent_count: Cell::new(0),
            picks_state: RefCell::new(Vec::new()),
        }
    }

    /// The newest runs across every symbol, for a one-click jump into a report.
    pub fn set_recent(&self, runs: &[RunSummary], on_open: RecentHandler) {
        while let Some(child) = self.recent.first_child() {
            self.recent.remove(&child);
        }
        self.recent_count.set(runs.len());
        self.recent_label.set_visible(!runs.is_empty());
        self.recent.set_visible(!runs.is_empty());
        for run in runs {
            let button = components::button("", ButtonTone::Secondary);
            button.add_css_class("research-recent-run");
            let row = GtkBox::new(Orientation::Horizontal, 8);
            let symbol = components::label(&run.symbol, "research-chip-symbol");
            symbol.set_width_chars(6);
            row.append(&symbol);
            row.append(&outlook_label(run.score, "research-run-rating"));
            let score = components::label(&format_score(run.score), "ui-value-strong");
            score.set_width_chars(5);
            score.set_halign(Align::End);
            row.append(&score);
            let meta = components::label(
                &format!(
                    "{} · {}",
                    run.created_at.format("%d %b %Y · %H:%M UTC"),
                    run.status.label()
                ),
                "ui-muted",
            );
            meta.set_hexpand(true);
            meta.set_halign(Align::End);
            meta.set_width_chars(1);
            meta.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            row.append(&meta);
            button.set_hexpand(true);
            button.set_child(Some(&row));
            button.set_tooltip_text(Some(&format!(
                "Open the {} run for {} ({})",
                run.created_at.format("%d %b %Y %H:%M UTC"),
                run.symbol,
                run.status.label()
            )));
            let on_open = on_open.clone();
            let (symbol, run_id) = (run.symbol.clone(), run.run_id.clone());
            button.connect_clicked(move |_| on_open(&symbol, &run_id));
            self.recent.append(&button);
        }
    }

    pub fn recent_count(&self) -> usize {
        self.recent_count.get()
    }

    pub fn picks(&self) -> Vec<(String, usize)> {
        self.picks_state.borrow().clone()
    }

    /// Compact ticker chips that wrap naturally instead of stretching.
    pub fn set_picks(&self, picks: &[(String, usize)], on_pick: Rc<dyn Fn(&str)>) {
        while let Some(child) = self.picks.first_child() {
            self.picks.remove(&child);
        }
        let unique = dedup(picks);
        self.picks_label.set_visible(!unique.is_empty());
        self.picks.set_visible(!unique.is_empty());
        self.picks_state.replace(unique.clone());
        for (symbol, runs) in unique {
            let button = components::button("", ButtonTone::Secondary);
            button.add_css_class("research-chip");
            let row = GtkBox::new(Orientation::Horizontal, 6);
            let name = components::label(&symbol, "research-chip-symbol");
            row.append(&name);
            if runs > 0 {
                let count = components::label(
                    &if runs == 1 {
                        "1 run".to_string()
                    } else {
                        format!("{runs} runs")
                    },
                    "research-chip-count",
                );
                row.append(&count);
            }
            button.set_child(Some(&row));
            button.set_tooltip_text(Some(&if runs > 0 {
                format!("{symbol} · {runs} saved run(s)")
            } else {
                format!("Research {symbol}")
            }));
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
    phase: Label,
    elapsed: Label,
    progress: ProgressBar,
}

impl ExecutionStep {
    pub fn new(timeline: &GtkBox) -> Self {
        let root = card("research-execution-step");
        root.append(&section_heading("Research execution"));

        let header = GtkBox::new(Orientation::Horizontal, 8);
        header.add_css_class("research-execution-header");
        let title = text_label("ui-title");
        title.set_text("Research");
        title.set_selectable(false);
        title.set_hexpand(true);
        header.append(&title);
        let phase = components::badge("Preparing", Tone::Neutral, "research-phase");
        phase.set_valign(Align::Center);
        header.append(&phase);
        let cancel = components::button("Cancel research", ButtonTone::Danger);
        header.append(&cancel);
        root.append(&header);

        let progress = ProgressBar::new();
        progress.add_css_class("research-progress");
        progress.set_show_text(false);
        progress.set_visible(false);
        root.append(&progress);

        let summary = text_label("ui-detail");
        summary.set_text("Starting…");
        summary.set_max_width_chars(100);
        summary.set_hexpand(true);
        let elapsed = text_label("ui-detail");
        elapsed.add_css_class("research-elapsed");
        elapsed.set_text("0.0 s");
        let meta = GtkBox::new(Orientation::Horizontal, 8);
        meta.append(&summary);
        meta.append(&elapsed);
        root.append(&meta);

        timeline.set_vexpand(true);
        root.append(timeline);

        Self {
            root,
            title,
            summary,
            cancel,
            phase,
            elapsed,
            progress,
        }
    }

    pub fn set_phase(&self, label: &str, tone: Tone) {
        self.phase.set_text(label);
        components::set_badge_tone(&self.phase, tone);
    }

    pub fn set_elapsed(&self, text: &str) {
        self.elapsed.set_text(text);
    }

    /// Animate the indeterminate progress bar while the run is live.
    pub fn tick(&self) {
        self.progress.pulse();
    }

    pub fn set_running(&self, running: bool) {
        self.progress.set_visible(running);
        self.cancel.set_sensitive(running);
    }
}

fn dedup(picks: &[(String, usize)]) -> Vec<(String, usize)> {
    let mut unique: Vec<(String, usize)> = Vec::new();
    for (symbol, runs) in picks {
        let symbol = symbol.trim().to_ascii_uppercase();
        if symbol.is_empty() || unique.iter().any(|(seen, _)| *seen == symbol) {
            continue;
        }
        unique.push((symbol, *runs));
        if unique.len() == 24 {
            break;
        }
    }
    unique
}
