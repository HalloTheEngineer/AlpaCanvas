//! Watchlist create/rename/delete dialogs.

use super::*;

pub(crate) fn prompt_watchlist_name(
    parent: &ApplicationWindow,
    title: &str,
    initial: &str,
    validate: NameValidator,
    accept: NameAccept,
) {
    let frame = chrome::dialog(parent, title, 420, 240, true, true, false);
    let dialog = frame.window.clone();

    let body = gtk4::Box::new(Orientation::Vertical, 10);
    body.set_margin_top(18);
    body.set_margin_bottom(16);
    body.set_margin_start(18);
    body.set_margin_end(18);

    let heading = Label::new(Some(title));
    heading.add_css_class("settings-title");
    heading.set_xalign(0.0);
    body.append(&heading);

    let entry = gtk4::Entry::new();
    entry.set_text(initial);
    entry.set_activates_default(true);
    body.append(&entry);

    let error = Label::new(None);
    error.add_css_class("settings-row-detail");
    error.set_xalign(0.0);
    error.set_visible(false);
    body.append(&error);

    let actions = gtk4::Box::new(Orientation::Horizontal, 8);
    actions.set_halign(gtk4::Align::End);
    let cancel = Button::with_label("Cancel");
    let save = Button::with_label("Save");
    save.add_css_class("suggested-action");
    actions.append(&cancel);
    actions.append(&save);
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
    {
        let dialog_for_keys = dialog.clone();
        let keys = gtk4::EventControllerKey::new();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gtk4::gdk::Key::Escape {
                dialog_for_keys.close();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        dialog.add_controller(keys);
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
    let frame = chrome::dialog(parent, "Delete watchlist", 420, 240, true, true, false);
    let dialog = frame.window.clone();

    let body = gtk4::Box::new(Orientation::Vertical, 10);
    body.set_margin_top(18);
    body.set_margin_bottom(16);
    body.set_margin_start(18);
    body.set_margin_end(18);

    let heading = Label::new(Some("Delete watchlist?"));
    heading.add_css_class("settings-title");
    heading.set_xalign(0.0);
    body.append(&heading);

    let detail = Label::new(Some(&format!(
        "\"{name}\" will be removed. Its symbols stay available in other lists and the chart."
    )));
    detail.add_css_class("settings-row-detail");
    detail.set_xalign(0.0);
    detail.set_wrap(true);
    detail.set_max_width_chars(48);
    body.append(&detail);

    let actions = gtk4::Box::new(Orientation::Horizontal, 8);
    actions.set_halign(gtk4::Align::End);
    let cancel = Button::with_label("Cancel");
    let delete = Button::with_label("Delete");
    delete.add_css_class("destructive-action");
    actions.append(&cancel);
    actions.append(&delete);
    body.append(&actions);
    frame.content.append(&body);

    {
        let dialog = dialog.clone();
        cancel.connect_clicked(move |_| dialog.close());
    }
    {
        let dialog = dialog.clone();
        delete.connect_clicked(move |_| {
            on_confirm();
            dialog.close();
        });
    }
    {
        let dialog_for_keys = dialog.clone();
        let keys = gtk4::EventControllerKey::new();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gtk4::gdk::Key::Escape {
                dialog_for_keys.close();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        dialog.add_controller(keys);
    }

    dialog.present();
}
