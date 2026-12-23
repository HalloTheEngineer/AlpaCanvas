//! Rich asset-result rows and keyboard selection scrolling.

use crate::gui::search::{completion_display, SearchHit};
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Label, ListBox, ListBoxRow, Orientation, ScrolledWindow};
use std::cell::{Cell as StdCell, RefCell};

pub(crate) fn clear(
    list: &ListBox,
    scroll: &ScrolledWindow,
    hits: &RefCell<Vec<SearchHit>>,
    index: &StdCell<usize>,
) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
    hits.borrow_mut().clear();
    index.set(0);
    scroll.vadjustment().set_value(0.0);
}

pub(crate) fn show(
    list: &ListBox,
    scroll: &ScrolledWindow,
    hits: &RefCell<Vec<SearchHit>>,
    index: &StdCell<usize>,
    matches: Vec<SearchHit>,
) {
    clear(list, scroll, hits, index);
    for hit in &matches {
        list.append(&result_row(hit));
    }
    *hits.borrow_mut() = matches;
    index.set(0);
    if let Some(row) = list.row_at_index(0) {
        list.select_row(Some(&row));
    }
    let scroll = scroll.clone();
    glib::idle_add_local_once(move || scroll.vadjustment().set_value(0.0));
}

fn result_row(hit: &SearchHit) -> ListBoxRow {
    let row = ListBoxRow::new();
    row.set_widget_name(&hit.symbol);
    row.add_css_class("asset-search-row");
    row.set_can_focus(false);
    row.set_focus_on_click(false);
    row.set_tooltip_text(Some(&format!(
        "{}\nClick to show on a Chart\nMiddle-click to open a new Chart tab",
        completion_display(&hit.ticker, &hit.name)
    )));

    let content = GtkBox::new(Orientation::Horizontal, 12);
    content.add_css_class("asset-search-row-content");
    content.append(&crate::gui::logos::cached_widget(&hit.symbol, 36));

    let text = GtkBox::new(Orientation::Vertical, 3);
    text.set_hexpand(true);
    text.set_valign(gtk4::Align::Center);
    let symbol_line = GtkBox::new(Orientation::Horizontal, 8);
    let symbol = Label::new(Some(&hit.ticker));
    symbol.add_css_class("asset-search-symbol");
    symbol.set_xalign(0.0);
    symbol_line.append(&symbol);
    let kind = Label::new(Some(hit.category.badge()));
    kind.add_css_class("asset-search-kind");
    kind.set_valign(gtk4::Align::Center);
    symbol_line.append(&kind);
    text.append(&symbol_line);
    let name = Label::new(Some(&hit.name));
    name.add_css_class("asset-search-name");
    name.set_xalign(0.0);
    name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    name.set_max_width_chars(64);
    text.append(&name);
    content.append(&text);

    let metadata = GtkBox::new(Orientation::Vertical, 3);
    metadata.set_valign(gtk4::Align::Center);
    metadata.set_halign(gtk4::Align::End);
    if !hit.exchange.is_empty() {
        let exchange = Label::new(Some(&hit.exchange));
        exchange.add_css_class("asset-search-exchange");
        exchange.set_xalign(1.0);
        exchange.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        exchange.set_max_width_chars(18);
        metadata.append(&exchange);
    }
    let provider = Label::new(Some(&hit.provider));
    provider.add_css_class("asset-search-provider");
    provider.set_xalign(1.0);
    provider.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    provider.set_max_width_chars(18);
    metadata.append(&provider);
    content.append(&metadata);

    row.set_child(Some(&content));
    row
}

pub(crate) fn step(
    list: &ListBox,
    scroll: &ScrolledWindow,
    hits: &RefCell<Vec<SearchHit>>,
    index: &StdCell<usize>,
    delta: isize,
) {
    let count = hits.borrow().len();
    if count == 0 {
        return;
    }
    let current = index.get().min(count - 1);
    let next = if delta > 0 {
        (current + 1) % count
    } else {
        (current + count - 1) % count
    };
    index.set(next);
    if let Some(row) = list.row_at_index(next as i32) {
        list.select_row(Some(&row));
        let scroll = scroll.clone();
        let list = list.clone();
        glib::idle_add_local_once(move || scroll_row_into_view(&scroll, &list, &row));
    }
}

fn scroll_row_into_view(scroll: &ScrolledWindow, list: &ListBox, row: &ListBoxRow) {
    let Some(bounds) = row.compute_bounds(list) else {
        return;
    };
    let adjustment = scroll.vadjustment();
    let top = f64::from(bounds.y()) - 4.0;
    let bottom = f64::from(bounds.y() + bounds.height()) + 4.0;
    let value = adjustment.value();
    let page = adjustment.page_size();
    if page <= 0.0 {
        return;
    }
    if top < value {
        adjustment.set_value(top.max(0.0));
    } else if bottom > value + page {
        adjustment.set_value((bottom - page).max(0.0));
    }
}
