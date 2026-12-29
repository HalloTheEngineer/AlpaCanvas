//! Developer actions for tabs and the account toggle.

use super::helpers::refresh_settings;
use super::{simple_action, string_action, with_handles};
use crate::gui::persist::persist;
use crate::gui::tabs;
pub(super) fn register(app: &gtk4::Application) {
    simple_action(app, "dev-new-tab", tabs::new_tab);
    simple_action(app, "dev-close-tab", tabs::close_active);
    simple_action(app, "dev-reopen-tab", tabs::reopen_closed);
    simple_action(app, "dev-next-tab", tabs::next_tab);
    simple_action(app, "dev-previous-tab", tabs::previous_tab);
    string_action(app, "dev-set-recent-tab-switching", |value| {
        let enabled = match value.trim() {
            "on" | "true" | "1" => true,
            "off" | "false" | "0" => false,
            _ => {
                tracing::warn!(%value, "invalid recent-tab switching setting");
                return;
            }
        };
        with_handles(|handles| {
            handles.state.borrow_mut().settings.recent_tab_switching = enabled;
            if !enabled {
                tabs::cancel_recent();
            }
            persist(&handles.options, &handles.state);
            refresh_settings();
        });
    });
    simple_action(app, "dev-toggle-account", tabs::toggle_account);
    string_action(app, "dev-activate-tab", |value| {
        tabs::activate_by_title(value);
    });
    string_action(app, "dev-open-tab", |value| {
        tabs::open_parameter(value);
    });
}
