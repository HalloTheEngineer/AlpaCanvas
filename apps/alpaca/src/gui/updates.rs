//! updates.

use crate::gui::app::{QuotePhase, QuoteState, Ui, WatchRows};
use crate::gui::custom_range::equity_reporting;
use crate::gui::engine::{Command, Snapshot, StreamState, Update};
use crate::gui::state as ui_state;
use crate::gui::table_tab::TableTab;
use crate::gui::tables::{fill_orders, fill_positions, select_table_row};
use crate::gui::{
    alerts_ui, app, chart_widget, news, updates_bars, updates_equity, updates_history,
    watch_sort_automatic, AppState, WatchListUi,
};
use alpa_domain::{Bar, Feed, Market, Timeframe};
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::Label;
use rust_decimal::Decimal;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use super::chart_series::refresh_key;
use super::watchlist::sync_watchlist;
use super::watchlist_row::ChangeDirection;
use crate::gui::theme;
use chrono::Utc;
use rust_decimal::prelude::ToPrimitive;

/// One frame of watchlist quote data. Fields are optional because
/// TradingView sends partial frames: a tick may carry only the extended
/// price, and the regular close arrives on its own poll.
pub(crate) struct WatchQuote {
    pub price: Option<Decimal>,
    pub extended: Option<Decimal>,
    pub last_close: Option<Decimal>,
    pub prior_close: Option<Decimal>,
    pub last_close_date: Option<chrono::NaiveDate>,
    pub direct_change: Option<Decimal>,
}

pub(crate) fn apply_watch_quote(state: &Rc<RefCell<AppState>>, symbol: &str, quote: WatchQuote) {
    let WatchQuote {
        price,
        extended,
        last_close,
        prior_close,
        last_close_date,
        direct_change,
    } = quote;
    if price.is_none() && extended.is_none() {
        return;
    }
    use std::collections::hash_map::Entry;

    let mut state = state.borrow_mut();
    match state.series.quotes.entry(symbol.to_string()) {
        Entry::Occupied(mut occupied) => {
            let entry = occupied.get_mut();
            // Extended ticks arrive without the regular price, and a poll can
            // arrive before the session-close cache is complete. Keep the
            // last known good values instead of blanking the row or its
            // percentages.
            if let Some(price) = price {
                entry.price = price;
            }
            if extended.is_some() {
                entry.extended = extended;
            }
            if direct_change.is_some() {
                entry.direct_change = direct_change;
            }
            if last_close.is_some() {
                entry.last_close = last_close;
                entry.last_close_date = last_close_date;
            }
            if prior_close.is_some() {
                entry.prior_close = prior_close;
            }
        }
        Entry::Vacant(vacant) => {
            // Without a regular price there is nothing to display yet; a
            // later frame carries it.
            let Some(price) = price else {
                return;
            };
            vacant.insert(QuoteState {
                price,
                extended,
                last_close,
                prior_close,
                last_close_date,
                direct_change,
            });
        }
    }
    state.series.dirty.insert(symbol.to_string());
}

pub(crate) fn apply_watch_price(state: &Rc<RefCell<AppState>>, symbol: &str, price: Decimal) {
    let mut state = state.borrow_mut();
    let entry = state
        .series
        .quotes
        .entry(symbol.to_string())
        .or_insert(QuoteState {
            price,
            extended: None,
            last_close: None,
            prior_close: None,
            last_close_date: None,
            direct_change: None,
        });
    entry.price = price;
    state.series.dirty.insert(symbol.to_string());
}

pub(crate) fn flush_watch_quotes(
    state: &Rc<RefCell<AppState>>,
    rows: &WatchRows,
    watches: &Rc<RefCell<HashMap<u64, WatchListUi>>>,
) {
    let dirty = {
        let mut state = state.borrow_mut();
        if state.series.dirty.is_empty() {
            return;
        }
        state.series.dirty.drain().collect::<Vec<_>>()
    };
    let (quotes, clock, feed) = {
        let state = state.borrow();
        let quotes = dirty
            .into_iter()
            .filter_map(|symbol| {
                state
                    .series
                    .quotes
                    .get(&symbol)
                    .copied()
                    .map(|quote| (symbol, quote))
            })
            .collect::<Vec<_>>();
        (quotes, state.core.clock, state.settings.feed)
    };
    let now = Utc::now();
    for (symbol, quote) in quotes {
        let (daily, extended, phase) = quote.percentages(&symbol, now, clock);
        set_watch_quote(
            rows,
            &symbol,
            Some(quote.display_price(phase)),
            daily,
            extended,
            WatchQuoteMeta {
                phase,
                baseline: quote.last_close_date,
                feed,
            },
        );
    }
    if state.borrow().watchlist.sort.field.uses_quotes() {
        watch_sort_automatic::invalidate(state, watches);
    }
}

