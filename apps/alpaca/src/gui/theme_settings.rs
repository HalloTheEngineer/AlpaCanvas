//! Appearance settings: theme picker, import/export, and editor entry points.

use crate::gui::persist::persist;
use crate::gui::AppState;
use alpa_client::ResolveOptions;
use gtk4::prelude::*;
use gtk4::{ApplicationWindow, Button, DropDown, Label, Orientation};
use std::cell::{Cell as StdCell, RefCell};
use std::rc::Rc;

use crate::gui::dev_actions;
use crate::gui::settings::section_label;
use crate::gui::theme;
use crate::gui::theme_editor;

pub(crate) fn appearance(
    parent: &ApplicationWindow,
    window: &gtk4::Window,
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
) -> (gtk4::Box, Rc<dyn Fn()>) {
    let parent = parent.clone();
    let dialog = window.clone();

    let body = gtk4::Box::new(Orientation::Vertical, 8);

    body.append(&section_label("THEME"));
    let choices = Rc::new(RefCell::new(theme::catalog(options)));
    let initial_names = choices
        .borrow()
        .iter()
        .map(|(_, name)| name.clone())
        .collect::<Vec<_>>();
    let initial_refs = initial_names.iter().map(String::as_str).collect::<Vec<_>>();
    let theme_model = gtk4::StringList::new(&initial_refs);
    let theme_dd = crate::gui::widgets::style_drop_down(&DropDown::new(
        Some(theme_model.clone()),
        None::<gtk4::Expression>,
    ));
    theme_dd.set_valign(gtk4::Align::Center);
    theme_dd.set_hexpand(true);
    let selected = choices
        .borrow()
        .iter()
        .position(|(id, _)| *id == state.borrow().settings.theme)
        .unwrap_or(0);
    theme_dd.set_selected(selected as u32);

    let refreshing = Rc::new(StdCell::new(false));
    let edit_button = Button::with_label("Edit");
    edit_button.add_css_class("flat");
    edit_button.set_sensitive(state.borrow().settings.theme.starts_with("custom:"));
    let new_button = Button::with_label("New custom…");
    new_button.add_css_class("flat");
    let import_button = Button::with_label("Import…");
    import_button.add_css_class("flat");
    let export_button = Button::with_label("Export…");
    export_button.add_css_class("flat");

    let theme_status = Label::new(None);
    theme_status.add_css_class("settings-row-detail");
    theme_status.set_xalign(0.0);
    theme_status.set_wrap(true);
    theme_status.set_max_width_chars(54);

    let refresh_themes: Rc<dyn Fn()> = Rc::new({
        let choices = choices.clone();
        let model = theme_model.clone();
        let options = options.clone();
        let state = state.clone();
        let dropdown = theme_dd.clone();
        let refreshing = refreshing.clone();
        let edit_button = edit_button.clone();
        move || {
            let list = theme::catalog(&options);
            *choices.borrow_mut() = list;
            refreshing.set(true);
            while model.n_items() > 0 {
                model.remove(0);
            }
            for (_, name) in choices.borrow().iter() {
                model.append(name);
            }
            let current = state.borrow().settings.theme.clone();
            if let Some(index) = choices.borrow().iter().position(|(id, _)| *id == current) {
                dropdown.set_selected(index as u32);
            }
            edit_button.set_sensitive(current.starts_with("custom:"));
            refreshing.set(false);
        }
    });

    dev_actions::set_settings_refresh(refresh_themes.clone());

    {
        let st = state.clone();
        let options = options.clone();
        let choices = choices.clone();
        let refreshing = refreshing.clone();
        let edit_button = edit_button.clone();
        theme_dd.connect_selected_notify(move |dropdown| {
            if refreshing.get() {
                return;
            }
            let Some((id, _)) = choices.borrow().get(dropdown.selected() as usize).cloned() else {
                return;
            };
            let theme = theme::load(&options, &id);
            st.borrow_mut().settings.theme = id.clone();
            theme::install_for(&theme, &st.borrow());
            theme::queue_redraw();
            persist(&options, &st);
            edit_button.set_sensitive(id.starts_with("custom:"));
        });
    }

    {
        let parent = parent.clone();
        let st = state.clone();
        let options = options.clone();
        let refresh = refresh_themes.clone();
        new_button.connect_clicked(move |_| {
            theme_editor::open(&parent, &st, &options, None, refresh.clone());
        });
    }
    {
        let parent = parent.clone();
        let st = state.clone();
        let options = options.clone();
        let refresh = refresh_themes.clone();
        edit_button.connect_clicked(move |_| {
            let id = st.borrow().settings.theme.clone();
            if id.starts_with("custom:") {
                theme_editor::open(&parent, &st, &options, Some(&id), refresh.clone());
            }
        });
    }
    {
        let dialog = dialog.clone();
        let st = state.clone();
        let options = options.clone();
        let choices = choices.clone();
        let refreshing = refreshing.clone();
        let model = theme_model.clone();
        let dropdown = theme_dd.clone();
        let status = theme_status.clone();
        import_button.connect_clicked(move |_| {
            let chooser = gtk4::FileChooserNative::new(
                Some("Import theme"),
                Some(&dialog),
                gtk4::FileChooserAction::Open,
                Some("Import"),
                Some("Cancel"),
            );
            let st = st.clone();
            let options = options.clone();
            let choices = choices.clone();
            let refreshing = refreshing.clone();
            let model = model.clone();
            let dropdown = dropdown.clone();
            let status = status.clone();
            chooser.connect_response(move |chooser, response| {
                if response == gtk4::ResponseType::Accept {
                    if let Some(path) = chooser.file().and_then(|file| file.path()) {
                        match theme::import_file(&options, &path) {
                            Ok(id) => {
                                let theme = theme::load(&options, &id);
                                st.borrow_mut().settings.theme = id.clone();
                                theme::install_for(&theme, &st.borrow());
                                theme::queue_redraw();
                                persist(&options, &st);
                                let list = theme::catalog(&options);
                                *choices.borrow_mut() = list;
                                refreshing.set(true);
                                while model.n_items() > 0 {
                                    model.remove(0);
                                }
                                for (_, name) in choices.borrow().iter() {
                                    model.append(name);
                                }
                                if let Some(index) =
                                    choices.borrow().iter().position(|(value, _)| *value == id)
                                {
                                    dropdown.set_selected(index as u32);
                                }
                                refreshing.set(false);
                                status.set_text("Theme imported.");
                            }
                            Err(error) => status.set_text(&format!("Import failed: {error}")),
                        }
                    }
                }
                chooser.destroy();
            });
            chooser.show();
        });
    }
    {
        let dialog = dialog.clone();
        let st = state.clone();
        let options = options.clone();
        let status = theme_status.clone();
        export_button.connect_clicked(move |_| {
            let id = st.borrow().settings.theme.clone();
            let chooser = gtk4::FileChooserNative::new(
                Some("Export theme"),
                Some(&dialog),
                gtk4::FileChooserAction::Save,
                Some("Export"),
                Some("Cancel"),
            );
            chooser.set_current_name("theme.toml");
            let options = options.clone();
            let status = status.clone();
            chooser.connect_response(move |chooser, response| {
                if response == gtk4::ResponseType::Accept {
                    if let Some(path) = chooser.file().and_then(|file| file.path()) {
                        match theme::export_file(&options, &id, &path) {
                            Ok(()) => status.set_text("Theme exported."),
                            Err(error) => status.set_text(&format!("Export failed: {error}")),
                        }
                    }
                }
                chooser.destroy();
            });
            chooser.show();
        });
    }

    let theme_row = gtk4::Box::new(Orientation::Vertical, 8);
    theme_row.add_css_class("settings-row");

    let theme_title = Label::new(Some("Theme"));
    theme_title.add_css_class("settings-row-title");
    theme_title.set_xalign(0.0);

    let theme_detail = Label::new(Some(
        "Built-in palettes and community presets. Custom themes use the color editor.",
    ));
    theme_detail.add_css_class("settings-row-detail");
    theme_detail.set_xalign(0.0);
    theme_detail.set_wrap(true);

    let theme_controls = gtk4::Box::new(Orientation::Horizontal, 6);
    theme_controls.append(&theme_dd);
    theme_controls.append(&new_button);
    theme_controls.append(&edit_button);
    theme_controls.append(&import_button);
    theme_controls.append(&export_button);

    theme_row.append(&theme_title);
    theme_row.append(&theme_detail);
    theme_row.append(&theme_controls);
    body.append(&theme_row);
    body.append(&theme_status);

    (body, refresh_themes)
}
