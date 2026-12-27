//! Watchlist quote snapshots, regular-session closes, and cached prices.

use super::types::{Update, SNAPSHOT_CLOSED_SECS, SNAPSHOT_OPEN_SECS};
use alpa_client::{AlpacaClient, BarsQuery};
use alpa_domain::{Adjustment, Bar, Feed, Market, Symbol, Timeframe};
use async_channel::Sender;
use chrono::{DateTime, Datelike, NaiveDate, TimeZone, Utc};
use chrono_tz::America::New_York;
use rust_decimal::Decimal;
use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

struct CachedQuote {
    price: Decimal,
    last_close: Option<Decimal>,
    prior_close: Option<Decimal>,
    at: Instant,
}

/// Regular-session closes used by the watchlist percentages.
///
/// Alpaca snapshots expose a live price but not a reliable regular-session
/// close once extended hours are active. We read the final minute of each
/// completed session instead and cache it by ET date.
#[derive(Default)]
struct SessionCloses {
    feed: Option<Feed>,
    closes: HashMap<String, Vec<(NaiveDate, Decimal)>>,
    attempted: HashMap<(String, NaiveDate), Instant>,
}

impl SessionCloses {
    fn reset(&mut self, feed: Feed) {
        if self.feed != Some(feed) {
            self.feed = Some(feed);
            self.closes.clear();
            self.attempted.clear();
        }
    }

    fn latest_two(&self, symbol: &str) -> (Option<Decimal>, Option<Decimal>, Option<NaiveDate>) {
        let Some(rows) = self.closes.get(symbol) else {
            return (None, None, None);
        };
        let mut rows = rows.clone();
        rows.sort_by_key(|(date, _)| std::cmp::Reverse(*date));
        (
            rows.first().map(|(_, close)| *close),
            rows.get(1).map(|(_, close)| *close),
            rows.first().map(|(date, _)| *date),
        )
    }

    fn count_since(&self, symbol: &str, date: NaiveDate) -> usize {
        self.closes
            .get(symbol)
            .map(|rows| rows.iter().filter(|(day, _)| *day >= date).count())
            .unwrap_or(0)
    }

    fn has_close(&self, symbol: &str, date: NaiveDate) -> bool {
        self.closes
            .get(symbol)
            .is_some_and(|rows| rows.iter().any(|(day, _)| *day == date))
    }

    fn insert(&mut self, symbol: &str, date: NaiveDate, close: Decimal) {
        let rows = self.closes.entry(symbol.to_string()).or_default();
        if let Some(row) = rows.iter_mut().find(|(day, _)| *day == date) {
            row.1 = close;
        } else {
            rows.push((date, close));
        }
    }

    fn should_try(&self, symbol: &str, date: NaiveDate, today: NaiveDate) -> bool {
        if self.has_close(symbol, date) {
            return false;
        }
        match self.attempted.get(&(symbol.to_string(), date)) {
            None => true,
            Some(at) => date == today && at.elapsed() >= Duration::from_secs(60),
        }
    }

    async fn ensure(&mut self, client: &AlpacaClient, symbols: &[String], feed: Feed) {
        self.reset(feed);
        let equities = symbols
            .iter()
            .filter(|symbol| !Market::from_symbol(symbol).is_crypto())
            .cloned()
            .collect::<Vec<_>>();
        if equities.is_empty() {
            return;
        }
        let today = Utc::now().with_timezone(&New_York).date_naive();
        for date in session_dates(Utc::now()) {
            let missing = equities
                .iter()
                .filter(|symbol| {
                    self.count_since(symbol, date) < 2 && self.should_try(symbol, date, today)
                })
                .cloned()
                .collect::<Vec<_>>();
            if missing.is_empty() {
                continue;
            }
            self.fetch_date(client, date, &missing, feed).await;
        }
    }

