//! Decision brief at the top of a saved or freshly completed Research report.

use super::helpers::{card, section_heading, text_label};
use super::narrative::CitationUi;
use crate::gui::components::{self, Tone};
use alpa_research::{DecisionBrief, EarningsQuarter, EarningsReport, EvidenceReadiness};
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Label, Orientation};
use std::rc::Rc;

pub(super) struct DecisionView {
    pub root: GtkBox,
    valuation: Label,
    outlook: Label,
    earnings: Label,
    quarters: GtkBox,
    /// Plain-text mirror of the table for the developer status JSON.
    table_text: Rc<std::cell::RefCell<String>>,
    readiness: Label,
    sources: Label,
    reasons: Label,
    next_check: Label,
    invalidation: Label,
    sensitivity: Label,
    comparison: Label,
}

impl DecisionView {
    pub fn new() -> Self {
        let root = card("research-decision");
        root.append(&section_heading("Decision brief"));
        let valuation = text_label("ui-section");
        let outlook = text_label("ui-section");
        let earnings = text_label("ui-detail");
        let quarters = GtkBox::new(Orientation::Vertical, 4);
        quarters.set_visible(false);
        let readiness = components::badge("", Tone::Neutral, "research-evidence-readiness");
        readiness.set_halign(gtk4::Align::Start);
        let sources = text_label("ui-muted");
        let reasons = text_label("ui-detail");
        let next_check = text_label("ui-detail");
        let invalidation = text_label("ui-detail");
        let sensitivity = text_label("ui-detail");
        let comparison = text_label("ui-detail");
        for label in [&valuation, &outlook, &earnings] {
            label.set_max_width_chars(100);
            root.append(label);
        }
        root.append(&quarters);
        for label in [
            &readiness,
            &sources,
            &reasons,
            &next_check,
            &invalidation,
            &sensitivity,
            &comparison,
        ] {
            label.set_max_width_chars(100);
            root.append(label);
        }
        Self {
            root,
            valuation,
            outlook,
            earnings,
            quarters,
            table_text: Rc::new(std::cell::RefCell::new(String::new())),
            readiness,
            sources,
            reasons,
            next_check,
            invalidation,
            sensitivity,
            comparison,
        }
    }

    /// Recent reported quarters and the next event, as a checkable table.
    /// The earnings line above stays the short summary.
    pub fn set_earnings(&self, calendar: Option<&EarningsReport>) {
        while let Some(child) = self.quarters.first_child() {
            self.quarters.remove(&child);
        }
        let Some(calendar) =
            calendar.filter(|calendar| calendar.next.is_some() || !calendar.recent.is_empty())
        else {
            self.table_text.borrow_mut().clear();
            self.quarters.set_visible(false);
            return;
        };
        let (table, text) = earnings_table(calendar);
        *self.table_text.borrow_mut() = text;
        self.quarters.append(&table);
        self.quarters.set_visible(true);
    }

    pub fn attach_citations(&self, citations: &CitationUi) {
        citations.attach(&self.next_check);
    }

    pub fn set_brief(&self, brief: &DecisionBrief, citations: &CitationUi) {
        self.valuation
            .set_text(&format!("Valuation · {}", brief.valuation_line()));
        self.outlook
            .set_text(&format!("Outlook · {}", brief.outlook_line()));
        if let Some(earnings) = brief.earnings.as_ref() {
            self.earnings
                .set_text(&format!("Earnings · {}", earnings.line()));
            self.earnings.set_visible(true);
        } else {
            self.earnings.set_text("");
            self.earnings.set_visible(false);
        }
        self.readiness.set_text(brief.readiness.label());
        let tone = match brief.readiness {
            EvidenceReadiness::Ready => Tone::Accent,
            EvidenceReadiness::ReviewRequired => Tone::Warning,
            EvidenceReadiness::InsufficientEvidence => Tone::Danger,
        };
        components::set_badge_tone(&self.readiness, tone);
        self.sources.set_text(&brief.sources_line());
        self.reasons.set_text(
            &brief
                .reasons
                .iter()
                .map(|reason| format!("• {reason}"))
                .collect::<Vec<_>>()
                .join("\n"),
        );
        self.reasons.set_visible(!brief.reasons.is_empty());
        self.invalidation.set_visible(brief.invalidation.is_some());
        if let Some(condition) = &brief.invalidation {
            self.invalidation
                .set_text(&format!("Thesis would weaken if · {condition}"));
        }
        self.sensitivity.set_visible(brief.sensitivity.is_some());
        if let Some(sensitivity) = &brief.sensitivity {
            self.sensitivity
                .set_text(&format!("Main DCF sensitivity · {sensitivity}"));
        }
        self.comparison.set_visible(brief.previous.is_some());
        if let Some(previous) = &brief.previous {
            self.comparison.set_text(&format!(
                "Since the {} run · {}",
                previous.issued_at.format("%Y-%m-%d"),
                previous.changes.join(" · ")
            ));
        }
        self.next_check.set_visible(brief.next_check.is_some());
        if let Some(check) = &brief.next_check {
            self.next_check
                .set_markup(&citations.markup(&format!("Next check · {check}")));
        }
    }

