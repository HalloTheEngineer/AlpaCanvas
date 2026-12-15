//! Viewport-driven history backfill for both market-data sources.

use super::bars::merge_rest_bars;
use super::market::MarketRefresh;
use super::types::{CachedSeries, Update};
use crate::gui::history::MAX_LOADED_BARS;
use crate::gui::state::MarketDataSource;
use alpa_client::{AlpacaClient, BarKey, BarsCache, BarsQuery};
use alpa_domain::{Adjustment, Feed, Symbol, Timeframe};
use async_channel::Sender;
use chrono::{DateTime, Utc};
use std::collections::HashMap;
use std::time::Instant;

/// Fetch one page of bars older than `before` and merge it into the cache.
///
/// The GUI marks the series as loading before sending the command, so exactly
/// one request is in flight per symbol and timeframe. Failures only clear the
/// flag; a background backfill never replaces the chart with an error.
#[allow(clippy::too_many_arguments)]
pub(super) async fn load_older(
    market: &mut MarketRefresh<'_>,
    client: &AlpacaClient,
    updates: &Sender<Update>,
    cache: &mut HashMap<(String, Timeframe, Feed), CachedSeries>,
    disk_cache: &BarsCache,
    symbol: &str,
    timeframe: Timeframe,
    feed: Feed,
    before: DateTime<Utc>,
    count: u32,
) {
    let key = (symbol.to_string(), timeframe, feed);
    let Some(previous) = cache.get(&key).map(|series| series.bars.len()) else {
        send_failed(updates, symbol, timeframe).await;
        return;
    };

    let (fetched, exhausted) = if market.source == MarketDataSource::Alpaca {
        let query = BarsQuery::before(timeframe, count, feed, before);
        match client.bars(&Symbol::new(symbol), &query).await {
            Ok(bars) => {
                let exhausted = bars.is_empty();
                (bars, exhausted)
            }
            Err(error) => {
                tracing::debug!(%error, %symbol, "older bars fetch failed");
                send_failed(updates, symbol, timeframe).await;
                return;
            }
        }
    } else {
        let target = (previous + count as usize).min(MAX_LOADED_BARS);
        match market.tv.bars(symbol, timeframe, target as u32).await {
            Ok(bars) => {
                let exhausted = bars.len() <= previous;
                (bars, exhausted)
            }
            Err(error) => {
                tracing::debug!(%error, %symbol, "older TradingView bars failed");
                send_failed(updates, symbol, timeframe).await;
                return;
            }
        }
    };

    let Some(series) = cache.get_mut(&key) else {
        send_failed(updates, symbol, timeframe).await;
        return;
    };
    tracing::debug!(
        %symbol,
        fetched = fetched.len(),
        previous,
        "history: page fetched"
    );
    merge_rest_bars(&mut series.bars, fetched, MAX_LOADED_BARS);
    // A page that only replaces existing bars means the provider has no older
    // history left; stop retrying on every pan.
    let exhausted = exhausted || series.bars.len() == previous;
    series.disk_saved_at = Instant::now();
    let bars = series.bars.clone();

    let bar_key = BarKey::new(symbol, timeframe, feed, Adjustment::All);
    if let Err(error) = disk_cache.save(&bar_key, &bars, Utc::now()) {
        tracing::debug!(%error, %symbol, "bars cache write failed");
    }
    let _ = updates
        .send(Update::BarsOlder {
            symbol: symbol.to_string(),
            timeframe,
            bars,
            exhausted,
        })
        .await;
}

async fn send_failed(updates: &Sender<Update>, symbol: &str, timeframe: Timeframe) {
    let _ = updates
        .send(Update::BarsOlderFailed {
            symbol: symbol.to_string(),
            timeframe,
        })
        .await;
}