    async fn fetch_date(
        &mut self,
        client: &AlpacaClient,
        date: NaiveDate,
        symbols: &[String],
        feed: Feed,
    ) {
        // Ask for the window that matches the calendar first: a 13:00 close
        // needs the closing auction, not the after-hours prints before 16:00.
        let early_close = alpa_chart::is_early_close(date);
        let mut found = self
            .fetch_window(client, date, symbols, feed, early_close)
            .await;
        let remaining = symbols
            .iter()
            .filter(|symbol| !found.contains(*symbol))
            .cloned()
            .collect::<Vec<_>>();
        if !remaining.is_empty() {
            found.extend(
                self.fetch_window(client, date, &remaining, feed, !early_close)
                    .await,
            );
        }
        let attempted_at = Instant::now();
        for symbol in symbols {
            self.attempted.insert((symbol.clone(), date), attempted_at);
        }
    }

    async fn fetch_window(
        &mut self,
        client: &AlpacaClient,
        date: NaiveDate,
        symbols: &[String],
        feed: Feed,
        early_close: bool,
    ) -> HashSet<String> {
        let Some((start, end)) = session_window(date, early_close) else {
            return HashSet::new();
        };
        let mut found = HashSet::new();
        for chunk in symbols.chunks(50) {
            let query = BarsQuery {
                timeframe: Timeframe::Min1,
                limit: (chunk.len() as u32).saturating_mul(40).clamp(100, 10_000),
                feed,
                adjustment: Adjustment::All,
                start: Some(start),
                end: Some(end),
            };
            let wanted = chunk
                .iter()
                .map(|symbol| Symbol::new(symbol.as_str()))
                .collect::<Vec<_>>();
            match client.bars_multi(&wanted, &query).await {
                Ok(quotes) => {
                    for (symbol, bars) in quotes {
                        if let Some(close) = close_from_bars(&bars, date) {
                            let symbol = symbol.to_ascii_uppercase();
                            self.insert(&symbol, date, close);
                            found.insert(symbol);
                        }
                    }
                }
                Err(error) => {
                    tracing::debug!(%error, "session close batch failed");
                    for symbol in chunk {
                        let symbol = Symbol::new(symbol.as_str());
                        if let Ok(bars) = client.bars(&symbol, &query).await {
                            if let Some(close) = close_from_bars(&bars, date) {
                                self.insert(symbol.as_str(), date, close);
                                found.insert(symbol.as_str().to_string());
                            }
                        }
                    }
                }
            }
        }
        found
    }
}

/// Cached watchlist quotes and the regular-session closes they depend on.
#[derive(Default)]
pub(super) struct QuoteCache {
    quotes: HashMap<String, CachedQuote>,
    session_closes: SessionCloses,
}

impl QuoteCache {
    pub(super) fn is_stale(&self, symbol: &str, ttl: Duration) -> bool {
        self.quotes
            .get(symbol)
            .is_none_or(|quote| quote.at.elapsed() >= ttl)
    }

    pub(super) fn get(&self, symbol: &str) -> Option<(Decimal, Option<Decimal>, Option<Decimal>)> {
        self.quotes
            .get(symbol)
            .map(|quote| (quote.price, quote.last_close, quote.prior_close))
    }

    pub(super) fn insert(
        &mut self,
        symbol: &str,
        price: Decimal,
        last_close: Option<Decimal>,
        prior_close: Option<Decimal>,
    ) {
        self.quotes.insert(
            symbol.to_string(),
            CachedQuote {
                price,
                last_close,
                prior_close,
                at: Instant::now(),
            },
        );
    }

    pub(super) fn reset(&mut self, feed: Feed) {
        self.quotes.clear();
        self.session_closes.reset(feed);
    }

    fn bases(&self, symbol: &str) -> (Option<Decimal>, Option<Decimal>, Option<NaiveDate>) {
        if Market::from_symbol(symbol).is_crypto() {
            self.quotes
                .get(symbol)
                .map(|quote| (quote.last_close, quote.prior_close, None))
                .unwrap_or((None, None, None))
        } else {
            let (last, prior, date) = self.session_closes.latest_two(symbol);
            if last.is_some() {
                (last, prior, date)
            } else {
                self.quotes
                    .get(symbol)
                    .map(|quote| (quote.last_close, quote.prior_close, None))
                    .unwrap_or((None, None, None))
            }
        }
    }