#[derive(Clone, Copy)]
pub(crate) struct WatchQuoteMeta {
    pub phase: QuotePhase,
    pub baseline: Option<chrono::NaiveDate>,
    pub feed: Feed,
}

pub(crate) fn set_watch_quote(
    rows: &WatchRows,
    symbol: &str,
    price: Option<Decimal>,
    daily: Option<Decimal>,
    extended: Option<Decimal>,
    meta: WatchQuoteMeta,
) {
    tracing::debug!(%symbol, ?price, ?daily, ?extended, "watch quote");
    let rows = rows.borrow();
    for entry in rows.values().filter(|entry| entry.symbol == symbol) {
        let previous_price = label_number(&entry.price);
        let previous_daily = label_number(&entry.change);
        let previous_extended = label_number(&entry.extended);
        entry.price.set_text(
            &price
                .map(|value| format!("{value:.2}"))
                .unwrap_or_else(|| "—".to_string()),
        );
        super::watchlist_row::set_watch_change(entry, daily, extended, meta);
        let direction = change_direction(previous_price, price)
            .or_else(|| change_direction(previous_daily, daily))
            .or_else(|| change_direction(previous_extended, extended));
        if let Some(direction) = direction {
            entry.flash(direction);
        }
    }
}

fn label_number(label: &Label) -> Option<Decimal> {
    let text = label.text();
    let text = text.trim().trim_end_matches('%').trim_start_matches('+');
    text.parse().ok()
}

fn change_direction(previous: Option<Decimal>, next: Option<Decimal>) -> Option<ChangeDirection> {
    let (previous, next) = (previous?, next?);
    if next > previous {
        Some(ChangeDirection::Up)
    } else if next < previous {
        Some(ChangeDirection::Down)
    } else {
        None
    }
}

pub(crate) fn percent_markup(value: Decimal) -> String {
    let sign = if value > Decimal::ZERO { "+" } else { "" };
    crate::gui::finance::signed_markup(value.to_f64().unwrap_or(0.0), &format!("{sign}{value:.2}%"))
}

pub(crate) fn redraw_live_chart(ui: &Ui, state: &Rc<RefCell<AppState>>) {
    if state.borrow().replay.session.is_some() {
        return;
    }
    chart_widget::blend_auto_range(state);
    ui.chart.queue_draw();
}

