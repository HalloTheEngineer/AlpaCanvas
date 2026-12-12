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

use alpa_client::{AlpacaClient, AssetCache, BarsQuery, MostActiveBy};
use alpa_domain::{Feed, FundamentalsMap, ScreenProvider, ScreenQuery, Timeframe};
use std::collections::HashMap;

pub const MOST_ACTIVE_TOP: u32 = 100;
pub const MOVER_TOP: u32 = 20;
pub const BAR_LIMIT: u32 = 260;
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

/// Scan the caller's symbols plus Alpaca's movers and most-active stocks.
///
/// `fundamentals` is optional: an empty map means no fundamentals source,
/// which keeps the scan identical to a scan without one. When a map is
/// supplied it only fills name, market cap, P/E, dividend yield, and sector.
pub async fn scan(
    client: &AlpacaClient,
    query: &ScreenQuery,
    base_symbols: &[String],
    feed: Feed,
    fundamentals: &FundamentalsMap,
) -> Result<LocalScan, LocalError> {
    query
        .validate_for_with(ScreenProvider::Local, !fundamentals.is_empty())
        .map_err(LocalError::Config)?;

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
    let universe = build_universe(&base, &movers, &most_active, MAX_LOCAL_UNIVERSE);
    if universe.is_empty() {
        return Err(LocalError::Config(
            "no symbols to scan; add a watchlist or pass --symbols".to_string(),
        ));
    }

    let mut fetch_symbols = universe.clone();
    if !fetch_symbols
        .iter()
        .any(|symbol| symbol == BENCHMARK_SYMBOL)
    {
        fetch_symbols.push(BENCHMARK_SYMBOL.to_string());
    }
    let symbols = fetch_symbols
        .iter()
        .map(|symbol| alpa_domain::Symbol::from(symbol.as_str()))
        .collect::<Vec<_>>();

    let mut quotes = HashMap::new();
    for chunk in symbols.chunks(SNAPSHOT_CHUNK) {
        match client.snapshots(chunk, feed).await {
            Ok(batch) => quotes.extend(batch),
            Err(error) => tracing::debug!(%error, "screener snapshot batch failed"),
        }
    }

    let bars_query = BarsQuery::recent(Timeframe::Day1, BAR_LIMIT, feed);
    let mut series = HashMap::new();
    let mut failed = Vec::new();
    for chunk in symbols.chunks(BAR_CHUNK) {
        match client.bars_multi(chunk, &bars_query).await {
            Ok(batch) => series.extend(batch),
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
            Ok(batch) => series.extend(batch),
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
    for symbol in &universe {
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