    async fn ensure_session_closes(
        &mut self,
        client: &AlpacaClient,
        symbols: &[String],
        feed: Feed,
    ) {
        self.session_closes.ensure(client, symbols, feed).await;
    }
}

/// Start the engine thread. The returned receiver is consumed on the GTK main
/// thread with `glib::spawn_future_local`.
pub(super) async fn refresh_quotes(
    client: &AlpacaClient,
    updates: &Sender<Update>,
    cache: &mut QuoteCache,
    symbols: &[String],
    feed: Feed,
    market_open: bool,
    invalid: &HashMap<String, Instant>,
) {
    if symbols.is_empty() {
        return;
    }
    let requested = symbols
        .iter()
        .filter(|symbol| !symbol.contains(':') && !invalid.contains_key(*symbol))
        .cloned()
        .collect::<Vec<_>>();
    if requested.is_empty() {
        return;
    }
    cache.ensure_session_closes(client, &requested, feed).await;

    let open_ttl = Duration::from_secs(SNAPSHOT_OPEN_SECS);
    let closed_ttl = Duration::from_secs(SNAPSHOT_CLOSED_SECS);
    let stale = requested
        .iter()
        .filter(|symbol| {
            let ttl = if market_open || Market::from_symbol(symbol).is_crypto() {
                open_ttl
            } else {
                closed_ttl
            };
            cache.is_stale(symbol, ttl)
        })
        .cloned()
        .collect::<Vec<_>>();
    if stale.is_empty() {
        emit_cached_quotes(updates, cache, &requested, &HashMap::new()).await;
        return;
    }

    let wanted = stale
        .iter()
        .map(|s| Symbol::new(s.as_str()))
        .collect::<Vec<_>>();
    let mut fetched: HashMap<String, (Decimal, Option<Decimal>, Option<Decimal>)> = HashMap::new();
    let mut trade_times = HashMap::new();
    match client.snapshots(&wanted, feed).await {
        Ok(snapshots) => {
            for (symbol, snapshot) in snapshots {
                if let Some(price) = snapshot.price {
                    // Also a fallback when the session-close fetch is
                    // unavailable; equities only use it if no close was found.
                    let (last_close, prior_close) = (snapshot.prev_close, None);
                    if let Some(at) = snapshot.trade_at {
                        trade_times.insert(symbol.to_ascii_uppercase(), at);
                    }
                    fetched.insert(
                        symbol.to_ascii_uppercase(),
                        (price, last_close, prior_close),
                    );
                }
            }
        }
        Err(error) => {
            tracing::debug!(%error, "snapshot request failed; falling back to bars");
        }
    }

    let missing = wanted
        .iter()
        .filter(|symbol| !fetched.contains_key(symbol.as_str()))
        .cloned()
        .collect::<Vec<_>>();
    if !missing.is_empty() {
        let query = BarsQuery::recent(Timeframe::Day1, 2, feed);
        match client.bars_multi(&missing, &query).await {
            Ok(quotes) => {
                for (symbol, bars) in quotes {
                    if let Some((price, previous)) = quote_from_bars(&bars) {
                        let (last_close, prior_close) = (previous, None);
                        fetched.insert(
                            symbol.to_ascii_uppercase(),
                            (price, last_close, prior_close),
                        );
                    }
                }
            }
            Err(error) => tracing::debug!(%error, "watchlist bars fallback failed"),
        }
        // One bad symbol can reject a batch; retry only the leftovers so the
        // rest of the watchlist still gets a price.
        let remaining = missing
            .iter()
            .filter(|symbol| !fetched.contains_key(symbol.as_str()))
            .cloned()
            .collect::<Vec<_>>();
        for symbol in remaining {
            if let Ok(bars) = client.bars(&symbol, &query).await {
                if let Some((price, previous)) = quote_from_bars(&bars) {
                    let (last_close, prior_close) = (previous, None);
                    fetched.insert(
                        symbol.as_str().to_string(),
                        (price, last_close, prior_close),
                    );
                }
            }
        }
    }

    for (symbol, (price, last_close, prior_close)) in fetched {
        cache.insert(&symbol, price, last_close, prior_close);
    }
    emit_cached_quotes(updates, cache, &requested, &trade_times).await;
}

