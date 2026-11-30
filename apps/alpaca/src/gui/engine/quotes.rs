//! Watchlist quote snapshots and cached fallback prices.

use super::types::{Update, SNAPSHOT_CLOSED_SECS, SNAPSHOT_OPEN_SECS};
use alpa_client::{AlpacaClient, BarsQuery};
use alpa_domain::{Bar, Feed, Market, Symbol, Timeframe};
use async_channel::Sender;
use rust_decimal::Decimal;
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

struct CachedQuote {
    price: Decimal,
    change_pct: Option<Decimal>,
    at: Instant,
}

#[derive(Default)]
pub(super) struct QuoteCache {
    quotes: HashMap<String, CachedQuote>,
}

impl QuoteCache {
    pub(super) fn is_stale(&self, symbol: &str, ttl: Duration) -> bool {
        self.quotes
            .get(symbol)
            .is_none_or(|quote| quote.at.elapsed() >= ttl)
    }

    pub(super) fn get(&self, symbol: &str) -> Option<(Decimal, Option<Decimal>)> {
        self.quotes
            .get(symbol)
            .map(|quote| (quote.price, quote.change_pct))
    }

    pub(super) fn insert(&mut self, symbol: &str, price: Decimal, change_pct: Option<Decimal>) {
        self.quotes.insert(
            symbol.to_string(),
            CachedQuote {
                price,
                change_pct,
                at: Instant::now(),
            },
        );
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
        .filter(|symbol| !invalid.contains_key(*symbol))
        .cloned()
        .collect::<Vec<_>>();
    if requested.is_empty() {
        return;
    }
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
        emit_cached_quotes(updates, cache, &requested).await;
        return;
    }

    let wanted = stale.iter().map(Symbol::new).collect::<Vec<_>>();
    let mut fetched: HashMap<String, (Decimal, Option<Decimal>)> = HashMap::new();
    match client.snapshots(&wanted, feed).await {
        Ok(snapshots) => {
            for (symbol, snapshot) in snapshots {
                if let Some(price) = snapshot.price {
                    let change_pct = snapshot
                        .prev_close
                        .filter(|previous| !previous.is_zero())
                        .map(|previous| (price - previous) / previous * Decimal::from(100));
                    fetched.insert(symbol.to_ascii_uppercase(), (price, change_pct));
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
                    if let Some((price, change_pct)) = quote_from_bars(&bars) {
                        fetched.insert(symbol.to_ascii_uppercase(), (price, change_pct));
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
                if let Some((price, change_pct)) = quote_from_bars(&bars) {
                    fetched.insert(symbol.as_str().to_string(), (price, change_pct));
                }
            }
        }
    }

    for (symbol, (price, change_pct)) in fetched {
        cache.insert(&symbol, price, change_pct);
    }
    emit_cached_quotes(updates, cache, &requested).await;
}

async fn emit_cached_quotes(updates: &Sender<Update>, cache: &QuoteCache, symbols: &[String]) {
    for symbol in symbols {
        if let Some((price, change_pct)) = cache.get(symbol) {
            let _ = updates
                .send(Update::WatchQuote {
                    symbol: symbol.clone(),
                    price: Some(price),
                    change_pct,
                })
                .await;
        }
    }
}

pub(super) fn quote_from_bars(bars: &[Bar]) -> Option<(Decimal, Option<Decimal>)> {
    let price = bars.last()?.close;
    let change_pct = if bars.len() >= 2 {
        let previous = bars[bars.len() - 2].close;
        if previous.is_zero() {
            None
        } else {
            Some((price - previous) / previous * Decimal::from(100))
        }
    } else {
        None
    };
    Some((price, change_pct))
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
