//! Developer actions for the overview popover.

use super::{simple_action, string_action, with_handles};
use crate::gui::overview;
pub(super) fn register(app: &gtk4::Application) {
    string_action(app, "dev-open-overview", |value| {
        with_handles(|handles| {
            overview::open(&handles.window, &handles.state, &handles.options, value)
        });
    });
    string_action(app, "dev-overview-tab", overview::show_tab);
    simple_action(app, "dev-close-overview", overview::close_all);
}
