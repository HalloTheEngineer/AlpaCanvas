//! persist.

use crate::gui::state as ui_state;
use crate::gui::AppState;
use alpa_client::ResolveOptions;
use gtk4::glib;
use std::cell::RefCell;
use std::rc::Rc;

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
    let snapshot = ui_state::Snapshot {
        watchlists: &state.watchlist.lists,
        selected: &state.selection.symbol,
        timeframe: state.selection.timeframe,
        feed: state.settings.feed,
        market_data: state.settings.market_data,
        refresh_secs: state.settings.refresh_secs,
        account_refresh_secs: state.settings.account_refresh_secs,
        quote_refresh_secs: state.settings.quote_refresh_secs,
        chart_auto_scale: state.chart_prefs.auto_scale,
        chart_log_scale: state.chart_prefs.log_scale,
        chart_extended_hours: state.chart_prefs.extended_hours,
        chart_candle_offset: state.chart_prefs.candle_offset,
        motion: state.settings.motion,
        chart_style: state.chart_prefs.style,
        view: state.viewport.view,
        equity_range: state.equity_view.range,
        equity_view: ui_state::EquityViewPrefs {
            show_stats: state.equity_view.show_stats,
            percent: state.equity_view.percent_view,
            benchmark: state.equity_view.benchmark,
        },
        equity_adjust_cashflows: state.equity_view.adjust_cashflows,
        equity_extended_hours: state.equity_view.extended_hours,
        text_scale: state.settings.text_scale,
        font_apply_all: state.settings.font_apply_all,
        ui_scale: state.settings.ui_scale,
        keybinds: &state.settings.keybinds,
        recent_tab_switching: state.settings.recent_tab_switching,
        theme: &state.settings.theme,
        look: state.settings.look,
        font: state.settings.font,
        numeric_font: state.settings.numeric_font,
        logo_provider: state.settings.logo_provider,
        watch_columns: state.settings.watch_columns.clone(),
        watch_flash: state.settings.watch_flash,
        watch_sort: state.watchlist.sort,
        indicators: &state.settings.indicators,
        news: &state.news.prefs,
        screens: &state.markets.screens,
        screener_provider: state.markets.screener.provider,
        local_fundamentals: state.settings.local_fundamentals,
        layout: state.settings.layout.clone(),
    };
    if let Err(error) = ui_state::save(options, &snapshot) {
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
