//! updates.

use super::chart_series::{refresh_key, series};
use super::watchlist::sync_watchlist;
use super::*;
use crate::gui::theme;
use chrono::Utc;

pub(crate) fn apply_watch_quote(
    state: &Rc<RefCell<AppState>>,
    symbol: &str,
    price: Option<Decimal>,
    last_close: Option<Decimal>,
    prior_close: Option<Decimal>,
    last_close_date: Option<chrono::NaiveDate>,
    direct_change: Option<Decimal>,
) {
    if let Some(price) = price {
        let mut state = state.borrow_mut();
        let entry = state
            .quotes
            .entry(symbol.to_string())
            .or_insert(QuoteState {
                price,
                last_close,
                prior_close,
                last_close_date,
                direct_change,
            });
        entry.price = price;
        entry.direct_change = direct_change;
        // A later poll can arrive before the session-close cache is complete.
        // Keep the last known good bases instead of blanking the percentages.
        if last_close.is_some() {
            entry.last_close = last_close;
            entry.last_close_date = last_close_date;
        }
        if prior_close.is_some() {
            entry.prior_close = prior_close;
        }
        state.dirty_quotes.insert(symbol.to_string());
    }
}

pub(crate) fn apply_watch_price(state: &Rc<RefCell<AppState>>, symbol: &str, price: Decimal) {
    let mut state = state.borrow_mut();
    let entry = state
        .quotes
        .entry(symbol.to_string())
        .or_insert(QuoteState {
            price,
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
            Some(quote.price),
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
        entry.price.set_text(
            &price
                .map(|value| format!("{value:.2}"))
                .unwrap_or_else(|| "—".to_string()),
        );
        set_watch_change(entry, daily, extended, meta);
    }
}

pub(crate) fn set_watch_change(
    entry: &WatchRow,
    daily: Option<Decimal>,
    extended: Option<Decimal>,
    meta: WatchQuoteMeta,
) {
    let markup = change_markup(daily, extended, meta.phase);
    if markup.is_empty() {
        entry.change.set_text("");
    } else {
        entry.change.set_markup(&markup);
    }
    let tooltip = meta.baseline.map(|date| {
        format!(
            "Compared with the {date} regular close ({} feed)",
            meta.feed.as_api().to_uppercase()
        )
    });
    entry.change.set_tooltip_text(tooltip.as_deref());
}

pub(crate) fn change_markup(
    daily: Option<Decimal>,
    extended: Option<Decimal>,
    phase: QuotePhase,
) -> String {
    let mut parts = Vec::new();
    if let Some(extended) = extended {
        let prefix = if phase == QuotePhase::AfterHours {
            "AH "
        } else {
            ""
        };
        parts.push(change_span(extended, true, prefix));
    }
    if let Some(daily) = daily {
        let prefix = if phase == QuotePhase::PreMarket {
            "PRE "
        } else {
            ""
        };
        parts.push(change_span(daily, false, prefix));
    }
    parts.join(" ")
}

fn change_span(value: Decimal, brackets: bool, prefix: &str) -> String {
    let color = if value >= Decimal::ZERO {
        theme::up_hex()
    } else {
        theme::down_hex()
    };
    let sign = if value >= Decimal::ZERO { "+" } else { "" };
    if brackets {
        format!("<span foreground=\"{color}\">({prefix}{sign}{value:.2}%)</span>")
    } else {
        format!("<span foreground=\"{color}\">{prefix}{sign}{value:.2}%</span>")
    }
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
        Update::EquityLoading { range } => {
            let mut state = state.borrow_mut();
            if state.equity_range != range {
                return;
            }
            state.equity_loading = true;
            state.equity_error = None;
            let equity_view = state.view == ui_state::ChartView::Equity;
            let status = format!("Loading equity {}…", range.description());
            if equity_view {
                state.status = status.clone();
            }
            drop(state);
            if equity_view {
                ui.status.set_text(&status);
            }
            ui.equity_chart.queue_draw();
            ui.performance.populate(&state_rc.borrow());
        }
        Update::Equity {
            range,
            history,
            cached,
        } => {
            let mut state = state.borrow_mut();
            if state.equity_range != range
                || history.reporting != equity_reporting(state.equity_extended_hours)
            {
                return;
            }
            let count = history.points.len();
            let adjust = state.equity_adjust_cashflows;
            let extended_hours = history.reporting == IntradayReporting::ExtendedHours;
            let summary = history.summary(adjust);
            let updated = summary.latest_time;
            let high = summary
                .high
                .map(|value| alpa_chart::money(alpa_chart::to_f64(value)));
            let low = summary
                .low
                .map(|value| alpa_chart::money(alpa_chart::to_f64(value)));
            state.equity = Some(history);
            state.equity_loading = false;
            state.equity_error = None;
            let equity_view = state.view == ui_state::ChartView::Equity;
            let status = match updated {
                Some(time) => {
                    let suffix = if cached { " · cached" } else { "" };
                    let adjusted = if adjust { " · cashflow adjusted" } else { "" };
                    let hours = if extended_hours { " · ext hours" } else { "" };
                    let range = match (high, low) {
                        (Some(high), Some(low)) => format!(" · H {high} · L {low}"),
                        _ => String::new(),
                    };
                    format!(
                        "{count} points{suffix}{adjusted}{hours}{range} · updated {} ET",
                        alpa_chart::et_hms(time)
                    )
                }
                None => format!("{count} points · no history"),
            };
            if equity_view {
                state.status = status.clone();
            }
            drop(state);
            if equity_view {
                ui.status.set_text(&status);
            }
            ui.equity_chart.queue_draw();
            ui.performance.populate(&state_rc.borrow());
        }
        Update::EquityError { range, message } => {
            let mut state = state.borrow_mut();
            if state.equity_range != range {
                return;
            }
            state.equity_loading = false;
            state.benchmark_loading = false;
            state.equity_error = Some(message.clone());
            let equity_view = state.view == ui_state::ChartView::Equity;
            if equity_view {
                state.status = message.clone();
            }
            drop(state);
            if equity_view {
                ui.status.set_text(&message);
            }
            ui.equity_chart.queue_draw();
            ui.performance.populate(&state_rc.borrow());
        }
        Update::BenchmarkLoading { range } => {
            let mut state = state.borrow_mut();
            if state.equity_range != range || !state.equity_benchmark {
                return;
            }
            state.benchmark_loading = true;
            state.benchmark_error = None;
            drop(state);
            ui.equity_chart.queue_draw();
            ui.performance.populate(&state_rc.borrow());
        }
        Update::Benchmark { range, series } => {
            let mut state = state.borrow_mut();
            if state.equity_range != range || !state.equity_benchmark {
                return;
            }
            state.benchmark = Some(series);
            state.benchmark_loading = false;
            state.benchmark_error = None;
            drop(state);
            ui.equity_chart.queue_draw();
            ui.performance.populate(&state_rc.borrow());
        }
        Update::BenchmarkError { range, message } => {
            let mut state = state.borrow_mut();
            if state.equity_range != range || !state.equity_benchmark {
                return;
            }
            state.benchmark_loading = false;
            state.benchmark_error = Some(message);
            drop(state);
            ui.equity_chart.queue_draw();
            ui.performance.populate(&state_rc.borrow());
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
            state.borrow_mut().loading = true;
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
        Update::WatchQuote {
            symbol,
            price,
            last_close,
            prior_close,
            last_close_date,
            direct_change,
        } => {
            apply_watch_quote(
                state,
                &symbol,
                price,
                last_close,
                prior_close,
                last_close_date,
                direct_change,
            );
            if let Some(price) = price {
                alerts_ui::check(ui, state, &symbol, alpa_chart::to_f64(price));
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
    if let Some(clock) = snapshot.clock {
        ui.market
            .set_text(if clock.is_open { "Open" } else { "Closed" });
    }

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
