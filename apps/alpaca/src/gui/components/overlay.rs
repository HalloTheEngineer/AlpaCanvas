//! Modal overlay for long, hard-to-scan content.
//!
//! A disclosure keeps a bounded preview inside the page; the overlay opens the
//! same text in a resizable window so raw JSON and telemetry stay readable
//! without stretching the layout.

use super::{action_row, button, label, settings_body, ButtonTone};
use crate::gui::chrome;
use gtk4::prelude::*;
use gtk4::{pango, Window};
use std::cell::RefCell;

thread_local! {
    static LAST_OPENED: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Title of the most recently opened overlay, for developer diagnostics.
pub(crate) fn last_opened() -> Option<String> {
    LAST_OPENED.with(|slot| slot.borrow().clone())
}

pub(crate) struct OverlaySpec<'a> {
    pub title: &'a str,
    pub subtitle: &'a str,
    pub text: &'a str,
}

/// Open `spec` in a modal, resizable window.
///
/// Returns false when the anchor is not attached to a window yet, which only
/// happens if a caller opens the overlay before the page is mapped.
/// Open custom content in the shared modal frame.
pub(crate) fn open_panel(
    anchor: &impl IsA<gtk4::Widget>,
    title: &str,
    subtitle: &str,
    content: &impl IsA<gtk4::Widget>,
    footer: &gtk4::Box,
) -> bool {
    let Some(parent) = anchor.root().and_downcast::<Window>() else {
        return false;
    };
    let frame = chrome::dialog_window(&parent, title, 1000, 780, true, true, true);
    let body = settings_body();
    if !subtitle.is_empty() {
        let subtitle = label(subtitle, "ui-muted");
        subtitle.set_wrap(true);
        subtitle.set_max_width_chars(96);
        body.append(&subtitle);
    }
    body.append(content);
    body.append(footer);
    frame.content.append(&body);
    LAST_OPENED.with(|slot| *slot.borrow_mut() = Some(title.to_string()));
    frame.window.present();
    true
}

pub(crate) fn open_text(anchor: &impl IsA<gtk4::Widget>, spec: OverlaySpec<'_>) -> bool {
    let Some(parent) = anchor.root().and_downcast::<Window>() else {
        return false;
    };
    let frame = chrome::dialog_window(&parent, spec.title, 980, 760, true, true, true);
    let body = settings_body();

    if !spec.subtitle.is_empty() {
        let subtitle = label(spec.subtitle, "ui-muted");
        subtitle.set_wrap(true);
        subtitle.set_max_width_chars(96);
        body.append(&subtitle);
    }

    let text = label(spec.text, "ui-code");
    text.set_selectable(true);
    // Keep the initial focus off the label so its text does not start selected.
    text.set_can_focus(false);
    text.set_wrap(true);
    text.set_wrap_mode(pango::WrapMode::Char);
    text.set_width_chars(1);
    let scroll = crate::gui::scroll_motion::scrolled_window();
    crate::gui::scroll_motion::probe(&scroll, "overlay-text");
    scroll.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Automatic);
    scroll.set_vexpand(true);
    scroll.set_child(Some(&text));
    body.append(&scroll);

    let actions = action_row();
    let count = label(
        &format!("{} characters", spec.text.chars().count()),
        "ui-muted",
    );
    count.set_hexpand(true);
    actions.append(&count);
    let copy = button("Copy", ButtonTone::Secondary);
    {
        let window = frame.window.clone();
        let value = spec.text.to_string();
        copy.connect_clicked(move |_| {
            window.clipboard().set_text(&value);
        });
    }
    actions.append(&copy);
    let close = button("Close", ButtonTone::Primary);
    {
        let window = frame.window.clone();
        close.connect_clicked(move |_| window.close());
    }
    actions.append(&close);
    body.append(&actions);

    frame.content.append(&body);
    LAST_OPENED.with(|slot| *slot.borrow_mut() = Some(spec.title.to_string()));
    frame.window.present();
    true
}
