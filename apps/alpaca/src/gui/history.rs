//! Viewport-driven history backfill.
//!
//! The chart loads a recent window first and extends it when the user pans or
//! zooms towards the oldest bar. One page is requested at a time; the view
//! stays anchored because `offset` counts back from the newest bar.

use super::app::AppState;
use super::chart_series::series;
use super::engine::Command;
use alpa_domain::Timeframe;
use chrono::{DateTime, Utc};

/// Hard ceiling per symbol and timeframe, matching TradingView's history
/// request clamp. Older bars are dropped once the cap is reached.
pub(crate) const MAX_LOADED_BARS: usize = 5_000;

/// Whether a backfill is in flight or the provider has no older bars left.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct HistoryLoad {
    pub loading: bool,
    pub exhausted: bool,
}

/// Bars to request for one page.
pub(crate) fn page_size(visible: usize, len: usize) -> usize {
    let wanted = (visible.max(1) * 2).clamp(240, 1_000);
    wanted.min(MAX_LOADED_BARS.saturating_sub(len))
}

/// How close to the oldest bar the viewport must come before paging.
pub(crate) fn prefetch_bars(visible: usize) -> usize {
    (visible.max(1) / 2).clamp(24, 120)
}

/// Bars needed before the first visible bar to warm up visible indicators.
pub(crate) fn indicator_warmup(state: &AppState) -> usize {
    state
        .settings
        .indicators
        .iter()
        .filter(|config| config.visible)
        .map(|config| config.params.warmup_bars())
        .max()
        .unwrap_or(0)
        .min(500)
}

/// Decide whether the current window needs another page of older bars.
///
/// `len`, `visible`, and `offset` describe the displayed series, not the raw
/// cache; when extended hours are hidden the displayed series is shorter.
/// `warmup` is the largest visible-indicator lookback, so a 200-period average
/// has values at the first visible candle instead of only after 200 loaded bars.
pub(crate) fn older_request(
    len: usize,
    visible: usize,
    offset: i64,
    warmup: usize,
    load: HistoryLoad,
) -> Option<usize> {
    if len == 0 || len >= MAX_LOADED_BARS || load.loading || load.exhausted {
        return None;
    }
    let visible = visible.max(1);
    let first = len as i128 - offset as i128 - visible as i128;
    // A window wholly beyond the newest bar is future blank space. It must
    // not page older history merely because a short series has a wide
    // prefetch margin. Zoom-out has its own explicit request path.
    let needed = prefetch_bars(visible).saturating_add(warmup);
    if first >= len as i128 || first > needed as i128 {
        return None;
    }
    // Keep the established page size for ordinary paging. The raw window
    // above may be wider than a short loaded series after zooming out; the
    // explicit zoom path sizes those requests from its target window.
    let count = page_size(visible.min(len), len);
    (count > 0).then_some(count)
}

/// Page to load when a zoom-out asks for more bars than are loaded.
///
/// A zoomed-out window can extend past the newest bar, which moves the drawn
/// start away from the oldest one and never trips the usual prefetch. The
/// gesture is the signal here: once it wants at least the whole loaded series,
/// load another page so a continued zoom keeps growing the window.
pub(crate) fn zoom_page(len: usize, target_visible: f64, load: HistoryLoad) -> Option<usize> {
    if len == 0 || len >= MAX_LOADED_BARS || load.loading || load.exhausted {
        return None;
    }
    if !target_visible.is_finite() || target_visible < len as f64 {
        return None;
    }
    let count = page_size(target_visible.round() as usize, len);
    (count > 0).then_some(count)
}

/// Look up the loaded series and its oldest bar for a backfill request.
fn series_bounds(state: &AppState) -> Option<((String, Timeframe), usize, DateTime<Utc>)> {
    if state.replay.session.is_some() {
        return None;
    }
    let key = (state.selection.symbol.clone(), state.selection.timeframe);
    // A Webull fallback series cannot be extended from another provider.
    if state.series.fallback.contains(&key) {
        return None;
    }
    let all = series(state, &key)?;
    let first = all.first()?;
    Some((key, all.len(), first.time))
}

/// Queue one page of older bars and mark the load as in flight.
fn send_page(state: &mut AppState, key: (String, Timeframe), oldest: DateTime<Utc>, count: usize) {
    let symbol = key.0.clone();
    let timeframe = key.1;
    state.series.history.entry(key.clone()).or_default().loading = true;
    tracing::debug!(count, "history: requesting older page");
    let command = Command::LoadOlder {
        symbol,
        timeframe,
        before: oldest,
        count: count as u32,
    };
    if state.commands.try_send(command).is_err() {
        if let Some(entry) = state.series.history.get_mut(&key) {
            entry.loading = false;
        }
    } else {
        super::chart_widget::request_frames();
    }
}

