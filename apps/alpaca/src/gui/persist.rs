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
        &state.watchlists,
        &state.selected,
        state.timeframe,
        state.feed,
        state.market_data,
        state.refresh_secs,
        state.account_refresh_secs,
        state.quote_refresh_secs,
        state.auto_scale,
        state.chart_extended_hours,
        state.view,
        state.equity_range,
        state.equity_adjust_cashflows,
        state.equity_extended_hours,
        state.text_scale,
        ui_state::EquityViewPrefs {
            show_stats: state.equity_show_stats,
            percent: state.equity_percent_view,
            benchmark: state.equity_benchmark,
        },
        &state.keybinds,
        &state.theme,
        state.look,
        state.font,
        state.numeric_font,
        state.logo_provider,
        state.watch_columns,
        state.watch_flash,
        &state.indicators,
        &state.news_prefs,
        &state.screens,
        state.screener.provider,
        state.local_fundamentals,
        state.chart_style,
    ) {
        tracing::warn!(%error, "saving desktop state failed");
    }
}