    pub fn status(&self) -> serde_json::Value {
        serde_json::json!({
            "valuation": self.valuation.text().as_str(),
            "outlook": self.outlook.text().as_str(),
            "earnings": self.earnings.text().as_str(),
            "readiness": self.readiness.text().as_str(),
            "sources": self.sources.text().as_str(),
            "earnings_table": self.table_text.borrow().as_str(),
        })
    }
}

const QUARTER_HEADERS: [&str; 6] = [
    "QUARTER",
    "RELEASED",
    "EPS ACT / EST",
    "REV ACT / EST",
    "UPDATED",
    "SURPRISE",
];

/// Table cells must not wrap: a header like "REV ACT / EST" belongs on one line
/// so the columns stay narrow enough for the decisions card.
fn table_label(class: &str) -> Label {
    let label = Label::new(None);
    label.add_css_class(class);
    label
}

/// One row per upcoming or reported quarter. Estimate dates travel with the
/// row because the basis and vintage are what make a surprise checkable.
fn earnings_table(calendar: &EarningsReport) -> (GtkBox, String) {
    let container = GtkBox::new(Orientation::Vertical, 4);
    let caption = text_label("ui-muted");
    caption.set_text(&format!(
        "Quarters · {} · fetched {}",
        calendar.source,
        calendar
            .fetched_at
            .unwrap_or(calendar.as_of)
            .format("%Y-%m-%d %H:%M UTC")
    ));
    container.append(&caption);

    let grid = gtk4::Grid::new();
    grid.add_css_class("overview-table");
    grid.set_column_spacing(14);
    grid.set_row_spacing(6);
    grid.set_hexpand(true);
    for (column, title) in QUARTER_HEADERS.iter().enumerate() {
        let label = table_label("overview-table-header");
        label.set_text(title);
        align_numeric(&label, column >= 2);
        grid.attach(&label, column as i32, 0, 1, 1);
    }

    let mut text = Vec::new();
    let rows = calendar.next.iter().chain(calendar.recent.iter());
    for (index, quarter) in rows.enumerate() {
        let quarter_text = if quarter.upcoming {
            format!("{} · next", quarter.label())
        } else {
            quarter.label()
        };
        let (surprise, note) = surprise_text(quarter);
        let cells = [
            quarter_text.clone(),
            quarter.release_date.to_string(),
            format!(
                "{} / {}",
                eps_text(quarter.actual_eps),
                eps_text(quarter.estimated_eps)
            ),
            format!(
                "{} / {}",
                revenue_text(quarter.actual_revenue),
                revenue_text(quarter.estimated_revenue)
            ),
            quarter
                .estimate_date
                .map_or_else(|| "—".to_string(), |date| date.to_string()),
            surprise,
        ];
        text.push(cells.join(" | "));
        for (column, value) in cells.iter().enumerate() {
            let label = table_label("overview-table-cell");
            label.set_text(value);
            label.set_selectable(true);
            align_numeric(&label, column >= 2 && column != 4);
            if column == 0 {
                if quarter.upcoming {
                    label.set_tooltip_text(Some("Next scheduled report"));
                } else if let Some(note) = note.as_ref() {
                    label.set_tooltip_text(Some(note));
                }
            }
            if column == 5 {
                if let Some(note) = note.as_ref() {
                    label.set_tooltip_text(Some(note));
                }
            }
            grid.attach(&label, column as i32, index as i32 + 1, 1, 1);
        }
    }
    container.append(&grid);
    // A second provider's reported figure is shown under the table, never as a
    // surprise percentage and never as a score input.
    for check in &calendar.checks {
        let line = text_label("ui-muted");
        line.set_text(&check.summary_line());
        container.append(&line);
        text.push(check.summary_line());
        // A filing reference says which period it covers and links to it.
        if let Some(citation) = check.citation() {
            let cite = text_label("ui-muted");
            cite.set_text(&citation);
            container.append(&cite);
            text.push(citation);
        }
    }
    (
        container,
        text.join(
            "
",
        ),
    )
}

fn align_numeric(label: &Label, numeric: bool) {
    if numeric {
        label.add_css_class("ui-number");
        label.set_xalign(1.0);
        label.set_halign(gtk4::Align::End);
    }
}

fn eps_text(value: Option<f64>) -> String {
    value.map_or_else(|| "—".to_string(), |value| format!("{value:+.2}"))
}

fn revenue_text(value: Option<f64>) -> String {
    value.map_or_else(|| "—".to_string(), |value| format!("{:.1}M", value / 1e6))
}

/// A surprise percentage only appears when the basis is confirmed and the sign
/// did not change; otherwise the cell says why it is withheld.
fn surprise_text(quarter: &EarningsQuarter) -> (String, Option<String>) {
    if let Some(surprise) = quarter.usable_eps_surprise() {
        return (format!("{:+.1}%", surprise * 100.0), None);
    }
    if quarter.eps_sign_flip() {
        return ("sign change".to_string(), quarter.surprise_note());
    }
    match quarter.surprise_note() {
        Some(note) => ("withheld".to_string(), Some(note)),
        None => ("—".to_string(), None),
    }
}
