//! Form primitives.

use super::text::{label, wrapped_text};
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Orientation};

/// Small uppercase caption above a control.
pub(crate) fn field(label_text: &str, widget: &impl IsA<gtk4::Widget>) -> GtkBox {
    let container = GtkBox::new(Orientation::Vertical, 6);
    container.add_css_class("ui-field");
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
    // Keep controls at the top of the row: a wrapping description must not
    // stretch an entry or dropdown to its own height.
    control.set_valign(gtk4::Align::Start);
    let row = GtkBox::new(Orientation::Horizontal, 12);
    row.add_css_class(ROW_CLASS);
    row.append(&text);
    row.append(control);
    row
}
