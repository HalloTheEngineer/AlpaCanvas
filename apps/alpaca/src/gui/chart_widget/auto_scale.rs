//! Toolbar synchronization for automatic price scaling.

use gtk4::prelude::*;
use std::cell::RefCell;

thread_local! {
    static AUTO_SCALE_TOGGLE: RefCell<Option<gtk4::ToggleButton>> = const { RefCell::new(None) };
}

/// Register the chart toolbar's Auto toggle so gestures can turn it off.
pub(crate) fn register_auto_scale(button: &gtk4::ToggleButton) {
    AUTO_SCALE_TOGGLE.with(|slot| *slot.borrow_mut() = Some(button.clone()));
}

/// Keep the toolbar's Auto toggle in sync without re-entering its handler.
pub(crate) fn sync_auto_scale(active: bool) {
    AUTO_SCALE_TOGGLE.with(|slot| {
        if let Some(button) = slot.borrow().as_ref() {
            button.set_active(active);
        }
    });
}

/// Current toolbar state for developer diagnostics.
pub(crate) fn auto_scale_toggle_active() -> Option<bool> {
    AUTO_SCALE_TOGGLE.with(|slot| slot.borrow().as_ref().map(|button| button.is_active()))
}
