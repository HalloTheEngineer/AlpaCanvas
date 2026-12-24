//! Form and expander primitives.

use super::text::{blank_label, label, wrapped_text};
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Expander, Label, Orientation};

/// Small uppercase caption above a control.
pub(crate) fn field(label_text: &str, widget: &impl IsA<gtk4::Widget>) -> GtkBox {
    let container = GtkBox::new(Orientation::Vertical, 4);
    if !label_text.is_empty() {
        container.append(&label(label_text, "ui-field-label"));
    }
    container.append(widget);
    container
}

/// CSS class that marks a form row in the shared vocabulary.
pub(crate) const ROW_CLASS: &str = "ui-row";
/// CSS class for the row title label.
pub(crate) const ROW_TITLE_CLASS: &str = "ui-row-title";
/// CSS class for the row description label.
pub(crate) const ROW_DETAIL_CLASS: &str = "ui-row-detail";

/// Two-column settings row: title, description, then the control.
pub(crate) fn settings_row(
    title: &str,
    description: &str,
    control: &impl IsA<gtk4::Widget>,
) -> GtkBox {
    let text = GtkBox::new(Orientation::Vertical, 2);
    text.set_hexpand(true);
    text.append(&label(title, ROW_TITLE_CLASS));
    let detail = wrapped_text(description, ROW_DETAIL_CLASS);
    detail.set_max_width_chars(48);
    text.append(&detail);
    let row = GtkBox::new(Orientation::Horizontal, 12);
    row.add_css_class(ROW_CLASS);
    row.append(&text);
    row.append(control);
    row
}

/// Expander whose title wraps instead of forcing the window wider.
pub(crate) fn wrapped_expander(text: &str) -> Expander {
    let expander = Expander::new(None);
    let title: Label = blank_label("ui-expander-label");
    title.set_text(text);
    title.set_selectable(false);
    title.set_width_chars(16);
    title.set_max_width_chars(80);
    title.set_wrap(true);
    title.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
    title.set_hexpand(true);
    expander.set_label_widget(Some(&title));
    expander
}
