//! Metadata-driven search across the rows in the Settings dialog.

use super::SettingsPage;
use crate::gui::scroll_motion::scrolled_window as scroll_window;
use gtk4::glib;
use gtk4::pango;
use gtk4::prelude::*;
use gtk4::{Label, ListBox, ListBoxRow, Orientation, Stack};
use std::cell::{Cell as StdCell, RefCell};
use std::rc::Rc;

const MAX_RESULTS: usize = 12;
const HIGHLIGHT_CLASS: &str = "settings-search-hit";

#[derive(Clone, Debug, PartialEq, Eq)]
struct SearchDocument {
    title: String,
    description: String,
    category: String,
    section: String,
}

impl SearchDocument {
    fn new(title: &str, description: &str, category: &str, section: &str) -> Self {
        Self {
            title: title.to_string(),
            description: description.to_string(),
            category: category.to_string(),
            section: section.to_string(),
        }
    }

    fn haystack(&self) -> String {
        format!(
            "{} {} {} {}",
            self.title, self.description, self.category, self.section
        )
        .to_lowercase()
    }
}

fn contains_terms(field: &str, query: &str) -> bool {
    query.split_whitespace().all(|term| field.contains(term))
}

/// All query terms must match. Exact and prefix title matches rank first,
/// followed by other title, section, description, and category matches. Terms
/// may also span the section and description when that gives useful context.
fn rank(query: &str, document: &SearchDocument) -> Option<u8> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return None;
    }
    let title = document.title.to_lowercase();
    let section = document.section.to_lowercase();
    let description = document.description.to_lowercase();
    let haystack = document.haystack();
    if !contains_terms(&haystack, &query) {
        return None;
    }
    let context = format!("{section} {description}");
    Some(if title == query {
        0
    } else if title.starts_with(&query) {
        1
    } else if contains_terms(&title, &query) {
        2
    } else if contains_terms(&section, &query) {
        3
    } else if contains_terms(&description, &query) {
        4
    } else if contains_terms(&context, &query) {
        3
    } else {
        5
    })
}

#[derive(Clone)]
struct IndexedRow {
    document: SearchDocument,
    page: SettingsPage,
    row: gtk4::Box,
    body: gtk4::Box,
    scroll: gtk4::ScrolledWindow,
}

#[derive(Clone)]
pub(crate) struct SettingsSearch {
    entry: gtk4::SearchEntry,
    popover: gtk4::Popover,
    results: ListBox,
    stack: Stack,
    rows: Rc<RefCell<Vec<IndexedRow>>>,
    matches: Rc<RefCell<Vec<usize>>>,
    highlight_generation: Rc<StdCell<u64>>,
}

thread_local! {
    static ACTIVE: RefCell<Option<SettingsSearch>> = const { RefCell::new(None) };
}

pub(super) fn build(stack: &Stack) -> SettingsSearch {
    let entry = crate::gui::components::search_entry("Search settings…", 26);
    entry.add_css_class("settings-search");
    entry.set_valign(gtk4::Align::Center);

    let popover = gtk4::Popover::new();
    popover.set_parent(&entry);
    popover.set_position(gtk4::PositionType::Bottom);
    // Completion popovers must not take keyboard focus from the entry.
    popover.set_autohide(false);
    popover.set_can_focus(false);
    popover.set_focus_on_click(false);
    popover.add_css_class("settings-search-popover");
    let scroll = scroll_window();
    scroll.set_can_focus(false);
    scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    crate::gui::ui_scale::size_request(&scroll, 440, -1);
    crate::gui::ui_scale::max_content_height(&scroll, 360);
    scroll.set_propagate_natural_height(true);
    let results = ListBox::new();
    results.set_can_focus(false);
    results.add_css_class("settings-search-results");
    results.set_selection_mode(gtk4::SelectionMode::None);
    scroll.set_child(Some(&results));
    popover.set_child(Some(&scroll));

    let search = SettingsSearch {
        entry,
        popover,
        results,
        stack: stack.clone(),
        rows: Rc::new(RefCell::new(Vec::new())),
        matches: Rc::new(RefCell::new(Vec::new())),
        highlight_generation: Rc::new(StdCell::new(0)),
    };
    {
        let search = search.clone();
        let entry = search.entry.clone();
        entry.connect_changed(move |entry| {
            search.update(&entry.text());
        });
    }
    {
        let search = search.clone();
        let entry = search.entry.clone();
        entry.connect_activate(move |_| {
            search.activate_first();
        });
    }
    {
        let search = search.clone();
        let results = search.results.clone();
        results.connect_row_activated(move |_, row| {
            search.activate_position(row.index().max(0) as usize);
        });
    }
    ACTIVE.with(|slot| *slot.borrow_mut() = Some(search.clone()));
    search
}

