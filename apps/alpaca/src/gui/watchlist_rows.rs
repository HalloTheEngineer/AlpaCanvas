//! Watchlist symbol unions and row selection helpers.

use crate::gui::app::WatchRows;
use crate::gui::engine::{self, Command};
use crate::gui::persist::persist;
use crate::gui::state as ui_state;
use crate::gui::{AppState, WatchListUi};
use alpa_client::ResolveOptions;
use gtk4::prelude::*;
use gtk4::{DrawingArea, Label, ListBox};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::gui::chart_offset;

/// Drop everything held for one symbol: its bars on every timeframe, the
/// display-only marks, the filtered drawing cache, and pending older-history
/// loads. All of it describes the venue that was selected before.
pub(crate) fn forget_series(state: &mut AppState, symbol: &str) {
    state.series.bars.retain(|(kept, _), _| kept != symbol);
    state.chart_bars.retain(|(kept, _), _| kept != symbol);
    state.series.fallback.retain(|(kept, _)| kept != symbol);
    state.series.history.retain(|(kept, _), _| kept != symbol);
}

/// Whether activating `symbol` has to reload the series.
///
/// A different symbol always does. The same symbol does too when another venue
/// is now selected: the series on screen belongs to the previous listing, and a
/// symbol string cannot tell the two apart.
pub(crate) fn needs_reselect(
    selected: &str,
    symbol: &str,
    selected_listing: Option<u64>,
    listing: Option<u64>,
) -> bool {
    selected != symbol || selected_listing != listing
}

pub(crate) fn select_chart_series(state: &mut AppState, invalidate_cached_bars: bool) {
    state
        .selection
        .generation
        .send_modify(|current| *current = current.wrapping_add(1));
    let _ = state
        .commands
        .try_send(Command::Select(engine::ChartSelection {
            symbol: state.selection.symbol.clone(),
            timeframe: state.selection.timeframe,
            fallback: engine::FallbackSelection {
                listing: state.selection.listing,
                generation: *state.selection.generation.borrow(),
            },
            invalidate_cached_bars,
        }));
}