pub(crate) fn handle_update(ui: &Ui, state: &Rc<RefCell<AppState>>, update: Update) {
    let state_rc = state.clone();
    match update {
        Update::Session {
            mode,
            source,
            live,
            warnings,
        } => {
            ui.stack.set_visible_child_name("main");
            if warnings.is_empty() {
                ui.warning.set_visible(false);
            } else {
                ui.warning.set_tooltip_text(Some(&warnings.join("\n")));
                ui.warning.set_visible(true);
            }
            if live {
                ui.badge.set_markup(&format!(
                    "<span foreground=\"{}\" weight=\"bold\">LIVE</span>",
                    theme::down_hex()
                ));
            } else {
                ui.badge.set_markup(&format!(
                    "<span foreground=\"{}\" weight=\"bold\">PAPER</span>",
                    theme::up_hex()
                ));
            }
            ui.subtitle.set_text(&format!("{mode} · {source}"));
            let (view, range, reporting, benchmark) = {
                let mut state = state.borrow_mut();
                state.account.equity = None;
                state.viewport.measure = None;
                state.account.benchmark = None;
                state.account.benchmark_loading = false;
                state.account.benchmark_error = None;
                state.equity_view.error = None;
                state.equity_view.loading = state.viewport.view == ui_state::ChartView::Equity;
                (
                    state.viewport.view,
                    state.equity_view.range,
                    equity_reporting(state.equity_view.extended_hours),
                    state.equity_view.benchmark,
                )
            };
            sync_watchlist(state);
            let commands = state.borrow().commands.clone();
            if view == ui_state::ChartView::Equity {
                let _ = commands.try_send(Command::SetEquityView {
                    visible: true,
                    range,
                    reporting,
                    benchmark,
                });
            }
            ui.equity_chart.queue_draw();
            ui.performance.populate(&state_rc.borrow());
        }
        Update::Settings { feed, market_data } => {
            let mut state = state.borrow_mut();
            state.settings.feed = feed;
            state.settings.market_data = market_data;
            state.viewport.measure = None;
            state.series.bars.clear();
            state.chart_bars.clear();
            state.series.quotes.clear();
            state.series.dirty.clear();
            drop(state);
            ui.chart.queue_draw();
        }
        Update::EquityLoading { range } => updates_equity::equity_loading(ui, state, range),
        Update::Equity {
            range,
            history,
            cached,
        } => updates_equity::equity(ui, state, range, history, cached),
        Update::EquityError { range, message } => {
            updates_equity::equity_error(ui, state, range, message)
        }
        Update::BenchmarkLoading { range } => updates_equity::benchmark_loading(ui, state, range),
        Update::Benchmark { range, series } => updates_equity::benchmark(ui, state, range, series),
        Update::BenchmarkError { range, message } => {
            updates_equity::benchmark_error(ui, state, range, message)
        }
        Update::Assets(assets) => {
            let count = assets.len();
            state.borrow_mut().account.assets = assets;
            (ui.refresh_search)();
            tracing::debug!(count, "asset list updated");
        }
        Update::Loading { symbol, timeframe } => {
            let (view, connection, refresh_secs, account_secs, market) = {
                let state = state.borrow();
                (
                    state.viewport.view,
                    connection_status(&state),
                    state.settings.refresh_secs,
                    state.settings.account_refresh_secs,
                    Market::from_symbol(&state.selection.symbol),
                )
            };
            ui.chart_stack.set_visible_child_name(chart_page(view));
            set_connection(
                &ui.connection,
                &connection,
                refresh_secs,
                account_secs,
                market,
            );
            {
                let mut state = state.borrow_mut();
                state.loading = true;
                state.series.history.insert(
                    (symbol.clone(), timeframe),
                    crate::gui::history::HistoryLoad::default(),
                );
            }
            ui.symbol_label.set_text(&symbol);
            ui.symbol_label.set_tooltip_text(Some(&symbol));
            ui.status
                .set_text(&format!("Loading {symbol} {}…", timeframe.as_api()));
            ui.chart.queue_draw();
        }
        Update::Bars {
            symbol,
            timeframe,
            bars,
            at,
            cached,
            fallback,
        } => updates_bars::bars(ui, state, symbol, timeframe, bars, at, cached, fallback),
        Update::BarsOlder {
            symbol,
            timeframe,
            bars,
            exhausted,
        } => updates_history::bars_older(ui, state, symbol, timeframe, bars, exhausted),
        Update::BarsOlderFailed { symbol, timeframe } => {
            updates_history::bars_older_failed(state, &symbol, timeframe)
        }
        Update::WatchQuote {
            symbol,
            source,
            price,
            extended,
            trade_at,
            extended_trade_at,
            last_close,
            prior_close,
            last_close_date,
            direct_change,
        } => {
            if state.borrow().settings.market_data != source {
                return;
            }
            apply_watch_quote(
                state,
                &symbol,
                WatchQuote {
                    price,
                    extended,
                    last_close,
                    prior_close,
                    last_close_date,
                    direct_change,
                },
            );
            // Match the watchlist's session price, but only evaluate a trade
            // when this update supplies the timestamp for that price.
            let phase = app::quote_phase(state.borrow().core.clock, Utc::now());
            let (price, at) = if phase != app::QuotePhase::Regular
                && state
                    .borrow()
                    .series
                    .quotes
                    .get(&symbol)
                    .is_some_and(|quote| quote.extended.is_some())
            {
                (extended, extended_trade_at)
            } else {
                (price, trade_at)
            };
            alerts_ui::observe_trade(ui, state, &symbol, price, at);
        }
        Update::WatchPrice {
            symbol,
            price,
            trade_at,
        } => {
            if state.borrow().settings.market_data == ui_state::MarketDataSource::TradingView {
                return;
            }
            apply_watch_price(state, &symbol, price);
            alerts_ui::observe_trade(ui, state, &symbol, Some(price), trade_at);
        }
        Update::TradingViewAccount { account } => {
            state.borrow_mut().account.tv_account = account;
        }
        Update::News {
            articles,
            errors,
            at,
            generation,
        } => {
            let current = {
                let state = state.borrow();
                news::update_generation_is_current(
                    state.news.generation,
                    state.news.loading,
                    generation,
                )
            };
            if current {
                news::apply_update(state, &ui.options, articles, errors, at);
            }
        }
        Update::Snapshot(snapshot) => {
            {
                let mut state = state.borrow_mut();
                state.account.positions = snapshot.positions.clone();
                state.account.orders = snapshot.orders.clone();
                state.core.clock = snapshot.clock;
            }
            update_snapshot(ui, &snapshot);
            let selected = state.borrow().selection.symbol.clone();
            select_table_row(&ui.positions_list, &selected);
            ui.chart.queue_draw();
        }
        Update::Trade {
            symbol,
            price,
            time,
        } => {
            let mut state = state.borrow_mut();
            if state.selection.symbol != symbol {
                return;
            }
            let timeframe = state.selection.timeframe;
            let crypto = Market::from_symbol(&symbol).is_crypto();
            if state.series.fallback.contains(&(symbol.clone(), timeframe)) {
                return;
            }
            tracing::trace!(%symbol, %price, ?time, ?timeframe, "live trade");
            if let Some(bars) = state.series.bars.get_mut(&(symbol.clone(), timeframe)) {
                alpa_chart::merge_trade(bars, time, price, timeframe, crypto);
                tracing::trace!(len = bars.len(), last = ?bars.last().map(|bar| (bar.time, bar.open, bar.close)), "after trade merge");
            }
            if timeframe != Timeframe::Min1 {
                if let Some(bars) = state
                    .series
                    .bars
                    .get_mut(&(symbol.clone(), Timeframe::Min1))
                {
                    alpa_chart::merge_trade(bars, time, price, Timeframe::Min1, crypto);
                }
            }
            refresh_key(&mut state, &(symbol.clone(), timeframe));
            if timeframe != Timeframe::Min1 {
                refresh_key(&mut state, &(symbol.clone(), Timeframe::Min1));
            }
            drop(state);
            redraw_live_chart(ui, &state_rc);
        }
        Update::TvBar { symbol, bar } => {
            let mut state = state.borrow_mut();
            if state.selection.symbol != symbol {
                return;
            }
            let timeframe = state.selection.timeframe;
            let crypto = Market::from_symbol(&symbol).is_crypto();
            if state.series.fallback.contains(&(symbol.clone(), timeframe)) {
                return;
            }
            tracing::trace!(%symbol, time = ?bar.time, close = %bar.close, volume = bar.volume, "snapshot bar");
            if let Some(bars) = state.series.bars.get_mut(&(symbol.clone(), timeframe)) {
                alpa_chart::replace_live_bar(bars, bar, timeframe, crypto);
                tracing::trace!(
                    len = bars.len(),
                    last = ?bars.last().map(|bar| (bar.time, bar.close, bar.volume)),
                    "after snapshot"
                );
            }
            refresh_key(&mut state, &(symbol.clone(), timeframe));
            drop(state);
            redraw_live_chart(ui, &state_rc);
        }
        Update::LiveBar { symbol, bar } => {
            let mut state = state.borrow_mut();
            if state.selection.symbol != symbol {
                return;
            }
            let timeframe = state.selection.timeframe;
            let crypto = Market::from_symbol(&symbol).is_crypto();
            if state.series.fallback.contains(&(symbol.clone(), timeframe)) {
                return;
            }
            tracing::trace!(%symbol, bar_time = ?bar.time, close = %bar.close, ?timeframe, "live bar");
            if let Some(bars) = state.series.bars.get_mut(&(symbol.clone(), timeframe)) {
                alpa_chart::merge_live_bar(bars, bar.clone(), timeframe, crypto);
                tracing::trace!(len = bars.len(), last = ?bars.last().map(|bar| (bar.time, bar.open, bar.close)), "after bar merge");
            }
            if timeframe != Timeframe::Min1 {
                if let Some(bars) = state
                    .series
                    .bars
                    .get_mut(&(symbol.clone(), Timeframe::Min1))
                {
                    alpa_chart::merge_live_bar(bars, bar.clone(), Timeframe::Min1, crypto);
                }
            }
            refresh_key(&mut state, &(symbol.clone(), timeframe));
            if timeframe != Timeframe::Min1 {
                refresh_key(&mut state, &(symbol.clone(), Timeframe::Min1));
            }
            drop(state);
            redraw_live_chart(ui, &state_rc);
        }
        Update::SymbolNotFound { symbol, message } => {
            let current = {
                let mut state = state.borrow_mut();
                if state.selection.symbol != symbol {
                    return;
                }
                state.loading = false;
                state.status = message.clone();
                true
            };
            if current {
                ui.status.set_markup(&format!(
                    "<span foreground=\"{}\">{}</span>",
                    theme::down_hex(),
                    glib::markup_escape_text(&message)
                ));
                ui.not_found.set_markup(&format!(
                    "<span size=\"x-large\" weight=\"bold\">Ticker not found</span>\n\n{}",
                    glib::markup_escape_text(&message)
                ));
                ui.chart_stack.set_visible_child_name("not-found");
            }
        }
        Update::StreamStatus {
            market,
            state: status,
        } => {
            tracing::debug!(?market, ?status, "stream status");
            let (selected_status, refresh_secs, account_secs, selected_market) = {
                let mut state = state.borrow_mut();
                match market {
                    Market::Equity => state.equity_view.stream = status,
                    Market::Crypto => state.account.crypto_stream = status,
                }
                (
                    connection_status(&state),
                    state.settings.refresh_secs,
                    state.settings.account_refresh_secs,
                    Market::from_symbol(&state.selection.symbol),
                )
            };
            set_connection(
                &ui.connection,
                &selected_status,
                refresh_secs,
                account_secs,
                selected_market,
            );
        }
        Update::Error(message) => {
            ui.status.set_markup(&format!(
                "<span foreground=\"{}\">{}</span>",
                theme::down_hex(),
                glib::markup_escape_text(&message)
            ));
        }
        Update::AuthError { message, hint } => {
            state.borrow_mut().loading = false;
            ui.error_body
                .set_text(&format!("{message}\n\n{}", hint.unwrap_or_default()));
            ui.stack.set_visible_child_name("error");
        }
    }
}

