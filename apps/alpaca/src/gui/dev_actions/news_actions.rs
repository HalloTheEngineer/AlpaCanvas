//! Developer actions for the news feed and its reader.

use super::*;

pub(super) fn register(app: &gtk4::Application) {
    simple_action(app, "dev-open-news", || {
        with_handles(|handles| news_ui::open(&handles.window, &handles.state, &handles.options));
    });
    string_action(app, "dev-select-news", |value| {
        if !news_ui::dev_select(value) {
            tracing::warn!(%value, "dev-select-news found no matching story");
        }
    });
    string_action(app, "dev-news-filter", news_ui::dev_filter);
    string_action(app, "dev-news-scope", news_ui::dev_scope);
    string_action(app, "dev-news-provider", news_ui::dev_provider);
    simple_action(app, "dev-news-refresh", news_ui::dev_refresh);
    simple_action(app, "dev-open-news-settings", || {
        with_handles(|handles| {
            news_settings::open(&handles.window, &handles.state, &handles.options)
        });
    });
}