impl SettingsSearch {
    pub(super) fn entry(&self) -> &gtk4::SearchEntry {
        &self.entry
    }

    pub(super) fn connect_outside_click(&self, dialog: &gtk4::Window) {
        let entry = self.entry.clone().upcast::<gtk4::Widget>();
        let popover = self.popover.clone();
        let popover_widget = popover.clone().upcast::<gtk4::Widget>();
        let click = gtk4::GestureClick::new();
        click.set_propagation_phase(gtk4::PropagationPhase::Bubble);
        click.connect_pressed(move |controller, _, x, y| {
            let inside = controller
                .widget()
                .and_then(|dialog| dialog.pick(x, y, gtk4::PickFlags::DEFAULT))
                .is_some_and(|widget| {
                    widget == entry
                        || widget.is_ancestor(&entry)
                        || widget == popover_widget
                        || widget.is_ancestor(&popover_widget)
                });
            if !inside {
                popover.popdown();
            }
        });
        dialog.add_controller(click);
    }

    fn update(&self, query: &str) {
        self.clear_results();
        if query.trim().is_empty() {
            self.popover.popdown();
            return;
        }

        let rows = index_rows(&self.stack);
        let mut matches = rows
            .iter()
            .enumerate()
            .filter_map(|(index, row)| rank(query, &row.document).map(|rank| (index, rank)))
            .collect::<Vec<_>>();
        matches.sort_by(|(left_index, left_rank), (right_index, right_rank)| {
            left_rank.cmp(right_rank).then_with(|| {
                rows[*left_index]
                    .document
                    .category
                    .cmp(&rows[*right_index].document.category)
                    .then_with(|| {
                        rows[*left_index]
                            .document
                            .title
                            .cmp(&rows[*right_index].document.title)
                    })
            })
        });
        let matched = matches
            .iter()
            .take(MAX_RESULTS)
            .map(|(index, _)| *index)
            .collect::<Vec<_>>();
        *self.rows.borrow_mut() = rows;
        *self.matches.borrow_mut() = matched.clone();

        if matched.is_empty() {
            let row = ListBoxRow::new();
            row.set_can_focus(false);
            row.add_css_class("settings-search-empty");
            row.set_selectable(false);
            row.set_activatable(false);
            let label = Label::new(Some("No matching settings"));
            label.add_css_class("settings-row-detail");
            label.set_xalign(0.0);
            row.set_child(Some(&label));
            self.results.append(&row);
        } else {
            let rows = self.rows.borrow();
            for index in matched {
                let item = &rows[index];
                let row = ListBoxRow::new();
                row.set_can_focus(false);
                row.add_css_class("settings-search-result");
                let content = gtk4::Box::new(Orientation::Vertical, 3);
                let heading = gtk4::Box::new(Orientation::Horizontal, 10);
                let title = Label::new(Some(&item.document.title));
                title.add_css_class("settings-row-title");
                title.set_xalign(0.0);
                title.set_hexpand(true);
                title.set_ellipsize(pango::EllipsizeMode::End);
                let category = Label::new(Some(&item.document.category));
                category.add_css_class("settings-search-category");
                category.set_xalign(1.0);
                heading.append(&title);
                heading.append(&category);
                content.append(&heading);
                let detail = if item.document.description.is_empty() {
                    item.document.section.clone()
                } else {
                    item.document.description.clone()
                };
                if !detail.is_empty() {
                    let label = Label::new(Some(&detail));
                    label.add_css_class("settings-row-detail");
                    label.set_xalign(0.0);
                    label.set_ellipsize(pango::EllipsizeMode::End);
                    label.set_max_width_chars(64);
                    content.append(&label);
                }
                row.set_child(Some(&content));
                self.results.append(&row);
            }
        }
        self.popover.popup();
    }

