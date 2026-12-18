//! Keyboard shortcut settings.

use super::super::*;
use super::{section_label, shortcut_row};
use crate::gui::keybind_editor::{self, KeybindEditor};

pub(crate) fn build(
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
) -> (gtk4::Box, KeybindEditor) {
    let body = gtk4::Box::new(Orientation::Vertical, 8);
    let editor = keybind_editor::build(&body, state, options);

    body.append(&section_label("FIXED SHORTCUTS"));
    for (keys, action) in [("Esc", "Close dialogs"), ("Scroll", "Zoom the price chart")] {
        body.append(&shortcut_row(keys, action));
    }
    (body, editor)
}
