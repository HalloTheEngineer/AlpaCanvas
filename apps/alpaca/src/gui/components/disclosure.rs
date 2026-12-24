//! Collapsible section with an optional overlay opener.
//!
//! Long technical output stays available without competing with the primary
//! content: the preview is bounded and collapsed by default, and the "Open"
//! button lifts the same text into a full-window overlay.

use super::{button, ButtonTone};
use gtk4::prelude::*;
use gtk4::{
    pango, Box as GtkBox, Button, Label, Orientation, Revealer, RevealerTransitionType,
    ToggleButton,
};

pub(crate) struct Disclosure {
    pub root: GtkBox,
    pub toggle: ToggleButton,
    pub open: Button,
}

pub(crate) fn disclosure(title: &str, hint: &str, body: &impl IsA<gtk4::Widget>) -> Disclosure {
    let root = GtkBox::new(Orientation::Vertical, 0);
    root.add_css_class("ui-disclosure");

    let header = GtkBox::new(Orientation::Horizontal, 8);
    header.add_css_class("ui-disclosure-header");

    let toggle = ToggleButton::new();
    toggle.add_css_class("ui-disclosure-toggle");
    toggle.add_css_class("flat");
    toggle.set_hexpand(true);
    let arrow = Label::new(Some("▸"));
    arrow.add_css_class("ui-disclosure-arrow");
    let title_label = Label::new(Some(title));
    title_label.set_xalign(0.0);
    title_label.add_css_class("ui-disclosure-title");
    let content = GtkBox::new(Orientation::Horizontal, 8);
    content.append(&arrow);
    content.append(&title_label);
    toggle.set_child(Some(&content));
    header.append(&toggle);

    if !hint.is_empty() {
        let hint_label = Label::new(Some(hint));
        hint_label.add_css_class("ui-disclosure-hint");
        hint_label.set_ellipsize(pango::EllipsizeMode::End);
        header.append(&hint_label);
    }

    let open = button("Open", ButtonTone::Secondary);
    open.add_css_class("ui-disclosure-open");
    open.set_visible(false);
    header.append(&open);
    root.append(&header);

    let reveal = Revealer::new();
    reveal.set_transition_type(RevealerTransitionType::SlideDown);
    reveal.set_transition_duration(140);
    let inner = GtkBox::new(Orientation::Vertical, 6);
    inner.add_css_class("ui-disclosure-body");
    inner.append(body);
    reveal.set_child(Some(&inner));
    root.append(&reveal);

    {
        let reveal = reveal.clone();
        toggle.connect_toggled(move |toggle| {
            let active = toggle.is_active();
            reveal.set_reveal_child(active);
            arrow.set_text(if active { "▾" } else { "▸" });
        });
    }

    Disclosure { root, toggle, open }
}

impl Disclosure {
    pub(crate) fn set_expanded(&self, expanded: bool) {
        self.toggle.set_active(expanded);
    }

    pub(crate) fn is_expanded(&self) -> bool {
        self.toggle.is_active()
    }
}
