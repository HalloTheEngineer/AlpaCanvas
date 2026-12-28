//! Developer action and status for the watchlist summary.

use super::*;

pub(super) fn status() -> serde_json::Value {
    crate::gui::summary_ui::status_json()
}

pub(super) fn install(app: &Application) {
    string_action(app, "dev-copy-summary", |value| {
        with_handles(|handles| {
            crate::gui::summary_ui::dev_copy(&handles.state, value);
        });
    });
}
