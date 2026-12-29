//! Local stock screener backed by Alpaca market data.
//!
//! A scan is bounded by design: the universe is the caller's symbols plus
//! Alpaca's most-active stocks, so it stays at a few HTTP requests instead of
//! walking the whole market. Technical fields come from daily bars through the
//! native indicator engine. Fundamentals such as market cap and P/E are not
//! in those bars; the caller may pass an optional symbol-keyed map to fill
//! them, but bar-derived values stay authoritative.

mod evaluate;

pub use evaluate::{
    apply_excess_returns, apply_query, build_universe, chartable_symbol, clean_symbols,
    merge_fundamentals, metrics, WindowReturns, MAX_LOCAL_UNIVERSE,
};

use alpa_client::{
    AlpacaClient, AssetCache, BarKey, BarsCache, BarsQuery, MostActive, MostActiveBy,
};
use alpa_domain::{Bar, Feed, FundamentalsMap, ScreenProvider, ScreenQuery, Symbol, Timeframe};
use chrono::{DateTime, Utc};
use std::{collections::HashMap, time::Duration};

pub const MOST_ACTIVE_TOP: u32 = 100;
pub const MOVER_TOP: u32 = 20;
pub const BAR_LIMIT: u32 = 260;
/// How long a cached daily series stays usable for a scan. Short enough that
/// the data tracks the market through the session, long enough that tweaking
/// a filter does not re-request the whole universe.
pub const CACHE_TTL: Duration = Duration::from_secs(10 * 60);
/// Benchmark for excess returns. Its bars are fetched alongside the universe
/// but it never becomes a row of its own.
pub const BENCHMARK_SYMBOL: &str = "SPY";
const SNAPSHOT_CHUNK: usize = 90;
const BAR_CHUNK: usize = 50;

