use super::string_action;
use crate::gui::{watch_sort_ui, watchlist_order};

pub(super) fn register(app: &gtk4::Application) {
    string_action(app, "dev-set-watch-sort", |value| {
        if !watch_sort_ui::dev_set(value) {
            tracing::warn!(%value, "invalid watchlist sort");
        }
    });
    string_action(app, "dev-watch-sort-popover", |value| {
        if !watch_sort_ui::dev_popover(value) {
            tracing::warn!(%value, "invalid watchlist sort popover state");
        }
    });
    string_action(app, "dev-move-watch-row", |value| {
        if !watch_sort_ui::dev_move(value) {
            tracing::warn!(%value, "invalid watchlist move");
        }
    });
    string_action(app, "dev-set-watch-quote", |value| {
        if !watch_sort_ui::dev_quote(value) {
            tracing::warn!(%value, "invalid watchlist quote");
        }
    });
    string_action(app, "dev-select-watch-list", |value| {
        if !watch_sort_ui::dev_select_list(value) {
            tracing::warn!(%value, "invalid watchlist selection");
        }
    });
    string_action(app, "dev-reorder-watch-list", |value| {
        if !watchlist_order::dev_reorder(value) {
            tracing::warn!(%value, "invalid or unchanged watchlist reorder");
        }
    });
    string_action(app, "dev-set-gtk-animations", |value| {
        let enabled = match value.trim() {
            "on" | "true" | "1" => true,
            "off" | "false" | "0" => false,
            _ => {
                tracing::warn!(%value, "invalid GTK animation setting");
                return;
            }
        };
        let Some(settings) = gtk4::Settings::default() else {
            tracing::warn!("GTK settings are unavailable");
            return;
        };
        settings.set_gtk_enable_animations(enabled);
    });
}