pub(crate) fn apply_symbol(
    symbol: &str,
    state: &Rc<RefCell<AppState>>,
    symbol_label: &Label,
    chart: &DrawingArea,
    ensure_chart: &Rc<dyn Fn()>,
    options: &ResolveOptions,
) {
    let Some(symbol) = ui_state::clean_symbol(symbol) else {
        return;
    };
    if symbol.contains(':') {
        let allowed =
            state.borrow().settings.market_data == ui_state::MarketDataSource::TradingView;
        if !allowed {
            state.borrow_mut().status =
                format!("{symbol} needs the TradingView market-data source");
            return;
        }
    }
    ensure_chart();
    let listing = crate::gui::search_webull::listing_for(&symbol).map(|listing| listing.ticker_id);
    let mut st = state.borrow_mut();
    if !needs_reselect(&st.selection.symbol, &symbol, st.selection.listing, listing) {
        return;
    }
    let previous = st.selection.symbol.clone();
    st.chart_events.cancel_pending(&previous);
    // History stays in memory after leaving a symbol. Compare against its last
    // listing, even when coming from a different symbol, and evict every interval
    // on a venue change before the new chart can render.
    let previous_listing = match listing {
        Some(id) => st.selection.listings.insert(symbol.clone(), id),
        None => st.selection.listings.remove(&symbol),
    };
    let venue_changed = previous_listing != listing;
    if venue_changed {
        st.chart_events.clear_failure(&symbol);
        forget_series(&mut st, &symbol);
    }
    super::replay::exit_context(&mut st);
    st.selection.symbol = symbol.clone();
    st.selection.listing = listing;
    st.viewport.offset = chart_offset::latest(st.chart_prefs.candle_offset);
    crate::gui::chart_widget::cancel_motion(&mut st);
    st.viewport.price_range = None;
    st.viewport.measure = None;
    st.drawings.draft = None;
    st.drawings.selected = None;
    st.drawings.undo.clear();
    st.drawings.redo.clear();
    st.loading = true;
    select_chart_series(&mut st, venue_changed);
    drop(st);
    super::watchlist::sync_watchlist(state);
    symbol_label.set_text(&symbol);
    symbol_label.set_tooltip_text(Some(&symbol));
    chart.queue_draw();
    persist(options, state);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn activate_symbol(
    symbol: &str,
    state: &Rc<RefCell<AppState>>,
    symbol_label: &Label,
    chart: &DrawingArea,
    ensure_chart: &Rc<dyn Fn()>,
    watches: &Rc<RefCell<HashMap<u64, WatchListUi>>>,
    rows: &WatchRows,
    options: &ResolveOptions,
) {
    apply_symbol(symbol, state, symbol_label, chart, ensure_chart, options);
    let Some(symbol) = ui_state::clean_symbol(symbol) else {
        return;
    };
    select_symbol_rows(&symbol, watches, rows);
}

/// Open a symbol in a workspace Chart tab instead of rebinding the current one.
pub(crate) fn activate_symbol_in_new_tab(
    symbol: &str,
    watches: &Rc<RefCell<HashMap<u64, WatchListUi>>>,
    rows: &WatchRows,
) {
    let Some(symbol) = ui_state::clean_symbol(symbol) else {
        return;
    };
    if super::tabs::open_chart(&symbol) {
        select_symbol_rows(&symbol, watches, rows);
    }
}

pub(crate) fn install_new_tab_middle_click(
    list: &ListBox,
    watches: &Rc<RefCell<HashMap<u64, WatchListUi>>>,
    rows: &WatchRows,
) {
    let watches = watches.clone();
    let rows = rows.clone();
    crate::gui::widgets::on_list_middle_click(list, move |row| {
        let symbol = row.widget_name().to_string();
        if !symbol.is_empty() {
            activate_symbol_in_new_tab(&symbol, &watches, &rows);
        }
    });
}

pub(crate) fn watchlist_union(lists: &[ui_state::Watchlist]) -> Vec<String> {
    let mut symbols = Vec::new();
    for list in lists {
        for symbol in &list.symbols {
            if !symbols.contains(symbol) {
                symbols.push(symbol.clone());
            }
        }
    }
    symbols
}

pub(crate) fn select_symbol_rows(
    symbol: &str,
    watches: &Rc<RefCell<HashMap<u64, WatchListUi>>>,
    rows: &WatchRows,
) {
    let watches = watches.borrow();
    let rows = rows.borrow();
    for (id, ui) in watches.iter() {
        if let Some(entry) = rows.get(&(*id, symbol.to_string())) {
            ui.list_box.select_row(Some(&entry.row));
        } else {
            ui.list_box.unselect_all();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::needs_reselect;

    #[test]
    fn the_same_symbol_on_the_same_venue_is_already_selected() {
        assert!(!needs_reselect(
            "BRK.B",
            "BRK.B",
            Some(916_040_668),
            Some(916_040_668)
        ));
        // A plain provider symbol with no remembered listing stays put.
        assert!(!needs_reselect("AAPL", "AAPL", None, None));
    }

    #[test]
    fn the_same_symbol_on_another_venue_has_to_reload() {
        // The chart cannot tell the two apart by symbol, so the series behind
        // the old listing must be replaced rather than kept.
        assert!(needs_reselect(
            "BRK.B",
            "BRK.B",
            Some(916_040_668),
            Some(913_254_241)
        ));
        // A listing appears for a symbol that had none, and the reverse.
        assert!(needs_reselect("AAPL", "AAPL", None, Some(913_256_135)));
        assert!(needs_reselect("AAPL", "AAPL", Some(913_256_135), None));
    }

    #[test]
    fn a_different_symbol_always_reloads() {
        assert!(needs_reselect("AAPL", "MSFT", None, None));
    }
}
