//! Background timers that keep the watchlist and account strip fresh.

use crate::gui::tables::{refresh_position_prices, update_positions_list};
use crate::gui::updates::{connection_status, flush_watch_quotes, set_connection};
use crate::gui::AppState;
use crate::gui::{WatchListUi, WatchRows};
use alpa_domain::Market;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{DrawingArea, Label, ListBox};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// Flushes coalesced watchlist quotes collected by `apply_watch_quote`.
pub(crate) fn start_watch_flush(
    state: &Rc<RefCell<AppState>>,
    rows: &WatchRows,
    watches: &Rc<RefCell<HashMap<u64, WatchListUi>>>,
) {
    let state = state.clone();
    let rows = rows.clone();
    let watches = watches.clone();
    glib::timeout_add_local(std::time::Duration::from_millis(150), move || {
        flush_watch_quotes(&state, &rows, &watches);
        glib::ControlFlow::Continue
    });
}

/// Widgets the one-second account tick redraws.
pub(crate) struct TickWidgets {
    pub(crate) positions_list: ListBox,
    pub(crate) chart: DrawingArea,
    pub(crate) connection: Label,
}

/// Reprices positions and refreshes the connection label once per second.
pub(crate) fn start_tick_timer(state: &Rc<RefCell<AppState>>, widgets: &TickWidgets) {
    let state = state.clone();
    let list = widgets.positions_list.clone();
    let chart = widgets.chart.clone();
    let connection = widgets.connection.clone();
    glib::timeout_add_seconds_local(1, move || {
        if refresh_position_prices(&state) {
            let positions = state.borrow().account.positions.clone();
            update_positions_list(&list, &positions);
            chart.queue_draw();
        }
        let (status, refresh_secs, account_secs, market) = {
            let state = state.borrow();
            (
                connection_status(&state),
                state.settings.refresh_secs,
                state.settings.account_refresh_secs,
                Market::from_symbol(&state.selection.symbol),
            )
        };
        set_connection(&connection, &status, refresh_secs, account_secs, market);
        glib::ControlFlow::Continue
    });
}
