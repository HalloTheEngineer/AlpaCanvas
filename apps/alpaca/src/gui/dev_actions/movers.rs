//! Developer actions and status for the Movers view.
//!
//! They let an offline check choose the ranking side and refresh without
//! clicking a popover, so a fixture server drives the whole panel.

use super::*;

/// The movers view's state for the status snapshot.
pub(super) fn status(state: &AppState) -> serde_json::Value {
    serde_json::json!({
        "side": state.movers.side.as_str(),
        // The side the rows came from, which a failed switch leaves unchanged.
        "rows_side": state.movers.rows_side.map(|side| side.as_str()),
        // The provider behind the rows, so a check can prove which one answered.
        "source": state.movers.source.map(|source| source.label()),
        "rows": state.movers.rows.len(),
        "loading": state.movers.loading,
        "error": state.movers.error,
        "updated_at": state.movers.updated_at,
        "fetched_at": state.movers.fetched_at,
        "first_row": state.movers.rows.first().map(|row| {
            serde_json::json!({
                "symbol": row.symbol,
                "listing": row.listing,
                "exchange": row.exchange,
                "change_ratio": row.change_ratio,
            })
        }),
    })
}

pub(super) fn install(app: &Application) {
    simple_action(app, "dev-open-movers", || {
        tabs::open_movers();
    });
    string_action(app, "dev-movers-side", |value| {
        let Some(side) = alpa_webull::MoversSide::parse(value.trim()) else {
            return;
        };
        with_handles(|handles| {
            crate::gui::movers::run(&handles.state, &handles.options, side);
        });
    });
    simple_action(app, "dev-movers-refresh", || {
        with_handles(|handles| {
            let side = handles.state.borrow().movers.side;
            crate::gui::movers::run(&handles.state, &handles.options, side);
        });
    });
}
