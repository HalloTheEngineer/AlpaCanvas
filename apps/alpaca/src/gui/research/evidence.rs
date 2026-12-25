use super::helpers::{card, clear, evidence_kind_label, section_heading, text_label};
use crate::gui::components;
use crate::gui::widgets;
use alpa_research::{Evidence, EvidenceKind, ResearchReport};
use gtk4::prelude::*;
use gtk4::{
    Box as GtkBox, Button, DropDown, Expression, Label, Orientation, StringList, StringObject,
};
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;

const KIND_LABELS: [&str; 7] = [
    "All types",
    "Market data",
    "News",
    "Earnings",
    "Filings",
    "Web search",
    "Model derived",
];

#[derive(Clone)]
struct EvidenceEntry {
    evidence: Evidence,
    cited: bool,
}

pub(crate) struct EvidenceExplorer {
    pub root: GtkBox,
    kind: DropDown,
    source: DropDown,
    source_model: StringList,
    count: Label,
    focus_row: GtkBox,
    focus_label: Label,
    clear_focus: Button,
    list: GtkBox,
    entries: RefCell<Vec<EvidenceEntry>>,
    focused: RefCell<Option<String>>,
    syncing: Rc<Cell<bool>>,
    visible: Cell<usize>,
}

impl EvidenceExplorer {
    pub fn new() -> Rc<Self> {
        let root = card("research-evidence-explorer");
        root.append(&section_heading("Evidence explorer"));
        let explanation = text_label("ui-detail");
        explanation.set_text(
            "Filter local evidence by type and source. ‘Inline citation matched’ means the ID occurs in the report narrative; it does not prove the source or claim is true.",
        );
        explanation.set_max_width_chars(100);
        root.append(&explanation);

        let kind = widgets::custom_drop_down(&KIND_LABELS);
        let source_model = StringList::new(&["All sources"]);
        let source = widgets::style_drop_down(&DropDown::new(
            Some(source_model.clone()),
            None::<Expression>,
        ));
        let filters = components::filter_bar(2);
        filters.append(&labeled_control("EVIDENCE TYPE", &kind));
        filters.append(&labeled_control("SOURCE", &source));
        root.append(&filters);
        let count = text_label("research-evidence-count");
        root.append(&count);

        let focus_row = GtkBox::new(Orientation::Horizontal, 8);
        focus_row.add_css_class("research-focus-row");
        focus_row.set_visible(false);
        let focus_label = text_label("research-focus-label");
        focus_label.set_hexpand(true);
        focus_row.append(&focus_label);
        let clear_focus = components::button("Clear", components::ButtonTone::Secondary);
        clear_focus.add_css_class("research-focus-clear");
        focus_row.append(&clear_focus);
        root.append(&focus_row);

        let list = GtkBox::new(Orientation::Vertical, 8);
        let list_scroll = crate::gui::scroll_motion::scrolled_window();
        crate::gui::scroll_motion::probe(&list_scroll, "research-evidence");
        list_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
        // The evidence tab owns the only scrollbar; a second one inside the
        // card would trap the wheel for long evidence lists.
        list_scroll.set_propagate_natural_height(true);
        list_scroll.set_child(Some(&list));
        root.append(&list_scroll);

        let explorer = Rc::new(Self {
            root,
            kind,
            source,
            source_model,
            count,
            focus_row,
            focus_label,
            clear_focus,
            list,
            entries: RefCell::new(Vec::new()),
            focused: RefCell::new(None),
            syncing: Rc::new(Cell::new(false)),
            visible: Cell::new(0),
        });
        explorer.wire();
        explorer.render();
        explorer
    }

    fn wire(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.clear_focus.connect_clicked(move |_| {
            if let Some(explorer) = weak.upgrade() {
                explorer.set_focus(None);
            }
        });
        let weak = Rc::downgrade(self);
        self.kind.connect_selected_notify(move |_| {
            if let Some(explorer) = weak.upgrade() {
                if !explorer.syncing.get() {
                    explorer.focused.replace(None);
                    explorer.render();
                }
            }
        });
        let weak = Rc::downgrade(self);
        self.source.connect_selected_notify(move |_| {
            if let Some(explorer) = weak.upgrade() {
                if !explorer.syncing.get() {
                    explorer.focused.replace(None);
                    explorer.render();
                }
            }
        });
    }

