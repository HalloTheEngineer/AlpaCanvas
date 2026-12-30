//! Chart bar snapshots, including the display-only Webull fallback series.

use super::chart_series::{refresh_key, series};
use super::engine::FallbackSelection;
use super::updates::{apply_watch_price, chart_page, merge_live_tail};
use crate::gui::app::Ui;
use crate::gui::state as ui_state;
use crate::gui::{chart_widget, AppState};
use alpa_domain::{Bar, Timeframe};
use chrono::{DateTime, Utc};
use gtk4::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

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
    fallback: Option<FallbackSelection>,
) {
    let key = (symbol.clone(), timeframe);
    // A fallback may be the answer to a request that started while this series
    // was still empty, even though something better is on screen now.
    if let Some(requested) = fallback {
        let state = state.borrow();
        let current = FallbackSelection {
            listing: state.selection.listing,
            generation: *state.selection.generation.borrow(),
        };
        if requested != current
            || state.selection.symbol != symbol
            || state.selection.timeframe != timeframe
            || fallback_would_regress(
                state.series.bars.get(&key).map(Vec::as_slice),
                state.series.fallback.contains(&key),
                &bars,
            )
        {
            tracing::debug!(%symbol, "stale Webull fallback series discarded");
            return;
        }
    }
    let fallback = fallback.is_some();
    let count = bars.len();
    let last_price = bars.last().map(|last| last.close);
    let (current, chart_view, replay_active, status_text) = {
        let mut state = state.borrow_mut();
        let current = state.selection.symbol == symbol && state.selection.timeframe == timeframe;
        let chart_view = state.viewport.view == ui_state::ChartView::Chart;
        let replay_active = current && state.replay.session.is_some();
        // A series that is currently a Webull fallback is replaced whole. Its
        // last candle belongs to another provider, so it must not become the
        // tail of the primary series that just recovered.
        let replaces_fallback = state.series.fallback.contains(&key);
        // An empty primary response isn't recovery. Keep the current fallback
        // visible while its refresh runs or if the provider is unavailable.
        if replaces_fallback
            && bars.is_empty()
            && state
                .series
                .bars
                .get(&key)
                .is_some_and(|held| !held.is_empty())
        {
            return;
        }
        // Keep a live tail that is newer than the REST snapshot; otherwise
        // the 20s reconciliation would erase the forming candle. TradingView
        // snapshots are authoritative, and a fallback series never merges
        // another provider's tail.
        let live_tail = if fallback
            || replaces_fallback
            || state.settings.market_data == ui_state::MarketDataSource::TradingView
        {
            None
        } else {
            state
                .series
                .bars
                .get(&key)
                .and_then(|series| series.last().cloned())
        };
        state.series.bars.insert(key.clone(), bars);
        // The flag decides live merges, indicators, and the status label, so
        // it follows every Bars update for this key.
        if fallback {
            state.series.fallback.insert(key.clone());
        } else {
            state.series.fallback.remove(&key);
        }
        if let Some(tail) = live_tail {
            if let Some(series) = state.series.bars.get_mut(&key) {
                merge_live_tail(series, tail);
            }
        }
        if replaces_fallback {
            // The fallback series could not page, so its history entry was
            // marked exhausted. The recovered primary series can page again.
            if let Some(entry) = state.series.history.get_mut(&key) {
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
        let view = state.borrow().viewport.view;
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
/// Whether a display-only fallback series must be discarded even though its
/// listing still matches the selection.
///
/// Two late answers pass the listing check and are still wrong. One arrives
/// after the primary provider has produced bars for the same series: applying
/// it would replace a full series and switch indicators off. The other carries
/// an older newest candle than the fallback already on screen, so a slow
/// request would otherwise undo a faster one for the same venue.
pub(crate) fn fallback_would_regress(
    held: Option<&[Bar]>,
    held_is_fallback: bool,
    incoming: &[Bar],
) -> bool {
    let Some(held) = held.filter(|held| !held.is_empty()) else {
        return false;
    };
    if !held_is_fallback {
        return true;
    }
    match (held.last(), incoming.last()) {
        // An equal newest candle is still an update: today's close moves during
        // the session. Only a strictly older answer is a regression.
        (Some(held), Some(newest)) => newest.time < held.time,
        _ => false,
    }
}

#[cfg(test)]
mod listing_tests {
    use super::fallback_would_regress;
    use rust_decimal::Decimal;

    fn series(days: &[u32]) -> Vec<alpa_domain::Bar> {
        days.iter()
            .map(|day| alpa_domain::Bar {
                time: chrono::DateTime::from_timestamp(i64::from(*day) * 86_400, 0)
                    .expect("timestamp"),
                open: Decimal::from(1),
                high: Decimal::from(1),
                low: Decimal::from(1),
                close: Decimal::from(1),
                volume: 1,
                trade_count: None,
                vwap: None,
            })
            .collect()
    }

    #[test]
    fn a_fallback_still_belongs_on_an_empty_chart() {
        assert!(!fallback_would_regress(None, false, &series(&[10, 11])));
        assert!(!fallback_would_regress(
            Some(&[]),
            false,
            &series(&[10, 11])
        ));
    }

    #[test]
    fn a_fallback_never_replaces_primary_bars() {
        // The primary provider has since answered, so the fallback that was
        // requested while the chart was empty must not switch indicators off.
        assert!(fallback_would_regress(
            Some(&series(&[10])),
            false,
            &series(&[10, 11])
        ));
        assert!(fallback_would_regress(
            Some(&series(&[10])),
            false,
            &series(&[12])
        ));
    }

    #[test]
    fn an_older_fallback_does_not_undo_a_newer_one() {
        assert!(fallback_would_regress(
            Some(&series(&[10, 11])),
            true,
            &series(&[9, 10])
        ));
        // The same session is still an update: today's close moves intraday.
        assert!(!fallback_would_regress(
            Some(&series(&[10, 11])),
            true,
            &series(&[10, 11])
        ));
        assert!(!fallback_would_regress(
            Some(&series(&[10, 11])),
            true,
            &series(&[10, 11, 12])
        ));
    }
}
