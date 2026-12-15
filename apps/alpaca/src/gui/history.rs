//! Viewport-driven history backfill.
//!
//! The chart loads a recent window first and extends it when the user pans or
//! zooms towards the oldest bar. One page is requested at a time; the view
//! stays anchored because `offset` counts back from the newest bar.

use super::app::AppState;
use super::chart_series::series;
use super::chart_widget::view_slice;
use super::engine::Command;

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

/// Decide whether the current window needs another page of older bars.
///
/// `len`, `visible`, and `offset` describe the displayed series, not the raw
/// cache; when extended hours are hidden the displayed series is shorter.
pub(crate) fn older_request(
    len: usize,
    visible: usize,
    offset: i64,
    load: HistoryLoad,
) -> Option<usize> {
    if len == 0 || len >= MAX_LOADED_BARS || load.loading || load.exhausted {
        return None;
    }
    let visible = visible.max(1).min(len);
    let view = view_slice(len, visible, offset);
    if view.start > prefetch_bars(visible) {
        return None;
    }
    let count = page_size(visible, len);
    (count > 0).then_some(count)
}

/// Send one backfill request when the viewport reaches the oldest bar.
pub(crate) fn request_older(state: &mut AppState) {
    let key = (state.selected.clone(), state.timeframe);
    let (len, oldest) = {
        let Some(all) = series(state, &key) else {
            return;
        };
        let Some(first) = all.first() else {
            return;
        };
        (all.len(), first.time)
    };
    let load = state.history.get(&key).copied().unwrap_or_default();
    let Some(count) = older_request(len, state.visible, state.offset, load) else {
        return;
    };
    let symbol = key.0.clone();
    let timeframe = key.1;
    state.history.entry(key.clone()).or_default().loading = true;
    let command = Command::LoadOlder {
        symbol,
        timeframe,
        before: oldest,
        count: count as u32,
    };
    tracing::debug!(%len, count, "history: requesting older page");
    if state.commands.try_send(command).is_err() {
        if let Some(entry) = state.history.get_mut(&key) {
            entry.loading = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_only_near_the_oldest_bar() {
        let load = HistoryLoad::default();
        assert_eq!(older_request(300, 140, 0, load), None);
        assert_eq!(older_request(300, 140, 100, load), Some(280));
        assert_eq!(older_request(300, 140, 160, load), Some(280));
    }

    #[test]
    fn prefetch_margin_scales_with_the_window() {
        let load = HistoryLoad::default();
        // 140 visible bars leave a 70-bar margin, so start 160 is too far.
        assert_eq!(older_request(300, 140, 89, load), None);
        assert_eq!(older_request(300, 140, 90, load), Some(280));
    }

    #[test]
    fn a_short_series_fills_the_viewport_once() {
        let load = HistoryLoad::default();
        assert_eq!(older_request(100, 140, 0, load), Some(240));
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
        assert_eq!(older_request(300, 140, 160, loading), None);
        assert_eq!(older_request(300, 140, 160, exhausted), None);
    }

    #[test]
    fn the_cap_ends_requests_and_trims_the_page() {
        let load = HistoryLoad::default();
        assert_eq!(older_request(MAX_LOADED_BARS, 140, 0, load), None);
        assert_eq!(
            older_request(
                MAX_LOADED_BARS - 10,
                140,
                (MAX_LOADED_BARS - 11) as i64,
                load
            ),
            Some(10)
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
