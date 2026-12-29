//! Developer actions and status for the Movers view.
//!
//! They let an offline check choose the ranking side and refresh without
//! clicking a popover, so a fixture server drives the whole panel.

use super::{simple_action, string_action, with_handles};
use crate::gui::{tabs, AppState};
use gtk4::Application;
/// The movers view's state for the status snapshot.
pub(super) fn status(state: &AppState) -> serde_json::Value {
    serde_json::json!({
        "side": state.markets.movers.side.as_str(),
        // The side the rows came from, which a failed switch leaves unchanged.
        "rows_side": state.markets.movers.rows_side.map(|side| side.as_str()),
        // The provider behind the rows, so a check can prove which one answered.
        "source": state.markets.movers.source.map(|source| source.label()),
        "rows": state.markets.movers.rows.len(),
        "loading": state.markets.movers.loading,
        "error": state.markets.movers.error,
        "updated_at": state.markets.movers.updated_at,
        "fetched_at": state.markets.movers.fetched_at,
        "first_row": state.markets.movers.rows.first().map(|row| {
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
            let side = handles.state.borrow().markets.movers.side;
            crate::gui::movers::run(&handles.state, &handles.options, side);
        });
    });
}
