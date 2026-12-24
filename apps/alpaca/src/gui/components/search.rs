//! Search and filter field primitives.

use super::text::classes;
use gtk4::prelude::*;
use gtk4::{Entry, SearchEntry};

/// Search entry with a placeholder and a bounded natural width.
pub(crate) fn search_entry(placeholder: &str, width_chars: i32) -> SearchEntry {
    let widget = SearchEntry::new();
    widget.add_css_class("ui-search");
    widget.set_placeholder_text(Some(placeholder));
    widget.set_width_chars(width_chars);
    widget.set_hexpand(false);
    widget
}

/// Plain text entry used for symbol and free-text filters.
pub(crate) fn text_entry(placeholder: &str, width_chars: i32) -> Entry {
    let widget = Entry::new();
    classes(&widget, "ui-entry");
    widget.set_placeholder_text(Some(placeholder));
    widget.set_width_chars(width_chars);
    widget
}
