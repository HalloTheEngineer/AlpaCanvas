//! Older-history update handlers.
//!
//! A viewport backfill merges bars into the chart without touching the loading
//! state, the selected symbol, or the last-updated timestamp.

use crate::gui::app::Ui;
use crate::gui::state as ui_state;
use crate::gui::AppState;
use alpa_domain::{Bar, Timeframe};
use std::cell::RefCell;
use std::rc::Rc;

use super::chart_series::{refresh_key, series};
use super::updates::merge_live_tail;
use chrono::Utc;

pub(crate) fn bars_older(
    ui: &Ui,
    state: &Rc<RefCell<AppState>>,
    symbol: String,
    timeframe: Timeframe,
    bars: Vec<Bar>,
    exhausted: bool,
) {
    let count = bars.len();
    let (current, chart_view, replay_active, status_text) = {
        let mut state = state.borrow_mut();
        let current = state.selection.symbol == symbol && state.selection.timeframe == timeframe;
        let chart_view = state.viewport.view == ui_state::ChartView::Chart;
        let replay_active = current && state.replay.session.is_some();
        let key = (symbol.clone(), timeframe);
        // A fallback series is display-only and single-provider. An older page
        // from the primary provider must never be merged into it, so the page
        // is dropped and the load flag cleared.
        if state.series.fallback.contains(&key) {
            if let Some(entry) = state.series.history.get_mut(&key) {
                entry.loading = false;
                entry.exhausted = true;
            }
            return;
        }
        // Keep a live tail that is newer than the REST snapshot, the same way
        // a full snapshot update does.
        let live_tail = if state.settings.market_data == ui_state::MarketDataSource::TradingView {
            None
        } else {
            state
                .series
                .bars
                .get(&key)
                .and_then(|series| series.last().cloned())
        };
        state.series.bars.insert(key.clone(), bars);
        if let Some(tail) = live_tail {
            if let Some(series) = state.series.bars.get_mut(&key) {
                merge_live_tail(series, tail);
            }
        }
        refresh_key(&mut state, &key);
        {
            let entry = state.series.history.entry(key.clone()).or_default();
            entry.loading = false;
            if exhausted {
                entry.exhausted = true;
            }
        }
        let display_count = series(&state, &key).map(|bars| bars.len()).unwrap_or(count);
        let status = format!(
            "{display_count} bars · history extended · {} ET",
            alpa_chart::et_hms(Utc::now())
        );
        if current && chart_view && !replay_active {
            state.status = status.clone();
        }
        (current, chart_view, replay_active, state.status.clone())
    };
    if current {
        if chart_view {
            ui.status.set_text(&status_text);
        }
        if !replay_active {
            super::updates::redraw_live_chart(ui, state);
        }
    }
}

pub(crate) fn bars_older_failed(state: &Rc<RefCell<AppState>>, symbol: &str, timeframe: Timeframe) {
    let key = (symbol.to_string(), timeframe);
    if let Some(entry) = state.borrow_mut().series.history.get_mut(&key) {
        entry.loading = false;
    }
}
