//! Citation-aware narrative text.
//!
//! Research narratives cite evidence inline as `[finnhub:profile]` or
//! `[web:380eaacb3d7c590a]`. Those IDs are long enough to dominate the prose,
//! so each one is numbered in first-appearance order and rendered as a small
//! raised link. Clicking opens a popover with the source details and a jump
//! into the Evidence tab.

use super::helpers::evidence_kind_label;
use crate::gui::components;
use alpa_research::{Evidence, ResearchReport};
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{gdk, Box as GtkBox, GestureClick, Label, Orientation, Popover};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

/// Numbers and evidence for the citations used by one report.
#[derive(Default)]
pub(crate) struct CitationIndex {
    numbers: BTreeMap<String, usize>,
    evidence: BTreeMap<String, Evidence>,
}

impl CitationIndex {
    /// Build the index from every narrative field, numbering in reading order.
    pub fn build(report: &ResearchReport) -> Self {
        let mut index = Self {
            numbers: BTreeMap::new(),
            evidence: report
                .evidence
                .iter()
                .map(|item| (item.id.clone(), item.clone()))
                .collect(),
        };
        for text in report_texts(report) {
            for token in tokens(text) {
                let next = index.numbers.len() + 1;
                index.numbers.entry(token.id.to_string()).or_insert(next);
            }
        }
        index
    }

    fn number(&self, id: &str) -> Option<usize> {
        self.numbers.get(id).copied()
    }

    pub fn evidence(&self, id: &str) -> Option<&Evidence> {
        self.evidence.get(id)
    }

    pub fn known(&self) -> usize {
        self.numbers
            .keys()
            .filter(|id| self.evidence.contains_key(*id))
            .count()
    }

    pub fn unknown(&self) -> usize {
        self.numbers.len() - self.known()
    }

    pub fn status_json(&self) -> serde_json::Value {
        serde_json::json!({
            "citations": self.numbers.len(),
            "known": self.known(),
            "unknown": self.unknown(),
        })
    }
}

/// Callback installed once the panel exists: opens one citation's evidence.
type CitationHandler = Rc<RefCell<Option<Rc<dyn Fn(&str)>>>>;

/// Shared citation state for the report labels.
#[derive(Clone)]
pub(crate) struct CitationUi {
    index: Rc<RefCell<CitationIndex>>,
    handler: CitationHandler,
    last: Rc<RefCell<Option<String>>>,
    point: Rc<Cell<(f64, f64)>>,
}

impl Default for CitationUi {
    fn default() -> Self {
        Self::new()
    }
}

impl CitationUi {
    pub fn new() -> Self {
        Self {
            index: Rc::new(RefCell::new(CitationIndex::default())),
            handler: Rc::new(RefCell::new(None)),
            last: Rc::new(RefCell::new(None)),
            point: Rc::new(Cell::new((0.0, 0.0))),
        }
    }

    pub fn set_index(&self, index: CitationIndex) {
        *self.index.borrow_mut() = index;
    }

    pub fn set_handler(&self, handler: Rc<dyn Fn(&str)>) {
        *self.handler.borrow_mut() = Some(handler);
    }

    pub fn status_json(&self) -> serde_json::Value {
        self.index.borrow().status_json()
    }

    pub fn last(&self) -> Option<String> {
        self.last.borrow().clone()
    }

    /// Wire link activation and click tracking on one narrative label.
    pub fn attach(&self, label: &Label) {
        let ui = self.clone();
        label.connect_activate_link(move |label, uri| {
            let Some(id) = uri.strip_prefix("cite:") else {
                return glib::Propagation::Proceed;
            };
            ui.show(label, id, ui.point.get());
            glib::Propagation::Stop
        });
        // Record the click point in the capture phase and deny the sequence so
        // the label still performs its own link activation.
        let point = self.point.clone();
        let gesture = GestureClick::new();
        gesture.set_propagation_phase(gtk4::PropagationPhase::Capture);
        gesture.connect_pressed(move |gesture, _, x, y| {
            point.set((x, y));
            gesture.set_state(gtk4::EventSequenceState::Denied);
        });
        label.add_controller(gesture);
    }