pub(crate) fn connection_status(state: &AppState) -> StreamState {
    if state.settings.market_data == ui_state::MarketDataSource::TradingView {
        return StreamState::TradingView;
    }
    if Market::from_symbol(&state.selection.symbol).is_crypto() {
        state.account.crypto_stream.clone()
    } else {
        state.equity_view.stream.clone()
    }
}

pub(crate) fn merge_live_tail(series: &mut Vec<Bar>, tail: Bar) {
    match series.last_mut() {
        Some(last) if last.time == tail.time => {
            last.high = last.high.max(tail.high);
            last.low = last.low.min(tail.low);
            last.close = tail.close;
        }
        Some(last) if last.time < tail.time => series.push(tail),
        _ => {}
    }
}

pub(crate) fn chart_page(view: ui_state::ChartView) -> &'static str {
    match view {
        ui_state::ChartView::Chart => "price",
        ui_state::ChartView::Equity => "equity",
    }
}

pub(crate) fn update_snapshot(ui: &Ui, snapshot: &Snapshot) {
    ui.positions.set_text(&snapshot.positions.len().to_string());
    if let Some(account) = &snapshot.account {
        ui.equity.set_text(&money(account.equity));
        ui.buying_power.set_text(&money(account.buying_power));
        let pl = account.day_pl();
        let color = if pl.unwrap_or_default() >= Decimal::ZERO {
            theme::up_hex()
        } else {
            theme::down_hex()
        };
        ui.day_pl.set_markup(&format!(
            "<span foreground=\"{color}\">{}</span>",
            signed(pl)
        ));
    }
    // The stat describes the exchange, not the selected symbol, so it does
    // not need a provider close date: the session calendar fills that in.
    let phase = app::quote_phase(snapshot.clock, Utc::now());
    ui.market.set_text(phase.label());

    fill_positions(&ui.positions_list, &snapshot.positions);
    ui.positions_tab
        .set_tooltip_text(Some(&format!("Positions ({})", snapshot.positions.len())));
    fill_orders(&ui.orders_list, &snapshot.orders);
    ui.orders_tab
        .set_tooltip_text(Some(&format!("Orders ({})", snapshot.orders.len())));
    let (title, count) = match ui.table_tab.get() {
        TableTab::Positions => ("POSITIONS", snapshot.positions.len()),
        TableTab::Orders => ("ORDERS", snapshot.orders.len()),
    };
    ui.table_title.set_text(&format!("{title} ({count})"));
}

