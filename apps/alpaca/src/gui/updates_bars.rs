//! Chart bar snapshots, including the display-only Webull fallback series.

use super::chart_series::{refresh_key, series};
use super::updates::{apply_watch_price, merge_live_tail};
use super::*;
use chrono::{DateTime, Utc};

#[allow(clippy::too_many_arguments)]
/// Whether a series may be shown for the symbol on screen.
///
/// A primary series carries no listing and is identified by its symbol alone.
/// A Webull series carries the listing it was read for, and one venue's series
/// cannot stand in for another's even when the symbol matches.
pub(crate) fn belongs_here(listing: Option<u64>, selected_listing: Option<u64>) -> bool {
    listing.is_none_or(|listing| selected_listing == Some(listing))
}

/// Applies one `Update::Bars`; the arguments mirror that variant's fields.
#[allow(clippy::too_many_arguments)]
pub(crate) fn bars(
    ui: &Ui,
    state: &Rc<RefCell<AppState>>,
    symbol: String,
    timeframe: Timeframe,
    bars: Vec<Bar>,
    at: DateTime<Utc>,
    cached: bool,
    fallback: bool,
    listing: Option<u64>,
) {
    // A series for another venue is not this symbol's history, so it is
    // dropped before it reaches the cache as well as the screen.
    if !belongs_here(listing, state.borrow().selected_listing) {
        return;
    }
    let count = bars.len();
    let last_price = bars.last().map(|last| last.close);
    let (current, chart_view, replay_active, status_text) = {
        let mut state = state.borrow_mut();
        let current = state.selected == symbol && state.timeframe == timeframe;
        let chart_view = state.view == ui_state::ChartView::Chart;
        let replay_active = current && state.replay.is_some();
        let key = (symbol.clone(), timeframe);
        // A series that is currently a Webull fallback is replaced whole. Its
        // last candle belongs to another provider, so it must not become the
        // tail of the primary series that just recovered.
        let replaces_fallback = state.fallback_series.contains(&key);
        // Keep a live tail that is newer than the REST snapshot; otherwise
        // the 20s reconciliation would erase the forming candle. TradingView
        // snapshots are authoritative, and a fallback series never merges
        // another provider's tail.
        let live_tail = if fallback
            || replaces_fallback
            || state.market_data == ui_state::MarketDataSource::TradingView
        {
            None
        } else {
            state
                .bars
                .get(&key)
                .and_then(|series| series.last().cloned())
        };
        state.bars.insert(key.clone(), bars);
        // The flag decides live merges, indicators, and the status label, so
        // it follows every Bars update for this key.
        if fallback {
            state.fallback_series.insert(key.clone());
        } else {
            state.fallback_series.remove(&key);
        }
        if let Some(tail) = live_tail {
            if let Some(series) = state.bars.get_mut(&key) {
                merge_live_tail(series, tail);
            }
        }
        if replaces_fallback {
            // The fallback series could not page, so its history entry was
            // marked exhausted. The recovered primary series can page again.
            if let Some(entry) = state.history.get_mut(&key) {
                entry.exhausted = false;
                entry.loading = false;
            }
        }
        refresh_key(&mut state, &key);
        let (display_count, coverage) = series(&state, &key)
            .map(|bars| {
                (
                    bars.len(),
                    bars.first()
                        .zip(bars.last())
                        .map(|(first, last)| (first.time, last.time)),
                )
            })
            .unwrap_or((count, None));
        if current {
            state.loading = false;
            if chart_view && !replay_active {
                // Label the fallback with its interval and the dates the bars
                // actually cover, so a short series is visible as such.
                let label = if fallback {
                    match coverage {
                        Some((first, last)) => format!(
                            " · {} – {} · Webull fallback",
                            alpa_chart::detailed_time_label(first, timeframe),
                            alpa_chart::detailed_time_label(last, timeframe)
                        ),
                        None => " · Webull fallback".to_string(),
                    }
                } else if cached {
                    " · cached".to_string()
                } else {
                    String::new()
                };
                state.status = format!(
                    "{display_count} bars{label} · updated {} ET",
                    alpa_chart::et_hms(at)
                );
            }
        }
        (current, chart_view, replay_active, state.status.clone())
    };
    if current {
        // Earnings markers decorate the open chart only; the request is cached
        // per symbol and backs off after a failure.
        crate::gui::chart_events::ensure(state, &symbol);
        if chart_view {
            ui.status.set_text(&status_text);
        }
        let view = state.borrow().view;
        ui.chart_stack.set_visible_child_name(chart_page(view));
        if !replay_active {
            chart_widget::blend_auto_range(state);
            ui.chart.queue_draw();
        }
    }
    if let Some(price) = last_price {
        if !fallback {
            // Chart bars are a price fallback only. They must not drive the
            // watchlist percentage, which is based on daily sessions. A Webull
            // fallback series is display-only.
            apply_watch_price(state, &symbol, price);
        }
    }
}
#[cfg(test)]
mod listing_tests {
    use super::belongs_here;

    // A GAAP-actual series from a primary provider names no listing.
    #[test]
    fn a_primary_series_needs_no_listing() {
        assert!(belongs_here(None, None));
        assert!(belongs_here(None, Some(913_256_135)));
    }

    #[test]
    fn a_listed_series_only_belongs_to_its_own_listing() {
        assert!(belongs_here(Some(916_040_668), Some(916_040_668)));
        assert!(!belongs_here(Some(916_040_668), Some(913_254_241)));
        // The listing is gone, so no venue's series can be shown for it.
        assert!(!belongs_here(Some(916_040_668), None));
    }
}
