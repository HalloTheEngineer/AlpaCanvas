use super::helpers::{
    card, control, format_score, mode_label, rating_label, section_heading, text_label,
};
use crate::gui::components;
use alpa_research::{Rating, RunSummary};
use gtk4::prelude::*;
use gtk4::{
    Box as GtkBox, Button, DropDown, Entry, Label, ListBox, ListBoxRow, Orientation, ScrolledWindow,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub(crate) struct RunHistory {
    pub root: GtkBox,
    pub symbol: Entry,
    /// Symbol filter row; the step flow owns symbol selection.
    pub symbol_control: GtkBox,
    pub refresh: Button,
    pub runs_list: ListBox,
    search: Entry,
    rating: DropDown,
    count: Label,
    runs: RefCell<Vec<RunSummary>>,
    selected: RefCell<Option<String>>,
    visible: Cell<usize>,
}

impl RunHistory {
    pub fn new() -> Rc<Self> {
        let root = components::card_class("research-history");
        let refresh = components::button("Refresh", components::ButtonTone::Secondary);
        refresh.set_tooltip_text(Some("Reload local runs, including runs created by the CLI"));
        refresh.set_valign(gtk4::Align::Center);
        let heading = GtkBox::new(Orientation::Horizontal, 8);
        let title = section_heading("Research history · saved locally");
        title.set_hexpand(true);
        heading.append(&title);
        heading.append(&refresh);
        root.append(&heading);
        let content = GtkBox::new(Orientation::Vertical, 8);
        content.add_css_class("research-history-content");

        let symbol = components::text_entry("History symbol · AAPL", 12);
        symbol.set_tooltip_text(Some(
            "Loads saved runs for this symbol without changing the next-run configuration",
        ));
        let symbol_row = GtkBox::new(Orientation::Horizontal, 6);
        let symbol_control = control("SYMBOL FILTER", &symbol.clone().upcast::<gtk4::Widget>());
        symbol_control.set_hexpand(true);
        symbol_row.append(&symbol_control);
        symbol_row.append(&refresh);
        content.append(&symbol_row);

        let search = components::text_entry("Search model, status, or run ID", 24);
        search.set_hexpand(true);
        let rating = DropDown::from_strings(&[
            "All ratings",
            "Strong Buy",
            "Buy",
            "Neutral",
            "Sell",
            "Strong Sell",
            "Insufficient Data",
        ]);
        rating.set_tooltip_text(Some("Filter the loaded runs by recommendation"));
        let filters = components::filter_bar(2);
        filters.append(&control("SEARCH", &search.clone().upcast::<gtk4::Widget>()));
        filters.append(&control("RATING", &rating.clone().upcast::<gtk4::Widget>()));
        content.append(&filters);

        let count = text_label("ui-detail");
        content.append(&count);
        let runs_list = components::selectable_list();
        runs_list.add_css_class("research-run-list");
        let scroll = ScrolledWindow::new();
        scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
        scroll.set_vexpand(true);
        scroll.set_min_content_height(180);
        scroll.set_max_content_height(320);
        scroll.set_child(Some(&runs_list));
        content.append(&scroll);
        root.append(&content);

        let history = Rc::new(Self {
            root,
            symbol,
            symbol_control,
            refresh,
            runs_list,
            search,
            rating,
            count,
            runs: RefCell::new(Vec::new()),
            selected: RefCell::new(None),
            visible: Cell::new(0),
        });
        history.wire();
        history.render();
        history
    }

    fn wire(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.search.connect_changed(move |_| {
            if let Some(history) = weak.upgrade() {
                history.render();
            }
        });
        let weak = Rc::downgrade(self);
        self.rating.connect_selected_notify(move |_| {
            if let Some(history) = weak.upgrade() {
                history.render();
            }
        });
    }

    pub fn set_runs(&self, runs: &[RunSummary], selected: Option<&str>) {
        *self.runs.borrow_mut() = runs.to_vec();
        *self.selected.borrow_mut() = selected.map(str::to_string);
        self.render();
    }

    pub fn visible_count(&self) -> usize {
        self.visible.get()
    }

    pub fn set_search(&self, value: &str) {
        self.search.set_text(value);
    }

    pub fn set_rating_filter(&self, index: u32) {
        self.rating.set_selected(index);
    }

    pub fn status_json(&self) -> serde_json::Value {
        serde_json::json!({
            "symbol": self.symbol.text().to_string(),
            "search": self.search.text().to_string(),
            "rating_filter": self.rating.selected(),
            "visible": self.visible.get(),
        })
    }

    fn render(&self) {
        while let Some(child) = self.runs_list.first_child() {
            self.runs_list.remove(&child);
        }
        let query = self.search.text().trim().to_ascii_lowercase();
        let rating_filter = rating_from_filter(self.rating.selected());
        let selected = self.selected.borrow();
        let runs = self.runs.borrow();
        let mut visible = 0;
        for run in runs.iter().filter(|run| {
            let haystack = format!(
                "{} {} {} {} {} {}",
                run.symbol,
                run.model,
                run.status.label(),
                run.rating.label(),
                run.run_id,
                mode_label(&run.model),
            )
            .to_ascii_lowercase();
            (query.is_empty() || haystack.contains(&query))
                && rating_filter.is_none_or(|rating| run.rating == rating)
        }) {
            visible += 1;
            self.runs_list
                .append(&run_row(run, selected.as_deref() == Some(&run.run_id)));
        }
        self.visible.set(visible);
        if visible == 0 {
            let symbol = self.symbol.text().trim().to_ascii_uppercase();
            let message = if runs.is_empty() && symbol.is_empty() {
                "No saved runs yet — choose a symbol on the left to start the first run."
                    .to_string()
            } else if runs.is_empty() {
                format!("No saved runs for {symbol} yet — start one on the left.")
            } else {
                "No saved runs match the current search and rating filters.".to_string()
            };
            self.runs_list.append(&components::message_row(&message));
        }
        self.count.set_text(&format!(
            "{} of {} loaded run(s) · external CLI runs require Refresh",
            visible,
            runs.len()
        ));
    }
}

fn run_row(run: &RunSummary, selected: bool) -> ListBoxRow {
    let row = components::row(Some(run.run_id.as_str()));
    row.set_tooltip_text(Some(&format!("Run ID: {}", run.run_id)));
    if selected {
        row.add_css_class("research-run-selected");
    }
    let content = card("research-run-card");
    let top = GtkBox::new(Orientation::Horizontal, 8);
    let symbol = text_label("research-run-symbol");
    symbol.set_text(&run.symbol);
    symbol.set_hexpand(true);
    top.append(&symbol);
    top.append(&rating_label(run.rating, "research-run-rating"));
    let score = text_label("research-run-score");
    score.set_text(&format_score(run.score));
    score.set_width_chars(7);
    score.set_halign(gtk4::Align::End);
    top.append(&score);
    content.append(&top);
    let metadata = text_label("ui-muted");
    metadata.set_text(&format!(
        "{} · {}\n{} · {}",
        run.created_at.format("%d %b %Y · %H:%M UTC"),
        run.status.label(),
        mode_label(&run.model),
        run.model,
    ));
    metadata.set_max_width_chars(38);
    content.append(&metadata);
    row.set_child(Some(&content));
    row
}

fn rating_from_filter(selected: u32) -> Option<Rating> {
    match selected {
        1 => Some(Rating::StrongBuy),
        2 => Some(Rating::Buy),
        3 => Some(Rating::Neutral),
        4 => Some(Rating::Sell),
        5 => Some(Rating::StrongSell),
        6 => Some(Rating::InsufficientData),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::rating_from_filter;
    use alpa_research::Rating;

    #[test]
    fn history_rating_filter_includes_insufficient_data_separately() {
        assert_eq!(rating_from_filter(0), None);
        assert_eq!(rating_from_filter(2), Some(Rating::Buy));
        assert_eq!(rating_from_filter(6), Some(Rating::InsufficientData));
        assert_eq!(rating_from_filter(99), None);
    }
}