    /// Markup for one paragraph or line.
    pub fn markup(&self, text: &str) -> String {
        let index = self.index.borrow();
        let accent = crate::gui::theme::hex(alpa_theme::Token::AccentBright);
        let warning = crate::gui::theme::hex(alpa_theme::Token::Warning);
        let mut out = String::with_capacity(text.len());
        let mut cursor = 0;
        let mut previous_end = None;
        for token in tokens(text) {
            out.push_str(&glib::markup_escape_text(&text[cursor..token.start]));
            // Back-to-back citations would read as one long number.
            if previous_end == Some(token.start) {
                out.push(',');
            }
            let number = index.number(token.id).unwrap_or(1);
            if index.evidence(token.id).is_some() {
                out.push_str(&format!(
                    "<a href=\"cite:{}\"><span rise=\"6000\" size=\"small\" foreground=\"{}\">{}</span></a>",
                    glib::markup_escape_text(token.id),
                    accent,
                    number
                ));
            } else {
                out.push_str(&format!(
                    "<span rise=\"6000\" size=\"small\" foreground=\"{}\">{}</span>",
                    warning, number
                ));
            }
            cursor = token.end;
            previous_end = Some(token.end);
        }
        out.push_str(&glib::markup_escape_text(&text[cursor..]));
        out
    }

    /// Markup for a bulleted list, one item per line.
    pub fn bullets(&self, items: &[String]) -> String {
        if items.is_empty() {
            return glib::markup_escape_text("Not supplied").to_string();
        }
        items
            .iter()
            .map(|item| format!("• {}", self.markup(item)))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Show the source popover for a citation, anchored at the last click.
    pub fn show(&self, parent: &Label, id: &str, at: (f64, f64)) {
        *self.last.borrow_mut() = Some(id.to_string());
        let index = self.index.borrow();
        let found = index.evidence(id);
        let popover = Popover::new();
        popover.add_css_class("research-citation-popover");
        popover.set_parent(parent);
        if at.0 != 0.0 || at.1 != 0.0 {
            popover.set_pointing_to(Some(&gdk::Rectangle::new(
                at.0.max(0.0) as i32,
                at.1.max(0.0) as i32,
                1,
                1,
            )));
        }

        let body = GtkBox::new(Orientation::Vertical, 6);
        body.add_css_class("research-citation-body");
        body.set_size_request(360, -1);
        if let Some(evidence) = found {
            body.append(&label(&evidence.title, "research-citation-title"));
            body.append(&label(
                &format!(
                    "{} · {} · published {}",
                    evidence.source,
                    evidence_kind_label(evidence.kind),
                    evidence
                        .published_at
                        .map(|date| date.format("%Y-%m-%d").to_string())
                        .unwrap_or_else(|| "not supplied".to_string())
                ),
                "research-citation-meta",
            ));
            body.append(&label(&evidence.summary, "research-citation-summary"));
            if let Some(url) = evidence.url.as_deref() {
                let url = label(url, "research-citation-meta");
                url.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
                body.append(&url);
            }
        } else {
            body.append(&label("Unknown citation", "research-citation-title"));
            body.append(&label(
                &format!("The model cited {id}, which is not part of this run."),
                "research-citation-summary",
            ));
        }

        let actions = GtkBox::new(Orientation::Horizontal, 6);
        actions.set_halign(gtk4::Align::End);
        actions.set_margin_top(4);
        let close = components::button("Close", components::ButtonTone::Secondary);
        {
            let popover = popover.clone();
            close.connect_clicked(move |_| popover.popdown());
        }
        actions.append(&close);
        if found.is_some() {
            let open = components::button("Open in Evidence", components::ButtonTone::Primary);
            let handler = self.handler.borrow().clone();
            let popover = popover.clone();
            let id = id.to_string();
            open.connect_clicked(move |_| {
                if let Some(handler) = handler.as_ref() {
                    handler(&id);
                }
                popover.popdown();
            });
            actions.append(&open);
        }
        body.append(&actions);
        popover.set_child(Some(&body));
        {
            let last = self.last.clone();
            popover.connect_closed(move |popover| {
                popover.unparent();
                *last.borrow_mut() = None;
            });
        }
        popover.popup();
    }
}

fn label(text: &str, class: &str) -> Label {
    let label = Label::new(None);
    label.set_markup(&glib::markup_escape_text(text));
    label.add_css_class(class);
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.set_width_chars(1);
    label.set_max_width_chars(48);
    label
}

/// Narrative fields that can contain citations, in reading order.
fn report_texts(report: &ResearchReport) -> Vec<&str> {
    let mut texts = vec![
        report.summary.as_str(),
        report.bull_case.as_str(),
        report.bear_case.as_str(),
    ];
    texts.extend(report.catalysts.iter().map(String::as_str));
    texts.extend(report.risks.iter().map(String::as_str));
    texts
}

struct Token<'a> {
    start: usize,
    end: usize,
    id: &'a str,
}

