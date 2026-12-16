//! Source-aware market-data refresh helpers.
//!
//! Account, positions, orders, equity, and the Alpaca stream remain Alpaca
//! concerns. This module only switches chart bars and watchlist quotes.

use super::bars::{merge_rest_bars, refresh};
use super::quotes::{refresh_quotes as refresh_alpaca_quotes, send_symbol_not_found, QuoteCache};
use super::streams::StreamSet;
use super::tv::TvMarket;
use super::types::{CachedSeries, RefreshTarget, Step, Update};
use crate::gui::history::MAX_LOADED_BARS;
use crate::gui::state::MarketDataSource;
use alpa_client::{AlpacaClient, BarsCache};
use alpa_domain::{Feed, Timeframe};
use alpa_tradingview::TvError;
use async_channel::Sender;
use std::collections::HashMap;
use std::time::Instant;

pub(super) struct MarketRefresh<'a> {
    pub source: MarketDataSource,
    pub tv: &'a mut TvMarket,
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn refresh_bars(
    market: &mut MarketRefresh<'_>,
    client: &AlpacaClient,
    updates: &Sender<Update>,
    target: RefreshTarget<'_>,
    cache: &mut HashMap<(String, Timeframe, Feed), CachedSeries>,
    full: bool,
    disk_cache: &BarsCache,
    symbol_ok: &mut bool,
    invalid: &mut HashMap<String, Instant>,
) -> Step {
    if market.source == MarketDataSource::Alpaca {
        if target.symbol.contains(':') {
            *symbol_ok = false;
            let _ = updates
                .send(crate::gui::engine::Update::SymbolNotFound {
                    symbol: target.symbol.to_string(),
                    message: format!("{} needs the TradingView market-data source", target.symbol),
                })
                .await;
            return Step::Continue;
        }
        return refresh(
            client, updates, target, cache, full, disk_cache, symbol_ok, invalid,
        )
        .await;
    }
    fetch_tv_bars(market.tv, updates, target, cache, symbol_ok, invalid).await
}

async fn fetch_tv_bars(
    tv: &mut TvMarket,
    updates: &Sender<Update>,
    target: RefreshTarget<'_>,
    cache: &mut HashMap<(String, Timeframe, Feed), CachedSeries>,
    symbol_ok: &mut bool,
    invalid: &mut HashMap<String, Instant>,
) -> Step {
    let symbol = target.symbol;
    let timeframe = target.timeframe;
    let key = (symbol.to_string(), timeframe, target.feed);
    let limit = match timeframe {
        Timeframe::Day1 | Timeframe::Week1 | Timeframe::Month1 => 260,
        _ => 300,
    };
    match tv.bars(symbol, timeframe, limit).await {
        Ok(bars) => {
            *symbol_ok = true;
            invalid.remove(symbol);
            // Keep bars added by a viewport backfill; the periodic fetch only
            // refreshes the newest window.
            let mut merged = cache
                .get(&key)
                .map(|series| series.bars.clone())
                .unwrap_or_default();
            merge_rest_bars(&mut merged, bars, MAX_LOADED_BARS);
            cache.insert(
                key,
                CachedSeries {
                    bars: merged.clone(),
                    updated_at: Instant::now(),
                    full_at: Instant::now(),
                    disk_saved_at: Instant::now(),
                },
            );
            let _ = updates
                .send(Update::Bars {
                    symbol: symbol.to_string(),
                    timeframe,
                    bars: merged,
                    at: chrono::Utc::now(),
                    cached: false,
                })
                .await;
        }
        Err(TvError::Symbol(_)) => {
            *symbol_ok = false;
            invalid.insert(symbol.to_string(), Instant::now());
            send_symbol_not_found(updates, symbol).await;
        }
        Err(error) => {
            let _ = updates
                .send(Update::Error(format!("{symbol} bars: {error}")))
                .await;
        }
    }
    Step::Continue
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn refresh_quotes(
    market: &mut MarketRefresh<'_>,
    client: &AlpacaClient,
    updates: &Sender<Update>,
    quotes: &mut QuoteCache,
    symbols: &[String],
    feed: Feed,
    market_open: bool,
    invalid: &HashMap<String, Instant>,
) {
    if market.source == MarketDataSource::Alpaca {
        refresh_alpaca_quotes(client, updates, quotes, symbols, feed, market_open, invalid).await;
        return;
    }
    match market.tv.quotes(symbols).await {
        Ok(quotes) => {
            for quote in quotes {
                tracing::debug!(
                    symbol = %quote.requested,
                    mode = ?quote.update_mode,
                    "TradingView quote"
                );
                let _ = updates
                    .send(Update::WatchQuote {
                        symbol: quote.requested,
                        price: Some(quote.last),
                        extended: quote.extended,
                        last_close: quote.regular_close,
                        prior_close: quote.previous_close,
                        last_close_date: None,
                        direct_change: quote.change_percent,
                    })
                    .await;
            }
        }
        Err(error) => {
            tracing::debug!(%error, "TradingView quote refresh failed");
        }
    }
}

/// The Alpaca stream still provides positions, but never selected/watchlist
/// market data while TradingView is the chart source.
#[allow(clippy::too_many_arguments)]
pub(super) fn restart_streams(
    streams: &mut StreamSet,
    client: &AlpacaClient,
    source: MarketDataSource,
    symbol: &str,
    symbol_ok: bool,
    watchlist: &[String],
    positions: &[String],
    feed: Feed,
    updates: &Sender<Update>,
) {
    if !client.auth().can_stream() {
        return;
    }
    if source == MarketDataSource::TradingView {
        streams.restart(client.auth(), "", false, &[], positions, feed, updates);
    } else {
        streams.restart(
            client.auth(),
            symbol,
            symbol_ok,
            watchlist,
            positions,
            feed,
            updates,
        );
    }
}
