use super::{simple_action, string_action, with_handles, Handles};
use crate::gui::{watch_drawer::divider_center, watch_sort_ui, watchlist_order, AppState};
use gtk4::{glib, graphene, prelude::*, Paned};
use std::cell::RefCell;
use std::rc::Rc;

pub(super) fn register(app: &gtk4::Application) {
    crate::gui::dev_actions::simple_action(app, "dev-watch-earnings", || {
        if !crate::gui::watch_earnings::dev_inject() {
            tracing::warn!("dev-watch-earnings found no watchlist state");
        }
    });
    crate::gui::dev_actions::simple_action(app, "dev-refresh-watch-earnings", || {
        crate::gui::watch_earnings::refresh_soon();
    });
    crate::gui::dev_actions::simple_action(app, "dev-watch-snapshots", || {
        if !crate::gui::watch_snapshots::dev_inject() {
            tracing::warn!("dev-watch-snapshots found no watchlist panel");
        }
    });
    crate::gui::dev_actions::simple_action(app, "dev-watch-snapshots-error", || {
        if !crate::gui::watch_snapshots::dev_error() {
            tracing::warn!("dev-watch-snapshots-error found no watchlist panel");
        }
    });
    crate::gui::dev_actions::simple_action(app, "dev-open-watch-snapshots", || {
        if !crate::gui::watch_snapshots::dev_open() {
            tracing::warn!("dev-open-watch-snapshots found no watchlist panel");
        }
    });
    crate::gui::dev_actions::simple_action(app, "dev-watch-snapshots-refresh", || {
        if !crate::gui::watch_snapshots::dev_refresh() {
            tracing::warn!("dev-watch-snapshots-refresh found no watchlist panel");
        }
    });
    crate::gui::dev_actions::simple_action(app, "dev-watch-dividends", || {
        with_handles(|handles| {
            if !crate::gui::watch_dividends::dev_inject(&handles.state) {
                tracing::warn!("dev-watch-dividends found no watchlist symbol");
            }
        });
    });
    crate::gui::dev_actions::simple_action(app, "dev-check-earnings-reminders", || {
        if !crate::gui::alerts_ui::reminders_now() {
            tracing::warn!("earnings reminder check is not installed");
        }
    });
    string_action(app, "dev-watch-columns", |value| {
        let applied = Rc::new(RefCell::new(false));
        let flag = applied.clone();
        let spec = value.to_string();
        with_handles(move |handles| {
            *flag.borrow_mut() = crate::gui::watch_columns_values::dev_apply(&handles.state, &spec);
        });
        if !*applied.borrow() {
            tracing::warn!(%value, "invalid watchlist column change");
        }
    });
    string_action(app, "dev-watch-columns-menu", |value| {
        let column = match value.trim() {
            "" | "none" => None,
            name => crate::gui::state::WatchColumn::parse(name),
        };
        if !crate::gui::watch_columns_menu::dev_open(column) {
            tracing::warn!(%value, "no watchlist column menu");
        }
    });
    simple_action(app, "dev-watch-columns-menu-close", || {
        if !crate::gui::watch_columns_menu::dev_close() {
            tracing::warn!("no watchlist column menu");
        }
    });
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
    string_action(app, "dev-watch-remove", |value| {
        if !watchlist_order::dev_remove_symbol(value) {
            tracing::warn!(%value, "invalid watchlist removal");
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

thread_local! {
    static DEV_PANED: glib::WeakRef<Paned> = glib::WeakRef::new();
}

pub(crate) fn register_drawer(paned: &Paned) {
    if super::enabled() {
        DEV_PANED.with(|slot| slot.set(Some(paned)));
    }
}

/// Watchlist sorting and earnings status, kept here to keep the shared status
/// action small.
pub(super) fn status_entries(
    map: &mut serde_json::Map<String, serde_json::Value>,
    state: &Rc<RefCell<AppState>>,
) {
    map.insert(
        "watch_sort".to_string(),
        crate::gui::watch_sort_ui::dev_status(),
    );
    map.insert(
        "watch_earnings".to_string(),
        crate::gui::watch_earnings::status_json(state),
    );
    map.insert(
        "watch_snapshots".to_string(),
        crate::gui::watch_snapshots::status_json(state),
    );
    map.insert(
        "watch_columns".to_string(),
        crate::gui::watch_columns_values::status_json(&state.borrow()),
    );
    map.insert(
        "watch_dividends".to_string(),
        crate::gui::watch_dividends::status_json(state),
    );
}

pub(super) fn drawer_status(handles: &Handles) -> serde_json::Value {
    let window = &handles.window;
    let preferred_width = handles.state.borrow().settings.layout.watch_width;
    let Some(paned) = DEV_PANED.with(glib::WeakRef::upgrade) else {
        return serde_json::Value::Null;
    };
    let drawer = paned.end_child().filter(WidgetExt::is_mapped);
    let divider = drawer.as_ref().and_then(|_| {
        paned.compute_point(
            window,
            &graphene::Point::new(divider_center(&paned)?, paned.height() as f32 / 2.0),
        )
    });
    serde_json::json!({
        "open": drawer.is_some(),
        "width": drawer.as_ref().map_or(0, WidgetExt::allocated_width),
        "preferred_width": preferred_width,
        "chart_width": paned.start_child().as_ref().map_or(0, WidgetExt::allocated_width),
        "divider": divider.map(|point| [point.x(), point.y()]),
        "maximized": window.is_maximized(),
    })
}
