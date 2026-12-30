//! Sidebar rows for sources, regions, and saved custom heatmaps.

use super::super::{HeatmapWindow, SidebarRow};
use super::sync_sidebar;
use alpa_tradingview::heatmap as tv;
use gtk4::pango;
use gtk4::prelude::*;
use gtk4::{Button, Label, Orientation};
use std::rc::Rc;

use super::super::editor;

fn clear_list(list: &gtk4::ListBox) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
}

fn header_row(text: &str) -> gtk4::ListBoxRow {
    let row = gtk4::ListBoxRow::new();
    row.add_css_class("heatmap-source-header");
    row.set_selectable(false);
    row.set_activatable(false);
    let label = Label::new(Some(&text.to_ascii_uppercase()));
    label.add_css_class("settings-section");
    label.set_xalign(0.0);
    label.set_margin_top(8);
    label.set_margin_bottom(2);
    label.set_margin_start(6);
    label.set_margin_end(6);
    row.set_child(Some(&label));
    row
}

fn source_row(id: &str, text: &str) -> gtk4::ListBoxRow {
    let row = gtk4::ListBoxRow::new();
    row.add_css_class("heatmap-source-row");
    row.set_widget_name(id);
    let label = Label::new(Some(text));
    label.add_css_class("heatmap-source-name");
    label.set_xalign(0.0);
    label.set_ellipsize(pango::EllipsizeMode::End);
    label.set_margin_top(6);
    label.set_margin_bottom(6);
    label.set_margin_start(6);
    label.set_margin_end(6);
    row.set_child(Some(&label));
    row
}

fn custom_row(name: &str, window: &Rc<HeatmapWindow>) -> gtk4::ListBoxRow {
    let row = gtk4::ListBoxRow::new();
    row.add_css_class("heatmap-source-row");
    row.add_css_class("heatmap-source-custom");
    row.set_widget_name(&format!("custom:{name}"));
    let content = gtk4::Box::new(Orientation::Horizontal, 4);
    let label = Label::new(Some(name));
    label.add_css_class("heatmap-source-name");
    label.set_xalign(0.0);
    label.set_hexpand(true);
    label.set_ellipsize(pango::EllipsizeMode::End);
    label.set_margin_top(6);
    label.set_margin_bottom(6);
    label.set_margin_start(6);
    let edit = Button::from_icon_name("document-edit-symbolic");
    edit.add_css_class("flat");
    edit.set_tooltip_text(Some("Edit custom heatmap"));
    edit.set_valign(gtk4::Align::Center);
    let weak = Rc::downgrade(window);
    let name = name.to_string();
    edit.connect_clicked(move |_| {
        if let Some(window) = weak.upgrade() {
            editor::open_editor(&window, Some(&name));
        }
    });
    content.append(&label);
    content.append(&edit);
    row.set_child(Some(&content));
    row
}

pub(super) fn fill_sidebar(window: &Rc<HeatmapWindow>) {
    clear_list(&window.sidebar);
    window.sidebar_rows.borrow_mut().clear();
    let mut rows = Vec::new();

    let portfolio = source_row("portfolio", "Portfolio");
    window.sidebar.append(&portfolio);
    rows.push(SidebarRow {
        row: portfolio,
        text: "Portfolio".to_string(),
        header: false,
    });

    for region in tv::HeatmapRegion::ALL {
        let header = header_row(region.label());
        window.sidebar.append(&header);
        rows.push(SidebarRow {
            row: header,
            text: region.label().to_string(),
            header: true,
        });
        for index in tv::INDICES.iter().filter(|index| index.region == region) {
            let row = source_row(&format!("index:{}", index.id), index.label);
            window.sidebar.append(&row);
            rows.push(SidebarRow {
                row,
                text: format!("{} {}", region.label(), index.label),
                header: false,
            });
        }
    }

    let custom_header = header_row("Custom heatmaps");
    window.sidebar.append(&custom_header);
    rows.push(SidebarRow {
        row: custom_header,
        text: "Custom heatmaps".to_string(),
        header: true,
    });
    let saved = window.store.borrow().heatmaps.clone();
    if saved.is_empty() {
        let hint = header_row("No custom heatmaps yet");
        window.sidebar.append(&hint);
        rows.push(SidebarRow {
            row: hint,
            text: "No custom heatmaps yet".to_string(),
            header: true,
        });
    } else {
        for saved in saved {
            let row = custom_row(&saved.name, window);
            window.sidebar.append(&row);
            rows.push(SidebarRow {
                row,
                text: saved.name,
                header: false,
            });
        }
    }

    *window.sidebar_rows.borrow_mut() = rows;
    apply_filter(window);
}

pub(crate) fn rebuild_sidebar(window: &Rc<HeatmapWindow>) {
    fill_sidebar(window);
    sync_sidebar(window);
}

pub(super) fn apply_filter(window: &HeatmapWindow) {
    let query = window
        .sidebar_filter
        .text()
        .to_string()
        .trim()
        .to_ascii_lowercase();
    for entry in window.sidebar_rows.borrow().iter() {
        let visible = if query.is_empty() {
            true
        } else if entry.header {
            false
        } else {
            entry.text.to_ascii_lowercase().contains(&query)
        };
        entry.row.set_visible(visible);
    }
}
