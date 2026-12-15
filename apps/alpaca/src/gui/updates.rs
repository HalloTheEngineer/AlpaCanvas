//! updates.

use super::chart_series::{refresh_key, series};
use super::watchlist::sync_watchlist;
use super::watchlist_row::ChangeDirection;
use super::*;
use crate::gui::theme;
use chrono::Utc;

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
    match state.quotes.entry(symbol.to_string()) {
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
    state.dirty_quotes.insert(symbol.to_string());
}

pub(crate) fn apply_watch_price(state: &Rc<RefCell<AppState>>, symbol: &str, price: Decimal) {
    let mut state = state.borrow_mut();
    let entry = state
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
    state.dirty_quotes.insert(symbol.to_string());
}

pub(crate) fn flush_watch_quotes(state: &Rc<RefCell<AppState>>, rows: &WatchRows) {
    let dirty = {
        let mut state = state.borrow_mut();
        if state.dirty_quotes.is_empty() {
            return;
        }
        state.dirty_quotes.drain().collect::<Vec<_>>()
    };
    let (quotes, clock, feed) = {
        let state = state.borrow();
        let quotes = dirty
            .into_iter()
            .filter_map(|symbol| {
                state
                    .quotes
                    .get(&symbol)
                    .copied()
                    .map(|quote| (symbol, quote))
            })
            .collect::<Vec<_>>();
        (quotes, state.clock, state.feed)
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
        set_watch_change(entry, daily, extended, meta);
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

pub(crate) fn set_watch_change(
    entry: &WatchRow,
    daily: Option<Decimal>,
    extended: Option<Decimal>,
    meta: WatchQuoteMeta,
) {
    set_percent(&entry.change, daily);
    set_percent(&entry.extended, extended);
    let baseline = meta.baseline.map(|date| {
        format!(
            "Compared with the {date} regular close ({} feed)",
            meta.feed.as_api().to_uppercase()
        )
    });
    let phase = match meta.phase {
        QuotePhase::PreMarket => Some("Pre-market"),
        QuotePhase::AfterHours => Some("After-hours"),
        QuotePhase::Regular | QuotePhase::Closed => None,
    };
    let daily_tip = match (&baseline, phase) {
        (Some(baseline), Some(phase)) => Some(format!("Daily move. {phase}. {baseline}")),
        (Some(baseline), None) => Some(format!("Daily move. {baseline}")),
        (None, Some(phase)) => Some(format!("Daily move. {phase}.")),
        (None, None) => Some("Daily move".to_string()),
    };
    entry.change.set_tooltip_text(daily_tip.as_deref());
    entry.extended.set_tooltip_text(baseline.as_deref());
}

fn set_percent(label: &Label, value: Option<Decimal>) {
    match value {
        Some(value) => label.set_markup(&percent_markup(value)),
        None => label.set_text(""),
    }
}

pub(crate) fn percent_markup(value: Decimal) -> String {
    let color = if value > Decimal::ZERO {
        theme::up_hex()
    } else if value < Decimal::ZERO {
        theme::down_hex()
    } else {
        theme::muted_hex()
    };
    let sign = if value > Decimal::ZERO { "+" } else { "" };
    format!("<span foreground=\"{color}\">{sign}{value:.2}%</span>")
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
                state.equity = None;
                state.measure = None;
                state.benchmark = None;
                state.benchmark_loading = false;
                state.benchmark_error = None;
                state.equity_error = None;
                state.equity_loading = state.view == ui_state::ChartView::Equity;
                (
                    state.view,
                    state.equity_range,
                    equity_reporting(state.equity_extended_hours),
                    state.equity_benchmark,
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
            state.feed = feed;
            state.market_data = market_data;
            state.measure = None;
            state.bars.clear();
            state.chart_bars.clear();
            state.quotes.clear();
            state.dirty_quotes.clear();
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
            state.borrow_mut().assets = assets;
            (ui.refresh_search)();
            tracing::debug!(count, "asset list updated");
        }
        Update::Loading { symbol, timeframe } => {
            let (view, connection, refresh_secs, account_secs, market) = {
                let state = state.borrow();
                (
                    state.view,
                    connection_status(&state),
                    state.refresh_secs,
                    state.account_refresh_secs,
                    Market::from_symbol(&state.selected),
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
                state.history.insert(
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
        } => {
            let count = bars.len();
            let last_price = bars.last().map(|last| last.close);
            let (current, chart_view, status_text) = {
                let mut state = state.borrow_mut();
                let current = state.selected == symbol && state.timeframe == timeframe;
                let chart_view = state.view == ui_state::ChartView::Chart;
                let key = (symbol.clone(), timeframe);
                // Keep a live tail that is newer than the REST snapshot; otherwise
                // the 20s reconciliation would erase the forming candle.
                // TradingView snapshots are already authoritative and carry
                // cumulative volume; do not merge a stale local tail into them.
                let live_tail = if state.market_data == ui_state::MarketDataSource::TradingView {
                    None
                } else {
                    state
                        .bars
                        .get(&key)
                        .and_then(|series| series.last().cloned())
                };
                state.bars.insert(key.clone(), bars);
                if let Some(tail) = live_tail {
                    if let Some(series) = state.bars.get_mut(&key) {
                        merge_live_tail(series, tail);
                    }
                }
                refresh_key(&mut state, &key);
                let display_count = series(&state, &key).map(|bars| bars.len()).unwrap_or(count);
                if current {
                    state.loading = false;
                    if chart_view {
                        state.status = if cached {
                            format!(
                                "{display_count} bars · cached · updated {} ET",
                                alpa_chart::et_hms(at)
                            )
                        } else {
                            format!(
                                "{display_count} bars · updated {} ET",
                                alpa_chart::et_hms(at)
                            )
                        };
                    }
                }
                (current, chart_view, state.status.clone())
            };
            if current {
                if chart_view {
                    ui.status.set_text(&status_text);
                }
                let view = state.borrow().view;
                ui.chart_stack.set_visible_child_name(chart_page(view));
                ui.chart.queue_draw();
            }
            if let Some(price) = last_price {
                // Chart bars are a price fallback only. They must not drive the
                // watchlist percentage, which is based on daily sessions.
                apply_watch_price(state, &symbol, price);
                alerts_ui::check(ui, state, &symbol, alpa_chart::to_f64(price));
            }
        }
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
            price,
            extended,
            last_close,
            prior_close,
            last_close_date,
            direct_change,
        } => {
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
            if price.is_some() || extended.is_some() {
                // Alerts follow the price shown on the row, which is the
                // extended trade outside the regular session.
                let shown = {
                    let state = state.borrow();
                    let phase = app::quote_phase(state.clock, Utc::now(), last_close_date);
                    state
                        .quotes
                        .get(&symbol)
                        .map(|quote| quote.display_price(phase))
                };
                if let Some(shown) = shown {
                    alerts_ui::check(ui, state, &symbol, alpa_chart::to_f64(shown));
                }
            }
        }
        Update::WatchPrice { symbol, price } => {
            if state.borrow().market_data == ui_state::MarketDataSource::TradingView {
                return;
            }
            apply_watch_price(state, &symbol, price);
            alerts_ui::check(ui, state, &symbol, alpa_chart::to_f64(price));
        }
        Update::TradingViewAccount { account } => {
            state.borrow_mut().tv_account = account;
        }
        Update::News {
            articles,
            errors,
            at,
        } => news::apply_update(state, &ui.options, articles, errors, at),
        Update::Snapshot(snapshot) => {
            {
                let mut state = state.borrow_mut();
                state.positions = snapshot.positions.clone();
                state.orders = snapshot.orders.clone();
                state.clock = snapshot.clock;
            }
            update_snapshot(ui, &snapshot);
            let selected = state.borrow().selected.clone();
            select_table_row(&ui.positions_list, &selected);
            ui.chart.queue_draw();
        }
        Update::Trade {
            symbol,
            price,
            time,
        } => {
            let mut state = state.borrow_mut();
            if state.selected != symbol {
                return;
            }
            let timeframe = state.timeframe;
            let crypto = Market::from_symbol(&symbol).is_crypto();
            tracing::trace!(%symbol, %price, ?time, ?timeframe, "live trade");
            if let Some(bars) = state.bars.get_mut(&(symbol.clone(), timeframe)) {
                alpa_chart::merge_trade(bars, time, price, timeframe, crypto);
                tracing::trace!(len = bars.len(), last = ?bars.last().map(|bar| (bar.time, bar.open, bar.close)), "after trade merge");
            }
            if timeframe != Timeframe::Min1 {
                if let Some(bars) = state.bars.get_mut(&(symbol.clone(), Timeframe::Min1)) {
                    alpa_chart::merge_trade(bars, time, price, Timeframe::Min1, crypto);
                }
            }
            refresh_key(&mut state, &(symbol.clone(), timeframe));
            if timeframe != Timeframe::Min1 {
                refresh_key(&mut state, &(symbol.clone(), Timeframe::Min1));
            }
            drop(state);
            alerts_ui::check(ui, &state_rc, &symbol, alpa_chart::to_f64(price));
            ui.chart.queue_draw();
        }
        Update::TvBar { symbol, bar } => {
            let mut state = state.borrow_mut();
            if state.selected != symbol {
                return;
            }
            let timeframe = state.timeframe;
            let crypto = Market::from_symbol(&symbol).is_crypto();
            tracing::trace!(%symbol, time = ?bar.time, close = %bar.close, volume = bar.volume, "snapshot bar");
            if let Some(bars) = state.bars.get_mut(&(symbol.clone(), timeframe)) {
                alpa_chart::replace_live_bar(bars, bar, timeframe, crypto);
                tracing::trace!(
                    len = bars.len(),
                    last = ?bars.last().map(|bar| (bar.time, bar.close, bar.volume)),
                    "after snapshot"
                );
            }
            refresh_key(&mut state, &(symbol.clone(), timeframe));
            drop(state);
            ui.chart.queue_draw();
        }
        Update::LiveBar { symbol, bar } => {
            let mut state = state.borrow_mut();
            if state.selected != symbol {
                return;
            }
            let timeframe = state.timeframe;
            let crypto = Market::from_symbol(&symbol).is_crypto();
            tracing::trace!(%symbol, bar_time = ?bar.time, close = %bar.close, ?timeframe, "live bar");
            if let Some(bars) = state.bars.get_mut(&(symbol.clone(), timeframe)) {
                alpa_chart::merge_live_bar(bars, bar.clone(), timeframe, crypto);
                tracing::trace!(len = bars.len(), last = ?bars.last().map(|bar| (bar.time, bar.open, bar.close)), "after bar merge");
            }
            if timeframe != Timeframe::Min1 {
                if let Some(bars) = state.bars.get_mut(&(symbol.clone(), Timeframe::Min1)) {
                    alpa_chart::merge_live_bar(bars, bar.clone(), Timeframe::Min1, crypto);
                }
            }
            refresh_key(&mut state, &(symbol.clone(), timeframe));
            if timeframe != Timeframe::Min1 {
                refresh_key(&mut state, &(symbol.clone(), Timeframe::Min1));
            }
            drop(state);
            ui.chart.queue_draw();
        }
        Update::SymbolNotFound { symbol, message } => {
            let current = {
                let mut state = state.borrow_mut();
                if state.selected != symbol {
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
                    Market::Equity => state.equity_stream = status,
                    Market::Crypto => state.crypto_stream = status,
                }
                (
                    connection_status(&state),
                    state.refresh_secs,
                    state.account_refresh_secs,
                    Market::from_symbol(&state.selected),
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
    if state.market_data == ui_state::MarketDataSource::TradingView {
        return StreamState::TradingView;
    }
    if Market::from_symbol(&state.selected).is_crypto() {
        state.crypto_stream.clone()
    } else {
        state.equity_stream.clone()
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
    let phase = app::quote_phase(snapshot.clock, Utc::now(), None);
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
