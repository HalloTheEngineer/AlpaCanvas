//! Watchlist create/rename/delete dialogs.

use crate::gui::app::{NameAccept, NameValidator};
use crate::gui::{chrome, components};
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::ApplicationWindow;
use std::rc::Rc;

pub(crate) fn prompt_watchlist_name(
    parent: &ApplicationWindow,
    title: &str,
    initial: &str,
    validate: NameValidator,
    accept: NameAccept,
) {
    let frame = chrome::dialog(parent, title, 420, 240, true, true, false);
    let dialog = frame.window.clone();

    let body = components::form_body();
    body.append(&components::dialog_title(title));

    let entry = gtk4::Entry::new();
    entry.set_text(initial);
    entry.set_activates_default(true);
    body.append(&entry);

    let error = components::dialog_error();
    body.append(&error);

    let (actions, cancel, save) =
        components::dialog_form_actions("Cancel", "Save", components::ButtonTone::Primary);
    body.append(&actions);
    frame.content.append(&body);

    {
        let dialog = dialog.clone();
        cancel.connect_clicked(move |_| dialog.close());
    }
    let submit: Rc<dyn Fn()> = Rc::new({
        let dialog = dialog.clone();
        let entry = entry.clone();
        let error = error.clone();
        let validate = validate.clone();
        let accept = accept.clone();
        move || match validate(entry.text().as_str()) {
            Ok(name) => {
                accept(name);
                dialog.close();
            }
            Err(message) => {
                error.set_text(&message);
                error.set_visible(true);
            }
        }
    });
    {
        let submit = submit.clone();
        save.connect_clicked(move |_| submit());
    }
    {
        let submit = submit.clone();
        entry.connect_activate(move |_| submit());
    }

    dialog.present();
    let entry = entry.clone();
    glib::idle_add_local_once(move || {
        entry.grab_focus();
        entry.select_region(0, -1);
    });
}

pub(crate) fn confirm_delete_watchlist(
    parent: &ApplicationWindow,
    name: &str,
    on_confirm: Rc<dyn Fn()>,
) {
    components::confirm(
        parent.upcast_ref(),
        components::ConfirmSpec {
            title: "Delete watchlist",
            heading: "Delete watchlist?",
            detail: &format!(
                "\"{name}\" will be removed. Its symbols stay available in other lists and the chart."
            ),
            confirm: "Delete",
        },
        move || {
            on_confirm();
            true
        },
    );
}
