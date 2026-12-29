//! Developer actions for the screener panel.
//!
//! They exist so an offline check can choose the provider before the panel is
//! built, re-run the scan against a different fixture, and activate a result
//! through the same path a click takes.

use super::*;
use crate::gui::screener_actions;

/// The screener's state for the status snapshot: the result shape, the
/// histogram, and the first row's listing.
pub(super) fn status(state: &AppState) -> serde_json::Value {
    serde_json::json!({
        "provider": state.screener.provider.as_str(),
        "loading": state.screener.loading,
        "generation": state.screener.generation,
        "updated": state.screener.updated,
        "total": state.screener.result.as_ref().map(|result| result.total),
        "rows": state.screener.result.as_ref().map(|result| result.rows.len()),
        // Rows on screen and rows loaded after the symbol filter.
        "filtered": crate::gui::screener_table::dev_counts(),
        "notice": state.screener.notice,
        "error": state.screener.error,
        "distribution": state.screener.distribution.as_ref().map(|view| {
            serde_json::json!({
                "filter": view.filter.label(),
                "total": view.total,
                "buckets": view.buckets.len(),
                "error": view.error,
            })
        }),
        "first_row": state.screener.result.as_ref().and_then(|result| {
            result.rows.first().map(|row| {
                serde_json::json!({
                    "symbol": row.symbol,
                    "provider_id": row.provider_id,
                    "provider_exchange": row.provider_exchange,
                })
            })
        }),
    })
}

pub(super) fn install(app: &Application) {
    string_action(app, "dev-screener-provider", |value| {
        with_handles(|handles| {
            let Some(provider) = alpa_domain::ScreenProvider::parse(value.trim()) else {
                return;
            };
            handles.state.borrow_mut().screener.provider = provider;
        });
    });
    simple_action(app, "dev-screener-run", || {
        with_handles(|handles| {
            let query = handles.state.borrow().screener.query.clone();
            crate::gui::screener::run(&handles.state, &handles.options, query);
        });
    });
    string_action(app, "dev-screener-activate", |value| {
        let index = value.trim().parse::<usize>().unwrap_or(0);
        with_handles(|handles| {
            SCREENER.with(|slot| {
                if let Some(activation) = slot.borrow().clone() {
                    screener_table::activate_index(&handles.state, &activation, index);
                }
            });
        });
    });
    string_action(app, "dev-screener-filter", |value| {
        if !crate::gui::screener_table::dev_filter(value.trim()) {
            tracing::warn!("dev-screener-filter found no screener table");
        }
    });
    simple_action(app, "dev-open-screener", || {
        with_handles(|handles| {
            SCREENER.with(|slot| {
                if let Some(activation) = slot.borrow().clone() {
                    screener_actions::open(
                        &handles.window,
                        &handles.state,
                        &activation,
                        &handles.options,
                    );
                }
            });
        });
    });
}