async fn emit_cached_quotes(
    updates: &Sender<Update>,
    cache: &QuoteCache,
    symbols: &[String],
    trade_times: &HashMap<String, DateTime<Utc>>,
) {
    for symbol in symbols {
        if let Some((price, _, _)) = cache.get(symbol) {
            let (last_close, prior_close, last_close_date) = cache.bases(symbol);
            let _ = updates
                .send(Update::WatchQuote {
                    source: crate::gui::state::MarketDataSource::Alpaca,
                    symbol: symbol.clone(),
                    price: Some(price),
                    extended: None,
                    trade_at: trade_times.get(symbol).copied(),
                    extended_trade_at: None,
                    last_close,
                    prior_close,
                    last_close_date,
                    direct_change: None,
                })
                .await;
        }
    }
}

/// Price and previous close from a daily series, used for crypto and as a
/// price-only fallback for equities.
pub(super) fn quote_from_bars(bars: &[Bar]) -> Option<(Decimal, Option<Decimal>)> {
    let price = bars.last()?.close;
    let previous = bars
        .len()
        .checked_sub(2)
        .map(|index| bars[index].close)
        .filter(|previous| !previous.is_zero());
    Some((price, previous))
}

pub(super) fn close_from_bars(bars: &[Bar], date: NaiveDate) -> Option<Decimal> {
    let cutoff = alpa_chart::regular_close(date)?;
    bars.iter()
        .rev()
        .find(|bar| bar.time < cutoff)
        .map(|bar| bar.close)
}

fn session_window(date: NaiveDate, early_close: bool) -> Option<(DateTime<Utc>, DateTime<Utc>)> {
    let (start_hour, start_minute, end_hour, end_minute) = if early_close {
        (12, 45, 13, 10)
    } else {
        (15, 45, 16, 1)
    };
    let start = New_York
        .with_ymd_and_hms(
            date.year(),
            date.month(),
            date.day(),
            start_hour,
            start_minute,
            0,
        )
        .single()?;
    let end = New_York
        .with_ymd_and_hms(
            date.year(),
            date.month(),
            date.day(),
            end_hour,
            end_minute,
            0,
        )
        .single()?;
    Some((start.with_timezone(&Utc), end.with_timezone(&Utc)))
}

pub(super) fn session_dates(now: DateTime<Utc>) -> Vec<NaiveDate> {
    let et = now.with_timezone(&New_York);
    let mut date = et.date_naive();
    // Today counts once its regular close has passed, which is 13:00 ET on an
    // early-close day rather than 16:00.
    let complete = alpa_chart::regular_close(date).is_some_and(|close| now >= close);
    if !complete {
        if let Some(previous) = date.pred_opt() {
            date = previous;
        }
    }
    let mut dates = Vec::with_capacity(8);
    while dates.len() < 8 {
        if alpa_chart::is_trading_day(date) {
            dates.push(date);
        }
        let Some(previous) = date.pred_opt() else {
            break;
        };
        date = previous;
    }
    dates
}

pub(super) async fn send_symbol_not_found(updates: &Sender<Update>, symbol: &str) {
    tracing::debug!(%symbol, "symbol not found");
    let _ = updates
        .send(Update::SymbolNotFound {
            symbol: symbol.to_string(),
            message: format!("Ticker {symbol} does not exist"),
        })
        .await;
}
