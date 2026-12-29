//! Table primitives: cells, grids, and selectable table lists.

use super::list::selectable_list;
use crate::style::{space, Space};
use gtk4::prelude::*;
use gtk4::{glib, pango, Label, ListBox};

/// One formatted table cell.
pub(crate) struct Cell {
    text: String,
    width: i32,
    right: bool,
    color: Option<String>,
    logo: Option<String>,
}

impl Cell {
    pub(crate) fn new(text: impl Into<String>, width: i32, right: bool) -> Self {
        Self {
            text: text.into(),
            width,
            right,
            color: None,
            logo: None,
        }
    }

    pub(crate) fn symbol(text: impl Into<String>, width: i32) -> Self {
        let text = text.into();
        Self {
            text: text.clone(),
            width,
            right: false,
            color: None,
            logo: Some(text),
        }
    }

    pub(crate) fn colored(
        text: impl Into<String>,
        width: i32,
        right: bool,
        color: impl Into<String>,
    ) -> Self {
        Self {
            text: text.into(),
            width,
            right,
            color: Some(color.into()),
            logo: None,
        }
    }
}

/// Selectable list that carries the shared table classes.
pub(crate) fn table_list() -> ListBox {
    let list = selectable_list();
    list.add_css_class("data-table");
    list
}

/// Header or data row built from fixed-width cells.
pub(crate) fn table_grid(cells: &[Cell], header: bool) -> gtk4::Grid {
    let grid = gtk4::Grid::new();
    grid.set_column_spacing(10);
    grid.set_hexpand(true);
    grid.set_margin_start(space(Space::Xxl));
    grid.set_margin_end(space(Space::Xxl));
    grid.set_margin_top(if header {
        space(Space::Md)
    } else {
        space(Space::Xxs)
    });
    grid.set_margin_bottom(if header {
        space(Space::Sm)
    } else {
        space(Space::Xxs)
    });

    let last = cells.len().saturating_sub(1);
    for (index, cell) in cells.iter().enumerate() {
        let label = Label::new(None);
        if header {
            label.set_text(&cell.text);
            label.add_css_class("table-heading");
        } else if let Some(color) = cell.color.as_deref() {
            label.set_markup(&format!(
                "<span foreground=\"{color}\">{}</span>",
                glib::markup_escape_text(&cell.text)
            ));
        } else {
            label.set_text(&cell.text);
        }
        label.set_xalign(if cell.right { 1.0 } else { 0.0 });
        label.set_ellipsize(pango::EllipsizeMode::End);
        if !header {
            label.add_css_class("monospace");
        }

        if let Some(symbol) = &cell.logo {
            let content = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
            crate::gui::ui_scale::size_request(&content, cell.width, -1);
            content.append(&crate::gui::logos::widget(symbol, 18));
            crate::gui::ui_scale::size_request(&label, (cell.width - 24).max(1), -1);
            content.append(&label);
            if index == last {
                content.set_hexpand(true);
            }
            grid.attach(&content, index as i32, 0, 1, 1);
        } else {
            if header && index == 0 {
                label.set_margin_start(space(Space::Giant));
                crate::gui::ui_scale::size_request(&label, (cell.width - 24).max(1), -1);
            } else {
                crate::gui::ui_scale::size_request(&label, cell.width, -1);
            }
            if index == last {
                label.set_hexpand(true);
            }
            grid.attach(&label, index as i32, 0, 1, 1);
        }
    }
    grid
}
