//! Dialog bodies, actions, and confirmations.

use super::button::{action_row, button, ButtonTone};
use super::text::{label, wrapped_text};
use crate::style::{space, Space};
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Label, Orientation};

/// Padding and spacing used by short form dialogs.
pub(crate) fn form_body() -> GtkBox {
    let body = GtkBox::new(Orientation::Vertical, 10);
    body.set_margin_top(space(Space::Huge));
    body.set_margin_bottom(space(Space::Xxxl));
    body.set_margin_start(space(Space::Huge));
    body.set_margin_end(space(Space::Huge));
    body
}

/// Padding and spacing used by scrollable settings-style dialogs.
pub(crate) fn settings_body() -> GtkBox {
    let body = GtkBox::new(Orientation::Vertical, 8);
    body.add_css_class("settings-body");
    body.set_vexpand(true);
    body.set_margin_top(space(Space::Xxxl));
    body.set_margin_bottom(space(Space::Xxl));
    body.set_margin_start(space(Space::Xxxl));
    body.set_margin_end(space(Space::Xxxl));
    body
}

/// Dialog heading.
pub(crate) fn title(text: &str) -> Label {
    label(text, "ui-dialog-title")
}

/// Hidden validation label that dialogs reveal on error.
pub(crate) fn error_label() -> Label {
    let error = label("", super::forms::ROW_DETAIL_CLASS);
    error.set_visible(false);
    error
}

/// Standard cancel/confirm pair inside an action row.
///
/// Returns the row and both buttons; the caller wires cancel to close and
/// confirm to its own validation.
pub(crate) fn form_actions(
    cancel_text: &str,
    confirm_text: &str,
    tone: ButtonTone,
) -> (GtkBox, gtk4::Button, gtk4::Button) {
    let row = action_row();
    let cancel = button(cancel_text, ButtonTone::Secondary);
    let confirm = button(confirm_text, tone);
    row.append(&cancel);
    row.append(&confirm);
    (row, cancel, confirm)
}

/// Details of a destructive confirmation.
pub(crate) struct ConfirmSpec<'a> {
    pub title: &'a str,
    pub heading: &'a str,
    pub detail: &'a str,
    pub confirm: &'a str,
}

/// Ask before a destructive action.
///
/// The callback returns whether the dialog may close, so a failed save can
/// keep the confirmation open.
pub(crate) fn confirm(
    parent: &gtk4::Window,
    spec: ConfirmSpec<'_>,
    on_confirm: impl Fn() -> bool + 'static,
) {
    let frame = crate::gui::chrome::dialog_window(parent, spec.title, 420, 240, false, true, true);
    let dialog = frame.window.clone();

    let body = form_body();
    body.append(&title(spec.heading));
    let detail = wrapped_text(spec.detail, super::forms::ROW_DETAIL_CLASS);
    detail.set_max_width_chars(48);
    body.append(&detail);
    let (actions, cancel, confirm) = form_actions("Cancel", spec.confirm, ButtonTone::Danger);
    body.append(&actions);
    frame.content.append(&body);

    {
        let dialog = dialog.clone();
        cancel.connect_clicked(move |_| dialog.close());
    }
    {
        let dialog = dialog.clone();
        confirm.connect_clicked(move |_| {
            if on_confirm() {
                dialog.close();
            }
        });
    }
    dialog.present();
}
