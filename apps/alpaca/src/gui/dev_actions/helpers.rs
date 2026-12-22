use super::*;

pub(super) fn apply_theme(options: &ResolveOptions, state: &Rc<RefCell<AppState>>, id: &str) {
    if id.is_empty() {
        return;
    }
    let selected = theme::load(options, id);
    theme::install_for(&selected, &state.borrow());
    state.borrow_mut().theme = id.to_string();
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

pub(crate) fn register_search(entry: &gtk4::Entry) {
    SEARCH.with(|slot| *slot.borrow_mut() = Some(entry.clone()));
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