#[derive(Debug, thiserror::Error)]
pub enum LocalError {
    #[error("{0}")]
    Client(#[from] alpa_client::Error),
    #[error("{0}")]
    Config(String),
}

/// A completed local scan plus universe metadata for the status line.
pub struct LocalScan {
    pub result: alpa_domain::ScreenResult,
    pub universe: usize,
    pub notice: Option<String>,
}

/// The symbols and most-active metadata a scan runs over.
#[derive(Clone, Debug, Default)]
pub struct LocalUniverse {
    pub symbols: Vec<String>,
    pub most_active: Vec<MostActive>,
    pub notice: Option<String>,
}

/// Fetch Alpaca's movers and most-active lists and build the scan universe.
///
/// Fundamentals providers need this before scanning so they can fill every
/// row a fundamental filter might keep, not just the caller's symbols.
pub async fn build_local_universe(
    client: &AlpacaClient,
    base_symbols: &[String],
) -> Result<LocalUniverse, LocalError> {
    let (most_active, movers) = tokio::join!(
        client.most_actives(MostActiveBy::Volume, MOST_ACTIVE_TOP),
        client.movers(MOVER_TOP),
    );
    let mut notices = Vec::new();
    let most_active = match most_active {
        Ok(items) => items,
        Err(error) => {
            notices.push(format!("most actives unavailable: {error}"));
            Vec::new()
        }
    };
    let movers = match movers {
        Ok(movers) => movers.symbols().map(str::to_string).collect::<Vec<_>>(),
        Err(error) => {
            notices.push(format!("movers unavailable: {error}"));
            Vec::new()
        }
    };
    let notice = if notices.is_empty() {
        None
    } else {
        Some(notices.join("; "))
    };

    let base = clean_symbols(base_symbols, MAX_LOCAL_UNIVERSE);
    let symbols = build_universe(&base, &movers, &most_active, MAX_LOCAL_UNIVERSE);
    if symbols.is_empty() {
        return Err(LocalError::Config(
            "no symbols to scan; add a watchlist or pass --symbols".to_string(),
        ));
    }
    Ok(LocalUniverse {
        symbols,
        most_active,
        notice,
    })
}

/// Scan the caller's symbols plus Alpaca's movers and most-active stocks.
///
/// `fundamentals` is optional: an empty map means no fundamentals source,
/// which keeps the scan identical to a scan without one. When a map is
/// supplied it only fills name, market cap, P/E, dividend yield, and sector.
///
/// `cache` is also optional. When supplied, fresh daily series are reused and
/// only the misses go to the network, so repeated scans cost far fewer
/// requests. Fetched series are written back, making the next scan cheaper.
pub async fn scan(
    client: &AlpacaClient,
    query: &ScreenQuery,
    base_symbols: &[String],
    feed: Feed,
    fundamentals: &FundamentalsMap,
    cache: Option<&BarsCache>,
) -> Result<LocalScan, LocalError> {
    let universe = build_local_universe(client, base_symbols).await?;
    scan_universe(
        client,
        query,
        &universe,
        feed,
        fundamentals,
        !fundamentals.is_empty(),
        cache,
    )
    .await
}

/// Fill fundamental fields on rows a scan already returned.
///
/// This supports the page-first path: the scan runs without fundamentals so
/// the caller can fetch only the symbols that will be displayed. Bar-derived
/// fields are never replaced, matching the pre-scan merge.
pub fn merge_scan_fundamentals(
    result: &mut alpa_domain::ScreenResult,
    fundamentals: &FundamentalsMap,
) {
    for row in &mut result.rows {
        merge_fundamentals(row, fundamentals.get(&row.symbol));
    }
}

/// Scan a universe that was already built, optionally enriched with
/// fundamentals for its symbols.
pub async fn scan_universe(
    client: &dyn alpa_client::MarketData,
    query: &ScreenQuery,
    universe: &LocalUniverse,
    feed: Feed,
    fundamentals: &FundamentalsMap,
    fundamentals_available: bool,
    cache: Option<&BarsCache>,
) -> Result<LocalScan, LocalError> {
    query
        .validate_for_with(ScreenProvider::Local, fundamentals_available)
        .map_err(LocalError::Config)?;

    let most_active = &universe.most_active;
    let notice = universe.notice.clone();
    let universe = &universe.symbols;
    let mut fetch_symbols = universe.clone();
    if !fetch_symbols
        .iter()
        .any(|symbol| symbol == BENCHMARK_SYMBOL)
    {
        fetch_symbols.push(BENCHMARK_SYMBOL.to_string());
    }
    let symbols = fetch_symbols
        .iter()
        .map(|symbol| Symbol::from(symbol.as_str()))
        .collect::<Vec<_>>();

    let mut quotes = HashMap::new();
    for chunk in symbols.chunks(SNAPSHOT_CHUNK) {
        match client.snapshots(chunk, feed).await {
            Ok(batch) => quotes.extend(batch),
            Err(error) => tracing::debug!(%error, "screener snapshot batch failed"),
        }
    }

    let bars_query = BarsQuery::recent(Timeframe::Day1, BAR_LIMIT, feed);
    let (mut series, missing) = cached_series(cache, &symbols, &bars_query, CACHE_TTL, Utc::now());
    let mut failed = Vec::new();
    for chunk in missing.chunks(BAR_CHUNK) {
        match client.bars_multi(chunk, &bars_query).await {
            Ok(batch) => {
                store_bars(cache, &bars_query, &batch);
                series.extend(batch);
            }
            Err(error) => {
                // Remember the chunk so a rate-limited batch is retried once
                // the rest of the scan has had time to breathe.
                tracing::debug!(%error, "screener bars batch failed");
                failed.push(chunk.to_vec());
            }
        }
    }
    for chunk in failed {
        match client.bars_multi(&chunk, &bars_query).await {
            Ok(batch) => {
                store_bars(cache, &bars_query, &batch);
                series.extend(batch);
            }
            Err(error) => tracing::debug!(%error, "screener bars batch retry failed"),
        }
    }

    let benchmark = series
        .get(BENCHMARK_SYMBOL)
        .map(|bars| WindowReturns::from_bars(bars))
        .unwrap_or_default();

    let names = asset_names();
    let active_volume = most_active
        .iter()
        .map(|item| (item.symbol.clone(), item.volume))
        .collect::<HashMap<_, _>>();

    let mut rows = Vec::new();
    for symbol in universe {
        let Some(bars) = series.get(symbol.as_str()) else {
            continue;
        };
        if let Some(mut row) = metrics(
            symbol,
            bars,
            quotes.get(symbol),
            active_volume.get(symbol).copied(),
        ) {
            if let Some(name) = names.get(symbol) {
                row.name = name.clone();
            }
            merge_fundamentals(&mut row, fundamentals.get(symbol.as_str()));
            apply_excess_returns(&mut row, &benchmark);
            rows.push(row);
        }
    }

    Ok(LocalScan {
        result: apply_query(query, rows),
        universe: universe.len(),
        notice,
    })
}

/// Reuse fresh daily series from the on-disk cache and report the symbols
/// that still need a network fetch.
///
/// A cached series is only reused when it was written within `ttl` and holds
/// at least as many bars as the scan asked for. The bar-count check matters:
/// the chart may have cached a shorter request, and reusing it would silently
/// blank the longer windows (notably 1Y%).
fn cached_series(
    cache: Option<&BarsCache>,
    symbols: &[Symbol],
    query: &BarsQuery,
    ttl: Duration,
    now: DateTime<Utc>,
) -> (HashMap<String, Vec<Bar>>, Vec<Symbol>) {
    let Some(cache) = cache else {
        return (HashMap::new(), symbols.to_vec());
    };
    let ttl_secs = ttl.as_secs() as i64;
    let needed = query.limit as usize;
    let mut hits = HashMap::new();
    let mut misses = Vec::new();
    for symbol in symbols {
        let key = BarKey::new(
            symbol.as_str(),
            query.timeframe,
            query.feed,
            query.adjustment,
        );
        match cache.load(&key) {
            Some(cached)
                if cached.bars.len() >= needed
                    && now.signed_duration_since(cached.fetched_at).num_seconds() <= ttl_secs =>
            {
                // The chart caches as much history as it loaded. Only the
                // requested window belongs to this scan: keeping the older
                // bars would turn the 52-week extremes into all-time ones.
                let start = cached.bars.len() - needed;
                hits.insert(symbol.as_str().to_string(), cached.bars[start..].to_vec());
            }
            _ => misses.push(symbol.clone()),
        }
    }
    (hits, misses)
}

/// Write fetched series to the cache, best-effort.
fn store_bars(cache: Option<&BarsCache>, query: &BarsQuery, batch: &HashMap<String, Vec<Bar>>) {
    let Some(cache) = cache else {
        return;
    };
    let fetched_at = Utc::now();
    for (symbol, bars) in batch {
        let key = BarKey::new(
            symbol.as_str(),
            query.timeframe,
            query.feed,
            query.adjustment,
        );
        if let Err(error) = cache.save(&key, bars, fetched_at) {
            tracing::debug!(%error, "screener bars cache write failed");
        }
    }
}

#[cfg(test)]
mod tests;

fn asset_names() -> HashMap<String, String> {
    AssetCache::discover()
        .load()
        .map(|cached| {
            cached
                .assets
                .into_iter()
                .map(|asset| (asset.symbol.to_ascii_uppercase(), asset.name))
                .collect()
        })
        .unwrap_or_default()
}
