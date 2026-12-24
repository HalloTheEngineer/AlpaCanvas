//! Loading and empty-state placeholder.

use super::text::blank_label;
use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Justification, Label, Orientation, Spinner};

/// Centred placeholder that switches between loading and static messages.
pub(crate) struct StateView {
    root: GtkBox,
    spinner: Spinner,
    title: Label,
    detail: Label,
}

impl StateView {
    pub(crate) fn new() -> Self {
        let root = GtkBox::new(Orientation::Vertical, 10);
        root.add_css_class("ui-state");
        root.set_valign(Align::Center);
        root.set_halign(Align::Center);
        root.set_vexpand(true);

        let spinner = Spinner::new();
        spinner.add_css_class("ui-state-spinner");
        crate::gui::ui_scale::size_request(&spinner, 28, 28);

        let title = blank_label("ui-state-title");
        title.set_halign(Align::Center);
        title.set_justify(Justification::Center);
        title.set_wrap(true);
        title.set_width_chars(1);
        title.set_max_width_chars(72);

        let detail = blank_label("ui-state-detail");
        detail.set_halign(Align::Center);
        detail.set_justify(Justification::Center);
        detail.set_wrap(true);
        detail.set_width_chars(1);
        detail.set_max_width_chars(72);

        root.append(&spinner);
        root.append(&title);
        root.append(&detail);
        Self {
            root,
            spinner,
            title,
            detail,
        }
    }

    pub(crate) fn widget(&self) -> &GtkBox {
        &self.root
    }

    /// Show a spinner and one caption.
    pub(crate) fn loading(&self, caption: &str) {
        self.spinner.set_visible(true);
        self.spinner.set_spinning(true);
        self.title.set_text(caption);
        self.detail.set_visible(false);
    }

    /// Show a static message with optional supporting text.
    pub(crate) fn message(&self, title: &str, detail: Option<&str>) {
        self.spinner.set_spinning(false);
        self.spinner.set_visible(false);
        self.title.set_text(title);
        match detail {
            Some(detail) => {
                self.detail.set_text(detail);
                self.detail.set_visible(true);
            }
            None => {
                self.detail.set_text("");
                self.detail.set_visible(false);
            }
        }
    }
}
