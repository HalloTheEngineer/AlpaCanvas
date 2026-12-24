//! Developer actions for the AI Settings page.

use super::{simple_action, string_action};
use crate::gui::settings;
use gtk4::Application;

pub(super) fn register(app: &Application) {
    string_action(app, "dev-ai-base-url", |value| {
        if !settings::ai::dev_set_base_url(value) {
            tracing::warn!(%value, "AI Settings is not open or endpoint is empty");
        }
    });
    string_action(app, "dev-ai-provider", |value| {
        if !settings::ai::dev_select_provider(value) {
            tracing::warn!(%value, "AI Settings is not open or provider is unknown");
        }
    });
    string_action(app, "dev-ai-model", |value| {
        if !settings::ai::dev_select_model(value) {
            tracing::warn!(%value, "AI Settings is not open or model is invalid");
        }
    });
    simple_action(app, "dev-ai-refresh", || {
        if !settings::ai::dev_refresh() {
            tracing::warn!("AI Settings is not open");
        }
    });
}
