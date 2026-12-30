//! Custom theme color editor.

use crate::gui::persist::persist;
use crate::gui::scroll_motion::scrolled_window as scroll_window;
use crate::gui::{components, theme, AppState};
use alpa_client::ResolveOptions;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{ApplicationWindow, Label, Orientation};
use std::cell::{Cell as StdCell, RefCell};
use std::rc::Rc;

use crate::gui::dev_actions;
use crate::gui::{chrome, settings};
use alpa_theme::{Color, Token, TokenGroup};

const GROUPS: [TokenGroup; 7] = [
    TokenGroup::Surfaces,
    TokenGroup::Text,
    TokenGroup::Market,
    TokenGroup::Chart,
    TokenGroup::Candles,
    TokenGroup::Drawings,
    TokenGroup::Series,
];

pub(crate) fn open(
    parent: &ApplicationWindow,
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
    edit_id: Option<&str>,
    on_saved: Rc<dyn Fn()>,
) {
    let original = theme::active();
    let working = Rc::new(RefCell::new(match edit_id {
        Some(id) => theme::load(options, id),
        None => original.clone(),
    }));

    let frame = chrome::dialog(parent, "Theme editor", 560, 780, true, true, false);
    // Escape reverts the live preview before closing.
    frame.set_escape_closes(false);
    let dialog = frame.window.clone();

    let body = components::settings_body();
    body.append(&components::dialog_title("Theme editor"));

    let name = gtk4::Entry::new();
    name.set_text(&working.borrow().name);
    name.set_placeholder_text(Some("Theme name"));
    body.append(&name);

    let status = components::wrapped_text(
        "Changes apply immediately. Save to keep them.",
        components::ROW_DETAIL_CLASS,
    );
    status.set_max_width_chars(60);
    body.append(&status);

    let widgets: Rc<RefCell<Vec<(Token, gtk4::ColorButton, Label)>>> =
        Rc::new(RefCell::new(Vec::new()));

    let apply_color: Rc<dyn Fn(Token, Color)> = {
        let working = working.clone();
        let state = state.clone();
        let widgets = widgets.clone();
        Rc::new(move |token, color| {
            working.borrow_mut().set(token, color);
            if let Some((_, swatch, hex)) = widgets
                .borrow()
                .iter()
                .find(|(entry, _, _)| *entry == token)
            {
                swatch.set_rgba(&gdk_rgba(color));
                hex.set_text(&color.hex());
            }
            theme::install_for(&working.borrow(), &state.borrow());
            theme::queue_redraw();
        })
    };

    for group in GROUPS {
        body.append(&settings::section_label(group.label()));
        for token in Token::ALL
            .iter()
            .copied()
            .filter(|token| token.group() == group)
        {
            let row = gtk4::Box::new(Orientation::Horizontal, 8);
            row.add_css_class("settings-row");

            let label = Label::new(Some(token.label()));
            label.set_xalign(0.0);
            label.set_hexpand(true);

            let color = working.borrow().get(token);
            let swatch = gtk4::ColorButton::new();
            swatch.set_use_alpha(true);
            swatch.set_rgba(&gdk_rgba(color));
            swatch.set_tooltip_text(Some("Choose a color"));

            let hex = Label::new(Some(&color.hex()));
            hex.add_css_class("shortcut-key");
            hex.set_width_chars(10);

            {
                let apply_color = apply_color.clone();
                swatch.connect_color_set(move |button| {
                    let rgba = button.rgba();
                    let color = Color {
                        r: (rgba.red() * 255.0).round() as u8,
                        g: (rgba.green() * 255.0).round() as u8,
                        b: (rgba.blue() * 255.0).round() as u8,
                        a: (rgba.alpha() * 255.0).round() as u8,
                    };
                    apply_color(token, color);
                });
            }

            let reset = components::icon_button("edit-undo-symbolic", "Reset this color");
            {
                let apply_color = apply_color.clone();
                let original = original.clone();
                reset.connect_clicked(move |_| {
                    apply_color(token, original.get(token));
                });
            }

            row.append(&label);
            row.append(&swatch);
            row.append(&hex);
            row.append(&reset);
            body.append(&row);
            widgets.borrow_mut().push((token, swatch, hex));
        }
    }

    let reset_all = components::button("Reset all", components::ButtonTone::Secondary);
    {
        let working = working.clone();
        let original = original.clone();
        let state = state.clone();
        let widgets = widgets.clone();
        let status = status.clone();
        reset_all.connect_clicked(move |_| {
            *working.borrow_mut() = original.clone();
            for (token, swatch, hex) in widgets.borrow().iter() {
                let color = original.get(*token);
                swatch.set_rgba(&gdk_rgba(color));
                hex.set_text(&color.hex());
            }
            theme::install_for(&working.borrow(), &state.borrow());
            theme::queue_redraw();
            status.set_text("Colors reset.");
        });
    }

    let cancel = components::button("Cancel", components::ButtonTone::Secondary);
    let save = components::button("Save theme", components::ButtonTone::Primary);
    let committed = Rc::new(StdCell::new(false));
    {
        let dialog = dialog.clone();
        let state = state.clone();
        let original = original.clone();
        cancel.connect_clicked(move |_| {
            theme::install_for(&original, &state.borrow());
            theme::queue_redraw();
            dialog.close();
        });
    }
    {
        let dialog = dialog.clone();
        let state = state.clone();
        let options = options.clone();
        let working = working.clone();
        let name = name.clone();
        let status = status.clone();
        let committed = committed.clone();
        save.connect_clicked(move |_| {
            let value = name.text().to_string();
            let result = theme::save_custom(&options, &value, &working.borrow());
            match result {
                Ok(id) => {
                    let theme = working.borrow().clone();
                    state.borrow_mut().settings.theme = id;
                    theme::install_for(&theme, &state.borrow());
                    theme::queue_redraw();
                    persist(&options, &state);
                    on_saved();
                    committed.set(true);
                    dialog.close();
                }
                Err(error) => status.set_text(&error),
            }
        });
    }

    if dev_actions::enabled() {
        let name_entry = name.clone();
        let save_button = save.clone();
        let cancel_button = cancel.clone();
        dev_actions::register_editor(dev_actions::EditorHandle {
            window: dialog.clone(),
            set_token: apply_color.clone(),
            save: Rc::new(move |value| {
                name_entry.set_text(value);
                save_button.emit_clicked();
            }),
            cancel: Rc::new(move || cancel_button.emit_clicked()),
        });
        dialog.connect_destroy(|_| dev_actions::clear_editor());
    }

    let actions = components::action_row();
    actions.append(&reset_all);
    actions.append(&cancel);
    actions.append(&save);
    body.append(&actions);

    let scroll = scroll_window();
    scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scroll.set_child(Some(&body));
    scroll.set_vexpand(true);
    frame.content.append(&scroll);

    {
        let dialog_for_close = dialog.clone();
        let state = state.clone();
        let original = original.clone();
        let keys = gtk4::EventControllerKey::new();
        keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gtk4::gdk::Key::Escape {
                theme::install_for(&original, &state.borrow());
                theme::queue_redraw();
                dialog_for_close.close();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        dialog.add_controller(keys);
    }

    {
        let state = state.clone();
        let original = original.clone();
        dialog.connect_close_request(move |_| {
            if !committed.get() {
                theme::install_for(&original, &state.borrow());
                theme::queue_redraw();
            }
            glib::Propagation::Proceed
        });
    }

    dialog.present();
}

fn gdk_rgba(color: Color) -> gtk4::gdk::RGBA {
    gtk4::gdk::RGBA::new(
        f32::from(color.r) / 255.0,
        f32::from(color.g) / 255.0,
        f32::from(color.b) / 255.0,
        f32::from(color.a) / 255.0,
    )
}
