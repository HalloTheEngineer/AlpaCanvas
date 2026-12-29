//! List containers and rows.

use super::text::label;
use crate::style::{space, Space};
use gtk4::prelude::*;
use gtk4::{ListBox, ListBoxRow, SelectionMode};

/// List whose rows activate on one click and keep a single selection.
pub(crate) fn selectable_list() -> ListBox {
    let list = ListBox::new();
    list.set_selection_mode(SelectionMode::Single);
    list.set_activate_on_single_click(true);
    list
}

/// Non-selectable list used inside popovers and menus.
pub(crate) fn menu_list() -> ListBox {
    let list = ListBox::new();
    list.set_selection_mode(SelectionMode::None);
    list.set_activate_on_single_click(true);
    list
}

/// Activatable list row with an optional widget name.
pub(crate) fn row(name: Option<&str>) -> ListBoxRow {
    let row = ListBoxRow::new();
    row.set_activatable(true);
    row.set_selectable(true);
    if let Some(name) = name {
        row.set_widget_name(name);
    }
    row
}

/// Non-selectable heading inside a list.
pub(crate) fn header_row(text: &str) -> ListBoxRow {
    let row = ListBoxRow::new();
    row.set_activatable(false);
    row.set_selectable(false);
    row.set_child(Some(&label(text, "ui-list-header")));
    row
}

/// Non-selectable informational row used when a list has no entries.
pub(crate) fn message_row(text: &str) -> ListBoxRow {
    let row = ListBoxRow::new();
    row.set_activatable(false);
    row.set_selectable(false);
    let message = label(text, "ui-muted");
    message.set_wrap(true);
    message.set_width_chars(1);
    message.set_max_width_chars(34);
    message.set_margin_top(space(Space::Lg));
    message.set_margin_bottom(space(Space::Lg));
    message.set_margin_start(space(Space::Xxs));
    message.set_margin_end(space(Space::Xxs));
    row.set_child(Some(&message));
    row
}