    pub fn set_report(&self, report: &ResearchReport) {
        let narrative = format!(
            "{}\n{}\n{}\n{}\n{}",
            report.summary,
            report.bull_case,
            report.bear_case,
            report.catalysts.join("\n"),
            report.risks.join("\n")
        );
        *self.entries.borrow_mut() = report
            .evidence
            .iter()
            .map(|evidence| EvidenceEntry {
                cited: inline_citation(&narrative, &evidence.id),
                evidence: evidence.clone(),
            })
            .collect();
        let sources = report
            .evidence
            .iter()
            .map(|evidence| evidence.source.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        self.syncing.set(true);
        replace_strings(&self.source_model, &sources, "All sources");
        self.source.set_selected(0);
        self.kind.set_selected(0);
        self.syncing.set(false);
        self.render();
    }

    pub fn clear(&self) {
        *self.entries.borrow_mut() = Vec::new();
        self.syncing.set(true);
        replace_strings(&self.source_model, &[], "All sources");
        self.source.set_selected(0);
        self.kind.set_selected(0);
        self.syncing.set(false);
        self.render();
    }

    pub fn set_kind_filter(&self, index: u32) {
        self.kind.set_selected(index);
    }

    /// Show only the evidence behind one citation, or clear the focus.
    pub fn set_focus(&self, id: Option<String>) {
        self.focused.replace(id);
        self.render();
    }

    pub fn status_json(&self) -> serde_json::Value {
        serde_json::json!({
            "kind_filter": self.kind.selected(),
            "source_filter": selected_text(&self.source),
            "loaded": self.entries.borrow().len(),
            "visible": self.visible.get(),
            "focused": self.focused.borrow().clone(),
        })
    }

    fn render(&self) {
        clear(&self.list);
        let focused = self.focused.borrow().clone();
        self.focus_row.set_visible(focused.is_some());
        self.focus_label.set_text(
            &focused
                .clone()
                .map_or_else(String::new, |id| format!("Showing citation {id}")),
        );
        let kind = kind_from_filter(self.kind.selected());
        let source = selected_text(&self.source);
        let source = source.filter(|source| source != "All sources");
        let entries = self.entries.borrow();
        let mut visible = 0;
        let mut cited = 0;
        for entry in entries.iter().filter(|entry| {
            if let Some(id) = focused.as_deref() {
                return entry.evidence.id == id;
            }
            kind.is_none_or(|kind| entry.evidence.kind == kind)
                && source
                    .as_ref()
                    .is_none_or(|source| entry.evidence.source == source.as_str())
        }) {
            visible += 1;
            cited += usize::from(entry.cited);
            self.list.append(&evidence_row(
                entry,
                focused.as_deref() == Some(entry.evidence.id.as_str()),
            ));
        }
        self.visible.set(visible);
        if visible == 0 {
            let empty = components::StateView::new();
            if entries.is_empty() {
                empty.message("No evidence was supplied for this run.", None);
            } else {
                empty.message(
                    "No evidence matches the current filters.",
                    Some("Adjust the evidence type or source filter to see more items."),
                );
            }
            self.list.append(empty.widget());
        }
        self.count.set_text(&if focused.is_some() {
            format!("{visible} of {} item(s) shown", entries.len())
        } else {
            format!(
                "{visible} of {} item(s) shown · {cited} with inline citation matches",
                entries.len()
            )
        });
    }
}

fn evidence_row(entry: &EvidenceEntry, focused: bool) -> GtkBox {
    let item = &entry.evidence;
    let content = card("research-evidence-card");
    content.add_css_class("research-evidence-item");
    if focused {
        content.add_css_class("research-evidence-focused");
    }
    let heading = text_label("ui-field-label");
    heading.set_text(&format!(
        "{} · {} · {}",
        item.id,
        evidence_kind_label(item.kind),
        preview(&item.title, 120)
    ));
    content.append(&heading);
    let title = text_label("ui-item-title");
    title.set_text(&item.title);
    title.set_max_width_chars(96);
    content.append(&title);
    let metadata = text_label("ui-muted");
    metadata.set_text(&format!(
        "Source: {} · Published: {} · Retrieved: {}",
        item.source,
        item.published_at
            .map(|date| date.format("%Y-%m-%d %H:%M UTC").to_string())
            .unwrap_or_else(|| "not supplied".to_string()),
        item.retrieved_at.format("%Y-%m-%d %H:%M UTC"),
    ));
    metadata.set_max_width_chars(96);
    content.append(&metadata);
    let summary = text_label("ui-body");
    summary.set_text(&item.summary);
    summary.set_max_width_chars(96);
    content.append(&summary);
    let citation = text_label("research-citation-status");
    citation.set_text(if entry.cited {
        "Inline citation matched · reference checked against local evidence"
    } else {
        "Available evidence · not cited inline in this report"
    });
    content.append(&citation);
    let url = text_label("ui-muted");
    url.set_text(&format!(
        "Original URL: {}",
        item.url.as_deref().unwrap_or("Not supplied")
    ));
    url.set_max_width_chars(96);
    content.append(&url);
    if !item.metadata.is_null() {
        let raw = text_label("ui-muted");
        let full = serde_json::to_string(&item.metadata)
            .unwrap_or_else(|_| "Could not encode metadata".to_string());
        raw.set_text(&format!("Metadata · {}", preview(&full, 240)));
        raw.set_tooltip_text(Some(&full));
        raw.set_max_width_chars(96);
        content.append(&raw);
    }
    content
}

fn labeled_control(label: &str, widget: &impl IsA<gtk4::Widget>) -> GtkBox {
    let box_ = GtkBox::new(Orientation::Vertical, 3);
    let label = Label::new(Some(label));
    label.add_css_class("settings-section");
    label.set_xalign(0.0);
    box_.append(&label);
    box_.append(widget);
    box_
}

fn replace_strings(model: &StringList, values: &[String], first: &str) {
    while model.n_items() > 0 {
        model.remove(0);
    }
    model.append(first);
    for value in values {
        model.append(value);
    }
}

fn selected_text(dropdown: &DropDown) -> Option<String> {
    dropdown
        .selected_item()
        .and_then(|item| item.downcast::<StringObject>().ok())
        .map(|item| item.string().to_string())
}

fn kind_from_filter(selected: u32) -> Option<EvidenceKind> {
    match selected {
        1 => Some(EvidenceKind::MarketData),
        2 => Some(EvidenceKind::News),
        3 => Some(EvidenceKind::Earnings),
        4 => Some(EvidenceKind::Filing),
        5 => Some(EvidenceKind::WebSearch),
        6 => Some(EvidenceKind::ModelDerived),
        _ => None,
    }
}

fn inline_citation(narrative: &str, evidence_id: &str) -> bool {
    !evidence_id.is_empty() && narrative.contains(evidence_id)
}

fn preview(value: &str, limit: usize) -> String {
    let mut chars = value.chars();
    let prefix = chars.by_ref().take(limit).collect::<String>();
    if chars.next().is_some() {
        format!("{prefix}…")
    } else {
        prefix
    }
}

#[cfg(test)]
mod tests {
    use super::{inline_citation, kind_from_filter};
    use alpa_research::EvidenceKind;

    #[test]
    fn citation_status_requires_an_inline_id_not_merely_available_evidence() {
        assert!(inline_citation(
            "Supported [finnhub:profile]",
            "finnhub:profile"
        ));
        assert!(!inline_citation("No citation here", "finnhub:profile"));
        assert!(inline_citation(
            "finnhub:profile without brackets",
            "finnhub:profile"
        ));
        assert!(!inline_citation("citations", ""));
    }

    #[test]
    fn evidence_filters_cover_every_structured_kind() {
        assert_eq!(kind_from_filter(0), None);
        assert_eq!(kind_from_filter(1), Some(EvidenceKind::MarketData));
        assert_eq!(kind_from_filter(6), Some(EvidenceKind::ModelDerived));
        assert_eq!(kind_from_filter(99), None);
    }
}