/// Send one backfill request when the viewport reaches the oldest bar.
pub(crate) fn request_older(state: &mut AppState) {
    let Some((key, len, oldest)) = series_bounds(state) else {
        return;
    };
    let load = state.series.history.get(&key).copied().unwrap_or_default();
    let warmup = indicator_warmup(state);
    if let Some(count) = older_request(
        len,
        state.viewport.visible,
        state.viewport.offset,
        warmup,
        load,
    ) {
        send_page(state, key, oldest, count);
    }
}

/// Send a backfill request when a wheel zoom-out wants more than the loaded
/// series. Called before the pointer-anchored window is stored, so a gesture
/// that continues after the page lands can keep growing the view.
pub(crate) fn request_for_zoom(state: &mut AppState, target_visible: f64) {
    let Some((key, len, oldest)) = series_bounds(state) else {
        return;
    };
    let load = state.series.history.get(&key).copied().unwrap_or_default();
    if let Some(count) = zoom_page(len, target_visible, load) {
        send_page(state, key, oldest, count);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_only_near_the_oldest_bar() {
        let load = HistoryLoad::default();
        assert_eq!(older_request(300, 140, 0, 0, load), None);
        assert_eq!(older_request(300, 140, 100, 0, load), Some(280));
        assert_eq!(older_request(300, 140, 160, 0, load), Some(280));
    }

    #[test]
    fn prefetch_margin_scales_with_the_window() {
        let load = HistoryLoad::default();
        // 140 visible bars leave a 70-bar margin, so start 160 is too far.
        assert_eq!(older_request(300, 140, 89, 0, load), None);
        assert_eq!(older_request(300, 140, 90, 0, load), Some(280));
    }

    #[test]
    fn indicator_warmup_forces_an_older_page() {
        let load = HistoryLoad::default();
        // First visible index is 130; the ordinary margin is 70.
        assert_eq!(older_request(300, 140, 30, 0, load), None);
        assert_eq!(older_request(300, 140, 30, 200, load), Some(280));
        // Once the loaded prefix covers the warmup plus margin, stop.
        assert_eq!(older_request(520, 140, 30, 200, load), None);
    }

    #[test]
    fn a_short_series_fills_the_viewport_once() {
        let load = HistoryLoad::default();
        assert_eq!(older_request(100, 140, 0, 0, load), Some(240));
    }

    #[test]
    fn raw_viewport_start_controls_prefetch_beyond_the_old_barriers() {
        let load = HistoryLoad::default();
        assert_eq!(older_request(100, 50, 500, 0, load), Some(240));
        assert_eq!(older_request(100, 50, -500, 0, load), None);
        assert_eq!(older_request(100, 200, -500, 0, load), None);
        assert_eq!(older_request(5, 20, -20, 0, load), None);
        assert_eq!(older_request(5, 20, 0, 0, load), Some(240));
    }

    #[test]
    fn loading_and_exhaustion_suppress_requests() {
        let loading = HistoryLoad {
            loading: true,
            exhausted: false,
        };
        let exhausted = HistoryLoad {
            loading: false,
            exhausted: true,
        };
        assert_eq!(older_request(300, 140, 160, 0, loading), None);
        assert_eq!(older_request(300, 140, 160, 0, exhausted), None);
    }

    #[test]
    fn the_cap_ends_requests_and_trims_the_page() {
        let load = HistoryLoad::default();
        assert_eq!(older_request(MAX_LOADED_BARS, 140, 0, 0, load), None);
        assert_eq!(
            older_request(
                MAX_LOADED_BARS - 10,
                140,
                (MAX_LOADED_BARS - 11) as i64,
                0,
                load
            ),
            Some(10)
        );
    }

    #[test]
    fn a_zoom_out_asks_for_the_next_page() {
        let load = HistoryLoad::default();
        // The gesture wants the whole loaded series (or more): another page is
        // needed even though the drawn window may start far from the oldest
        // bar because it extends past the newest one.
        assert_eq!(zoom_page(260, 260.0, load), Some(520));
        assert_eq!(zoom_page(260, 900.0, load), Some(1_000));
        // An ordinary zoom inside the loaded series is left to the prefetch.
        assert_eq!(zoom_page(260, 200.0, load), None);
    }

    #[test]
    fn a_zoom_page_stops_at_the_cap_and_while_loading() {
        let loading = HistoryLoad {
            loading: true,
            exhausted: false,
        };
        let exhausted = HistoryLoad {
            loading: false,
            exhausted: true,
        };
        assert_eq!(zoom_page(260, 300.0, loading), None);
        assert_eq!(zoom_page(260, 300.0, exhausted), None);
        assert_eq!(
            zoom_page(MAX_LOADED_BARS, 4_000.0, HistoryLoad::default()),
            None
        );
    }

    #[test]
    fn page_size_stays_within_bounds() {
        assert_eq!(page_size(20, 0), 240);
        assert_eq!(page_size(140, 0), 280);
        assert_eq!(page_size(600, 0), 1_000);
        assert_eq!(page_size(600, 4_900), 100);
    }
}
