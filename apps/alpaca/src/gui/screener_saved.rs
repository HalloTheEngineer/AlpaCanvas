//! Saved screener controls and persistence wiring.

use super::persist::persist;
use super::screener;
use super::AppState;
use alpa_client::ResolveOptions;
use alpa_domain::{ScreenProvider, ScreenQuery};
use gtk4::prelude::*;
use gtk4::{Button, DropDown, Entry, Expression, Label, StringList};
use std::cell::RefCell;
use std::rc::Rc;

/// Why a saved screen's provider cannot run right now.
fn unavailable_note(provider: ScreenProvider) -> &'static str {
    match provider {
        ScreenProvider::Webull => "Webull is off; set ALPA_WEBULL to include screener",
        _ => "this provider is not available",
    }
}

/// The saved-screen row: picker, name field, save, and delete.
pub(crate) fn row(controls: &SavedControls) -> gtk4::Box {
    let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    row.append(&controls.dropdown);
    row.append(&controls.name);
    row.append(&controls.save);
    row.append(&controls.delete);
    row
}

pub(crate) struct SavedControls {
    pub(crate) dropdown: DropDown,
    pub(crate) name: Entry,
    pub(crate) save: Button,
    pub(crate) delete: Button,
    model: StringList,
}

pub(crate) fn build() -> SavedControls {
    let model = StringList::new(&["Saved screens"]);
    let dropdown = crate::gui::widgets::style_drop_down(&DropDown::new(
        Some(model.clone()),
        None::<Expression>,
    ));
    dropdown.set_valign(gtk4::Align::Center);
    dropdown.set_hexpand(true);
    let name = Entry::new();
    name.set_placeholder_text(Some("Screen name"));
    name.set_width_chars(18);
    let save = Button::with_label("Save");
    let delete = Button::with_label("Delete");
    SavedControls {
        dropdown,
        name,
        save,
        delete,
        model,
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn wire(
    controls: SavedControls,
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
    provider_dd: &DropDown,
    current_query: Rc<dyn Fn() -> Result<ScreenQuery, String>>,
    status: &Label,
    apply_provider: Rc<dyn Fn(ScreenProvider)>,
    populate: Rc<dyn Fn(&ScreenQuery)>,
    providers: Rc<Vec<ScreenProvider>>,
) {
    let rebuild: Rc<dyn Fn()> = Rc::new({
        let state = state.clone();
        let model = controls.model.clone();
        let dropdown = controls.dropdown.clone();
        move || {
            while model.n_items() > 0 {
                model.remove(0);
            }
            model.append("Saved screens");
            for screen in &state.borrow().markets.screens {
                model.append(&screen.name);
            }
            dropdown.set_selected(0);
        }
    });

    {
        let state = state.clone();
        let options = options.clone();
        let current_query = current_query.clone();
        let rebuild = rebuild.clone();
        let status = status.clone();
        let name = controls.name.clone();
        controls.save.connect_clicked(move |_| {
            let mut query = match current_query() {
                Ok(query) => query,
                Err(error) => {
                    status.set_text(&error);
                    return;
                }
            };
            query.offset = 0;
            let provider = state.borrow().markets.screener.provider;
            match screener::save_screen(&state, &name.text(), provider, query) {
                Ok(()) => {
                    persist(&options, &state);
                    name.set_text("");
                    rebuild();
                    status.set_text("Screen saved.");
                }
                Err(error) => status.set_text(&error),
            }
        });
    }

    {
        let state = state.clone();
        let options = options.clone();
        let dropdown = controls.dropdown.clone();
        let rebuild = rebuild.clone();
        let status = status.clone();
        controls.delete.connect_clicked(move |_| {
            let index = dropdown.selected() as usize;
            if index == 0 {
                return;
            }
            let name = state
                .borrow()
                .markets
                .screens
                .get(index - 1)
                .map(|screen| screen.name.clone());
            if let Some(name) = name {
                screener::delete_screen(&state, &name);
                persist(&options, &state);
                rebuild();
                status.set_text("Screen deleted.");
            }
        });
    }

    {
        let state = state.clone();
        let options = options.clone();
        let status = status.clone();
        let populate = populate.clone();
        let apply_provider = apply_provider.clone();
        let provider_dd = provider_dd.clone();
        controls.dropdown.connect_selected_notify(move |dropdown| {
            let index = dropdown.selected() as usize;
            if index == 0 {
                return;
            }
            let saved = state
                .borrow()
                .markets
                .screens
                .get(index - 1)
                .map(|screen| (screen.provider, screen.query.clone()));
            if let Some((provider, query)) = saved {
                // The filters are restored whether or not the provider can run,
                // so a saved Webull screen is still there once its capability
                // is switched on.
                populate(&query);
                let Some(index) = providers.iter().position(|entry| *entry == provider) else {
                    // Selecting it must not leave the picker and the state
                    // disagreeing about which provider is active.
                    status.set_text(&format!(
                        "Saved screen uses {} · {}",
                        provider.label(),
                        unavailable_note(provider)
                    ));
                    return;
                };
                state.borrow_mut().markets.screener.provider = provider;
                provider_dd.set_selected(index as u32);
                apply_provider(provider);
                persist(&options, &state);
                status.set_text("Loaded saved screen.");
                screener::run(&state, &options, query);
            }
        });
    }

    rebuild();
}
