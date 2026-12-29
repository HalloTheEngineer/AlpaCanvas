//! Developer actions for the heatmap tab.

use super::{simple_action, string_action, HEATMAP};
use crate::gui::heatmap;
pub(super) fn register(app: &gtk4::Application) {
    simple_action(app, "dev-open-heatmap", || {
        HEATMAP.with(|slot| {
            if let Some(open) = slot.borrow().as_ref() {
                open();
            }
        });
    });
    string_action(app, "dev-heatmap-source", heatmap::dev_select);
    string_action(app, "dev-heatmap-tile", heatmap::dev_activate);
    simple_action(app, "dev-heatmap-editor", heatmap::dev_open_editor);
    simple_action(app, "dev-close-heatmap", heatmap::dev_close);
}
