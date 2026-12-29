//! Developer actions for the Settings window itself.

use super::helpers::clear_settings;
use super::{simple_action, string_action, with_handles, SETTINGS, SETTINGS_STACK};
use crate::gui::settings;
use gtk4::prelude::*;
pub(super) fn register(app: &gtk4::Application) {
    simple_action(app, "dev-open-settings", || {
        with_handles(|handles| {
            settings::open_settings(&handles.window, &handles.state, &handles.options)
        });
    });
    string_action(app, "dev-settings-page", |value| {
        SETTINGS_STACK.with(|slot| {
            if let Some(stack) = slot.borrow().as_ref() {
                if !settings::select_page(stack, value.trim()) {
                    tracing::warn!(%value, "unknown Settings page");
                }
            }
        });
    });
    string_action(app, "dev-settings-search", |value| {
        if !settings::settings_search::dev_set_query(value) {
            tracing::warn!("Settings is not open");
        }
    });
    simple_action(app, "dev-settings-search-activate", || {
        settings::settings_search::dev_activate_first();
    });
    simple_action(app, "dev-close-settings", || {
        let window = SETTINGS.with(|slot| slot.borrow().clone());
        clear_settings();
        if let Some(window) = window {
            window.close();
        }
    });
}
