//! Label primitives.

use gtk4::prelude::*;
use gtk4::{pango, Label};

/// Add a whitespace-separated class list to one widget.
pub(crate) fn classes(widget: &impl IsA<gtk4::Widget>, list: &str) {
    for class in list.split_whitespace() {
        if !class.is_empty() {
            widget.add_css_class(class);
        }
    }
}

/// Create a text label that can shrink inside a pane.
pub(crate) fn label(content: &str, class: &str) -> Label {
    let widget = blank_label(class);
    widget.set_text(content);
    widget
}

/// Create an empty label for later updates.
pub(crate) fn blank_label(class: &str) -> Label {
    let widget = Label::new(None);
    classes(&widget, class);
    widget.set_xalign(0.0);
    widget
}

/// Wrapping label that requests one character of width so panes can shrink it.
pub(crate) fn wrapped(class: &str) -> Label {
    let widget = blank_label(class);
    widget.set_width_chars(1);
    widget.set_wrap(true);
    widget.set_wrap_mode(pango::WrapMode::WordChar);
    widget.set_selectable(true);
    // Selectable text stays copyable with the mouse without joining the Tab
    // order, where focusing a label would paint its whole text as selected.
    widget.set_can_focus(false);
    widget
}

pub(crate) fn wrapped_text(content: &str, class: &str) -> Label {
    let widget = wrapped(class);
    widget.set_text(content);
    widget
}

/// CSS class that marks a section heading in the shared vocabulary.
pub(crate) const SECTION_CLASS: &str = "ui-section";

/// Uppercase section heading used inside cards and panels.
pub(crate) fn section(content: &str) -> Label {
    label(content, SECTION_CLASS)
}

/// Secondary explanatory text.
pub(crate) fn muted(content: &str) -> Label {
    wrapped_text(content, "ui-muted")
}
