//! persist.

use super::*;

pub(crate) fn spin_refresh(stack: &gtk4::Stack, spinner: &gtk4::Spinner) {
    stack.set_visible_child_name("spin");
    spinner.start();
    let stack = stack.clone();
    let spinner = spinner.clone();
    glib::timeout_add_local_once(std::time::Duration::from_millis(900), move || {
        spinner.stop();
        stack.set_visible_child_name("icon");
    });
}

pub(crate) fn persist(options: &ResolveOptions, state: &Rc<RefCell<AppState>>) {
    let state = state.borrow();
    if let Err(error) = ui_state::save(
        options,
        &state.watchlist.lists,
        &state.selection.symbol,
        state.selection.timeframe,
        state.feed,
        state.market_data,
        state.refresh_secs,
        state.account_refresh_secs,
        state.quote_refresh_secs,
        state.chart_prefs.auto_scale,
        state.chart_prefs.log_scale,
        state.chart_prefs.extended_hours,
        state.motion,
        state.viewport.view,
        state.equity_view.range,
        state.equity_view.adjust_cashflows,
        state.equity_view.extended_hours,
        state.text_scale,
        state.font_apply_all,
        state.ui_scale,
        ui_state::EquityViewPrefs {
            show_stats: state.equity_view.show_stats,
            percent: state.equity_view.percent_view,
            benchmark: state.equity_view.benchmark,
        },
        &state.keybinds,
        state.recent_tab_switching,
        &state.theme,
        state.look,
        state.font,
        state.numeric_font,
        state.logo_provider,
        state.watch_columns.clone(),
        state.watch_flash,
        state.watchlist.sort,
        &state.indicators,
        &state.news.prefs,
        &state.screens,
        state.screener.provider,
        state.local_fundamentals,
        state.chart_prefs.style,
        state.layout.clone(),
        state.chart_prefs.candle_offset,
    ) {
        tracing::warn!(%error, "saving desktop state failed");
    }
}

thread_local! {
    static SAVE_TOKEN: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Save shortly after the last layout change. Rapid drags and resizes only
/// write once they settle.
pub(crate) fn schedule(options: &ResolveOptions, state: &Rc<RefCell<AppState>>) {
    let token = SAVE_TOKEN.with(|slot| {
        let next = slot.get().wrapping_add(1);
        slot.set(next);
        next
    });
    let options = options.clone();
    let state = state.clone();
    glib::timeout_add_local_once(std::time::Duration::from_millis(750), move || {
        if SAVE_TOKEN.with(|slot| slot.get()) != token {
            return;
        }
        persist(&options, &state);
    });
}

/// Drop a pending scheduled save so the close handler can write immediately.
pub(crate) fn cancel_scheduled() {
    SAVE_TOKEN.with(|slot| slot.set(slot.get().wrapping_add(1)));
}
