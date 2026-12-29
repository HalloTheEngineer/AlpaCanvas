//! Developer handles shared by the action modules.

use super::enabled;
use crate::gui::app::Ui;
use crate::gui::AppState;
use alpa_client::ResolveOptions;
use gtk4::ApplicationWindow;
use std::cell::RefCell;
use std::rc::Rc;
thread_local! {
    static HANDLES: RefCell<Option<Handles>> = const { RefCell::new(None) };
    /// The update-loop handle, so developer actions can feed the same code path
    /// the engine uses instead of poking state directly.
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
}

pub(crate) struct Handles {
    pub(crate) window: ApplicationWindow,
    pub(crate) state: Rc<RefCell<AppState>>,
    pub(crate) options: ResolveOptions,
}

pub(crate) fn install_handles(handles: Handles) {
    HANDLES.with(|slot| *slot.borrow_mut() = Some(handles));
}

pub(crate) fn with_handles(callback: impl FnOnce(&Handles)) {
    HANDLES.with(|slot| {
        if let Some(handles) = slot.borrow().as_ref() {
            callback(handles);
        }
    });
}

pub(crate) fn register_ui(ui: &Ui) {
    if !enabled() {
        return;
    }
    UI.with(|slot| *slot.borrow_mut() = Some(ui.clone()));
}

pub(crate) fn with_ui(callback: impl FnOnce(&Ui)) -> bool {
    UI.with(|slot| {
        let ui = slot.borrow();
        let Some(ui) = ui.as_ref() else {
            return false;
        };
        callback(ui);
        true
    })
}