    fn clear_results(&self) {
        self.matches.borrow_mut().clear();
        while let Some(child) = self.results.first_child() {
            self.results.remove(&child);
        }
    }

    fn activate_first(&self) {
        self.activate_position(0);
    }

    fn activate_position(&self, position: usize) {
        let item = self
            .matches
            .borrow()
            .get(position)
            .and_then(|index| self.rows.borrow().get(*index).cloned());
        let Some(item) = item else {
            return;
        };
        self.popover.popdown();
        self.stack.set_visible_child_name(item.page.id());
        self.entry.grab_focus();

        let generation = self.highlight_generation.get().wrapping_add(1);
        self.highlight_generation.set(generation);
        item.row.add_css_class(HIGHLIGHT_CLASS);
        let row = item.row.clone();
        let scroll = item.scroll.clone();
        let body = item.body.clone();
        glib::timeout_add_local_once(std::time::Duration::from_millis(80), move || {
            let adjustment = scroll.vadjustment();
            if let Some(bounds) = row.compute_bounds(&body) {
                let page = adjustment.page_size();
                let maximum = (adjustment.upper() - page).max(adjustment.lower());
                let top = f64::from(bounds.y()) - 8.0;
                adjustment.set_value(top.clamp(adjustment.lower(), maximum));
            }
        });
        glib::timeout_add_local_once(std::time::Duration::from_millis(1_800), move || {
            if ACTIVE.with(|slot| {
                slot.borrow()
                    .as_ref()
                    .is_some_and(|search| search.highlight_generation.get() == generation)
            }) {
                item.row.remove_css_class(HIGHLIGHT_CLASS);
            }
        });
    }

    fn escape(&self) -> bool {
        if self.entry.text().is_empty() {
            return false;
        }
        self.entry.set_text("");
        self.popover.popdown();
        true
    }
}

fn index_rows(stack: &Stack) -> Vec<IndexedRow> {
    let mut rows = Vec::new();
    for page in SettingsPage::ALL {
        let Some(scroll) = stack
            .child_by_name(page.id())
            .and_then(|child| child.downcast::<gtk4::ScrolledWindow>().ok())
        else {
            continue;
        };
        let Some(body) = scroll.child().and_then(|child| settings_body(&child)) else {
            continue;
        };
        let mut section = String::new();
        walk_widget(
            body.upcast_ref(),
            page,
            &body,
            &scroll,
            &mut section,
            &mut rows,
        );
    }
    rows
}

fn settings_body(widget: &gtk4::Widget) -> Option<gtk4::Box> {
    if widget.has_css_class("settings-body") {
        return widget.downcast_ref::<gtk4::Box>().cloned();
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(body) = settings_body(&current) {
            return Some(body);
        }
        child = current.next_sibling();
    }
    None
}

/// Rows and headings use the shared `ui-*` vocabulary, while screens that
/// have not migrated yet still carry the legacy `settings-*` names. Index
/// both so search keeps working during migration.
const SECTION_CLASSES: [&str; 2] = ["settings-section", crate::gui::components::SECTION_CLASS];
const ROW_CLASSES: [&str; 2] = ["settings-row", crate::gui::components::ROW_CLASS];
const TITLE_CLASSES: [&str; 2] = [
    "settings-row-title",
    crate::gui::components::ROW_TITLE_CLASS,
];
const DETAIL_CLASSES: [&str; 2] = [
    "settings-row-detail",
    crate::gui::components::ROW_DETAIL_CLASS,
];

fn has_any_class(widget: &gtk4::Widget, classes: &[&str]) -> bool {
    classes.iter().any(|class| widget.has_css_class(class))
}