/// Find `[kind:value]` spans. A citation must contain a colon and no spaces,
/// which keeps ordinary bracketed prose untouched.
fn tokens(text: &str) -> Vec<Token<'_>> {
    let mut out = Vec::new();
    let mut cursor = 0;
    while let Some(open_rel) = text[cursor..].find('[') {
        let open = cursor + open_rel;
        let Some(close_rel) = text[open..].find(']') else {
            break;
        };
        let close = open + close_rel;
        let inner = &text[open + 1..close];
        if is_citation(inner) {
            out.push(Token {
                start: open,
                end: close + 1,
                id: inner,
            });
        }
        cursor = close + 1;
    }
    out
}

fn is_citation(inner: &str) -> bool {
    !inner.is_empty()
        && inner.len() <= 96
        && inner.contains(':')
        && !inner
            .chars()
            .any(|c| c.is_whitespace() || c == '[' || c == ']')
}

#[cfg(test)]
mod tests {
    use super::{tokens, CitationIndex, CitationUi};
    use alpa_research::{Evidence, EvidenceKind, ResearchReport, RunContext, RunStatus};
    use chrono::Utc;

    fn report() -> ResearchReport {
        let context = RunContext {
            schema_version: 1,
            run_id: "run-1".to_string(),
            symbol: "AAPL".to_string(),
            model: "test-model".to_string(),
            horizon_days: 365,
            created_at: Utc::now(),
            deadline_at: Utc::now(),
            max_steps: 12,
            max_tool_calls: 24,
            horizon_trading_days: None,
            scoring_version: "research-score-v1".to_string(),
            curated_sources: Vec::new(),
            web_search_enabled: false,
            source_reading_enabled: false,
        };
        let mut report = ResearchReport::new(&context, RunStatus::Completed);
        report.summary = "Revenue rose [finnhub:profile] and margins held [web:abc].".to_string();
        report.bull_case = "Demand is strong [finnhub:profile].".to_string();
        report.bear_case = "Unknown claim [web:missing].".to_string();
        report.catalysts = vec!["Product cycle [web:abc]".to_string()];
        report.evidence = vec![
            Evidence::new(
                "finnhub:profile",
                EvidenceKind::MarketData,
                "Finnhub",
                "Profile",
                "Summary",
            ),
            Evidence::new(
                "web:abc",
                EvidenceKind::WebSearch,
                "Web",
                "Article",
                "Snippet",
            ),
        ];
        report
    }

    fn ui() -> CitationUi {
        let ui = CitationUi::new();
        ui.set_index(CitationIndex::build(&report()));
        ui
    }

    #[test]
    fn tokens_require_a_colon_and_no_spaces() {
        let found = tokens("a [finnhub:profile] b [not a citation] c [web:abc]");
        let ids: Vec<_> = found.iter().map(|token| token.id).collect();
        assert_eq!(ids, vec!["finnhub:profile", "web:abc"]);
        assert_eq!(found[0].start, 2);
    }

    #[test]
    fn numbering_follows_first_appearance_across_sections() {
        let index = CitationIndex::build(&report());
        assert_eq!(index.number("finnhub:profile"), Some(1));
        assert_eq!(index.number("web:abc"), Some(2));
        assert_eq!(index.number("web:missing"), Some(3));
        assert_eq!(index.status_json()["citations"], 3);
        assert_eq!(index.status_json()["known"], 2);
        assert_eq!(index.status_json()["unknown"], 1);
    }

    #[test]
    fn adjacent_citations_are_separated() {
        let markup = ui().markup("[finnhub:profile][web:abc]");
        assert!(markup.contains(">1</span></a>,<a href="));
    }

    #[test]
    fn known_ids_become_links_and_unknown_ids_do_not() {
        let markup = ui().markup("a [finnhub:profile] b [web:missing] c");
        assert!(markup.contains("href=\"cite:finnhub:profile\""));
        assert!(markup.contains(">1</span></a>"));
        assert!(!markup.contains("cite:web:missing"));
        assert!(markup.contains(">3</span>"));
    }

    #[test]
    fn markup_escapes_prose_and_keeps_urls() {
        let markup = ui().markup("5 < 6 & https://x.test/a?b=1 [finnhub:profile]");
        assert!(markup.contains("5 &lt; 6 &amp; https://x.test/a?b=1"));
        assert!(markup.contains("href=\"cite:finnhub:profile\""));
    }

    #[test]
    fn bullets_render_one_item_per_line() {
        let markup = ui().bullets(&["one".to_string(), "two".to_string()]);
        assert_eq!(markup.lines().count(), 2);
        assert!(markup.starts_with("• one"));
        assert_eq!(ui().bullets(&[]), "Not supplied");
    }
}
