use super::{enabled, EditorHandle, EDITOR, SETTINGS, SETTINGS_REFRESH, SETTINGS_STACK};
use crate::gui::persist::persist;
use crate::gui::{theme, AppState};
use alpa_client::ResolveOptions;
use gtk4::prelude::*;
use gtk4::Application;
use std::cell::RefCell;
use std::rc::Rc;
pub(super) fn apply_theme(options: &ResolveOptions, state: &Rc<RefCell<AppState>>, id: &str) {
    if id.is_empty() {
        return;
    }
    let selected = theme::load(options, id);
    theme::install_for(&selected, &state.borrow());
    state.borrow_mut().settings.theme = id.to_string();
    persist(options, state);
    theme::queue_redraw();
    refresh_settings();
}

pub(super) fn refresh_settings() {
    SETTINGS_REFRESH.with(|slot| {
        if let Some(refresh) = slot.borrow().as_ref() {
            refresh();
        }
    });
}

pub(crate) fn register_settings(window: gtk4::Window, stack: gtk4::Stack) {
    if !enabled() {
        return;
    }
    SETTINGS.with(|slot| *slot.borrow_mut() = Some(window));
    SETTINGS_STACK.with(|slot| *slot.borrow_mut() = Some(stack));
}

pub(crate) fn clear_settings() {
    SETTINGS.with(|slot| *slot.borrow_mut() = None);
    SETTINGS_STACK.with(|slot| *slot.borrow_mut() = None);
    SETTINGS_REFRESH.with(|slot| *slot.borrow_mut() = None);
}

pub(crate) fn set_settings_refresh(refresh: Rc<dyn Fn()>) {
    if !enabled() {
        return;
    }
    SETTINGS_REFRESH.with(|slot| *slot.borrow_mut() = Some(refresh));
}

pub(crate) fn register_editor(handle: EditorHandle) {
    if !enabled() {
        return;
    }
    EDITOR.with(|slot| *slot.borrow_mut() = Some(handle));
}

pub(crate) fn clear_editor() {
    EDITOR.with(|slot| *slot.borrow_mut() = None);
}

pub(super) fn editor() -> Option<EditorHandle> {
    EDITOR.with(|slot| {
        slot.borrow().as_ref().map(|handle| EditorHandle {
            window: handle.window.clone(),
            set_token: handle.set_token.clone(),
            save: handle.save.clone(),
            cancel: handle.cancel.clone(),
        })
    })
}

pub(super) fn simple_action(app: &Application, name: &str, callback: impl Fn() + 'static) {
    let action = gtk4::gio::SimpleAction::new(name, None);
    action.connect_activate(move |_, _| callback());
    app.add_action(&action);
}

pub(super) fn string_action(app: &Application, name: &str, callback: impl Fn(&str) + 'static) {
    let action = gtk4::gio::SimpleAction::new(name, Some(gtk4::glib::VariantTy::STRING));
    action.connect_activate(move |_, parameter| {
        if let Some(value) = parameter.and_then(|value| value.str()) {
            callback(value);
        }
    });
    app.add_action(&action);
}