fn walk_widget(
    widget: &gtk4::Widget,
    page: SettingsPage,
    body: &gtk4::Box,
    scroll: &gtk4::ScrolledWindow,
    section: &mut String,
    rows: &mut Vec<IndexedRow>,
) {
    let mut child = widget.first_child();
    while let Some(current) = child {
        child = current.next_sibling();
        if has_any_class(&current, &SECTION_CLASSES) {
            if let Some(label) = current.downcast_ref::<Label>() {
                *section = label.text().to_string();
            }
            continue;
        }
        if has_any_class(&current, &ROW_CLASSES) {
            if let Some(row) = current.downcast_ref::<gtk4::Box>() {
                let title = descendant_text(row.upcast_ref(), &TITLE_CLASSES);
                if let Some(title) = title.filter(|title| !title.trim().is_empty()) {
                    let description =
                        descendant_text(row.upcast_ref(), &DETAIL_CLASSES).unwrap_or_default();
                    rows.push(IndexedRow {
                        document: SearchDocument::new(&title, &description, page.title(), section),
                        page,
                        row: row.clone(),
                        body: body.clone(),
                        scroll: scroll.clone(),
                    });
                }
            }
        }
        walk_widget(&current, page, body, scroll, section, rows);
    }
}

fn descendant_text(widget: &gtk4::Widget, classes: &[&str]) -> Option<String> {
    if has_any_class(widget, classes) {
        if let Some(label) = widget.downcast_ref::<Label>() {
            return Some(label.text().to_string());
        }
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(text) = descendant_text(&current, classes) {
            return Some(text);
        }
        child = current.next_sibling();
    }
    None
}

pub(super) fn clear_active() {
    ACTIVE.with(|slot| *slot.borrow_mut() = None);
}

pub(super) fn handle_escape() -> bool {
    ACTIVE.with(|slot| slot.borrow().as_ref().is_some_and(|search| search.escape()))
}

pub(crate) fn dev_set_query(query: &str) -> bool {
    ACTIVE.with(|slot| {
        if let Some(search) = slot.borrow().as_ref() {
            search.entry.set_text(query);
            search.entry.grab_focus();
            true
        } else {
            false
        }
    })
}

pub(crate) fn dev_activate_first() -> bool {
    ACTIVE.with(|slot| {
        if let Some(search) = slot.borrow().as_ref() {
            search.activate_first();
            true
        } else {
            false
        }
    })
}

pub(crate) fn dev_status() -> serde_json::Value {
    ACTIVE.with(|slot| {
        slot.borrow().as_ref().map_or_else(
            || serde_json::json!({"open": false}),
            |search| {
                serde_json::json!({
                    "open": true,
                    "query": search.entry.text().to_string(),
                    "height": search.entry.height(),
                    "popover_visible": search.popover.is_visible(),
                    "results": search.matches.borrow().len(),
                    "indexed": search.rows.borrow().len(),
                })
            },
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document(title: &str, description: &str, section: &str) -> SearchDocument {
        SearchDocument::new(title, description, "Appearance", section)
    }

    #[test]
    fn exact_and_prefix_titles_rank_before_descriptions() {
        let exact = document("UI scale", "Dimensions", "TEXT & FONTS");
        let prefix = document("UI scale presets", "Dimensions", "TEXT & FONTS");
        let detail = document("Text size", "UI scale stays independent", "TEXT & FONTS");
        assert_eq!(rank("ui scale", &exact), Some(0));
        assert_eq!(rank("ui scale", &prefix), Some(1));
        assert_eq!(rank("ui scale", &detail), Some(4));
    }

    #[test]
    fn matching_is_case_insensitive_and_requires_every_term() {
        let row = document("Numeric font", "Prices and chart labels", "TEXT & FONTS");
        assert!(rank("NUMERIC chart", &row).is_some());
        assert_eq!(rank("numeric missing", &row), None);
        assert_eq!(rank("   ", &row), None);
    }

    #[test]
    fn indexer_accepts_shared_and_legacy_class_names() {
        // Settings search must keep finding rows after the component migration
        // switched them to the shared ui-* vocabulary.
        assert!(SECTION_CLASSES.contains(&crate::gui::components::SECTION_CLASS));
        assert!(ROW_CLASSES.contains(&crate::gui::components::ROW_CLASS));
        assert!(TITLE_CLASSES.contains(&crate::gui::components::ROW_TITLE_CLASS));
        assert!(DETAIL_CLASSES.contains(&crate::gui::components::ROW_DETAIL_CLASS));
        assert!(ROW_CLASSES.contains(&"settings-row"));
    }

    #[test]
    fn section_and_category_are_searchable() {
        let row = SearchDocument::new("Candles", "Filled or hollow", "Chart", "PRICE SCALE");
        assert_eq!(rank("price filled", &row), Some(3));
        assert_eq!(rank("chart", &row), Some(5));
    }
}