pub(crate) fn money(value: Option<Decimal>) -> String {
    value
        .map(|value| format!("{value:.2}"))
        .unwrap_or_else(|| "—".to_string())
}

pub(crate) fn signed(value: Option<Decimal>) -> String {
    value
        .map(|value| format!("{value:+.2}"))
        .unwrap_or_else(|| "—".to_string())
}

pub(crate) fn set_connection(
    label: &Label,
    status: &StreamState,
    refresh_secs: u64,
    account_secs: u64,
    market: Market,
) {
    let (text, color, tooltip) = match status {
        StreamState::Connecting => (
            "● connecting · WebSocket".to_string(),
            theme::warning_hex(),
            format!("Connecting to the {market} market-data stream"),
        ),
        StreamState::Live => (
            "● live · WebSocket".to_string(),
            theme::order_filled_hex(),
            format!(
                "{market} data streams over the Alpaca WebSocket. Account and positions poll every {account_secs}s."
            ),
        ),
        StreamState::RestOnly => (
            format!("● polling · {refresh_secs}s"),
            theme::warning_hex(),
            format!(
                "No WebSocket for {market}. Chart REST polling every {refresh_secs}s; account and positions every {account_secs}s."
            ),
        ),
        StreamState::TradingView => (
            "● streaming · TradingView".to_string(),
            theme::warning_hex(),
            format!(
                "Chart bars and watchlist quotes stream from unofficial TradingView guest data, which may be delayed. Account and positions stay on Alpaca and poll every {account_secs}s."
            ),
        ),
        StreamState::Reconnecting { attempt, delay_ms } => (
            "● reconnecting · WebSocket".to_string(),
            theme::warning_hex(),
            format!(
                "Reconnecting the {market} stream (attempt {attempt}) in {delay_ms}ms. REST polling continues."
            ),
        ),
        StreamState::Offline(message) => (
            format!("● polling · {refresh_secs}s"),
            theme::down_hex(),
            format!(
                "WebSocket unavailable for {market}: {message}. Chart REST polling every {refresh_secs}s; account and positions every {account_secs}s."
            ),
        ),
    };
    label.set_markup(&format!("<span foreground=\"{color}\">{text}</span>"));
    label.set_tooltip_text(Some(&tooltip));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quote_changes_pick_a_flash_direction() {
        assert_eq!(
            change_direction(Some(Decimal::from(10)), Some(Decimal::from(11))),
            Some(ChangeDirection::Up)
        );
        assert_eq!(
            change_direction(Some(Decimal::from(10)), Some(Decimal::from(9))),
            Some(ChangeDirection::Down)
        );
        assert_eq!(
            change_direction(Some(Decimal::from(10)), Some(Decimal::from(10))),
            None
        );
    }

    #[test]
    fn first_quotes_and_missing_values_do_not_flash() {
        assert_eq!(change_direction(None, Some(Decimal::from(10))), None);
        assert_eq!(change_direction(Some(Decimal::from(10)), None), None);
        assert_eq!(change_direction(None, None), None);
    }
}
