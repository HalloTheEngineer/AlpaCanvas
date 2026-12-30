//! Keyboard shortcut settings.

use crate::gui::persist::persist;
use crate::gui::AppState;
use alpa_client::ResolveOptions;
use gtk4::prelude::*;
use gtk4::Orientation;
use std::cell::RefCell;
use std::rc::Rc;

use super::{section_label, settings_row, shortcut_row};
use crate::gui::keybind_editor::{self, KeybindEditor};

pub(crate) fn build(
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
) -> (gtk4::Box, KeybindEditor) {
    let body = gtk4::Box::new(Orientation::Vertical, 8);
    let editor = keybind_editor::build(&body, state, options);

    body.append(&section_label("TAB NAVIGATION"));
    let recent = crate::gui::widgets::switch();
    recent.set_valign(gtk4::Align::Center);
    recent.set_active(state.borrow().settings.recent_tab_switching);
    {
        let state = state.clone();
        let options = options.clone();
        recent.connect_active_notify(move |control| {
            let enabled = control.is_active();
            let changed = {
                let mut state = state.borrow_mut();
                if state.settings.recent_tab_switching == enabled {
                    false
                } else {
                    state.settings.recent_tab_switching = enabled;
                    true
                }
            };
            if changed && !enabled {
                crate::gui::tabs::cancel_recent();
            }
            if changed {
                persist(&options, &state);
            }
        });
    }
    body.append(&settings_row(
        "Recent tab switching",
        "Hold Ctrl and press Tab to walk recently used tabs; release Ctrl to commit. Ctrl+Shift+Tab reverses. When off, Tab shortcuts follow tab-bar order.",
        &recent,
    ));

    body.append(&section_label("FIXED SHORTCUTS"));
    for (keys, action) in [("Esc", "Close dialogs"), ("Scroll", "Zoom the price chart")] {
        body.append(&shortcut_row(keys, action));
    }
    (body, editor)
}
