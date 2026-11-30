//! Background data engine for the desktop shell.
//!
//! Runs a tokio runtime on its own thread, owns the Alpaca client, and pushes
//! immutable updates to the GTK main thread over an async channel.

use alpa_client::{
    AlpacaClient, AssetCache, Auth, BarKey, BarsCache, BarsQuery, CachedEquity, EquityCache,
    EquityScope, Error, MarketStream, MarketSubscriptions, ResolveOptions, StreamEvent,
};
use alpa_domain::{
    Account, Adjustment, Asset, Bar, BenchmarkSeries, Clock, EquityPoint, EquityRange, Feed,
    IntradayReporting, Market, Order, OrderStatusFilter, PortfolioHistory, Position, Symbol,
    Timeframe,
};
use async_channel::{Receiver, Sender};
use chrono::{DateTime, TimeDelta, Utc};
use rust_decimal::Decimal;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

pub const DEFAULT_SYMBOL: &str = "SPY";
pub const DEFAULT_TIMEFRAME: Timeframe = Timeframe::Day1;

const BASE_TICK_SECS: u64 = 1;
const REFRESH_CLOSED_SECS: u64 = 120;
const FULL_BARS_SECS: u64 = 300;
const FULL_BARS_CLOSED_SECS: u64 = 900;
const DISK_SAVE_SECS: u64 = 60;
const SNAPSHOT_OPEN_SECS: u64 = 5;
const SNAPSHOT_CLOSED_SECS: u64 = 30;
const INVALID_SYMBOL_SECS: u64 = 300;

#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub account: Option<Account>,
    pub positions: Vec<Position>,
    pub orders: Vec<Order>,
    pub clock: Option<Clock>,
}

#[derive(Debug, Clone)]
pub enum Update {
    Session {
        mode: String,
        source: String,
        live: bool,
        warnings: Vec<String>,
    },
    Loading {
        symbol: String,
        timeframe: Timeframe,
    },
    Assets(Vec<Asset>),
    Bars {
        symbol: String,
        timeframe: Timeframe,
        bars: Vec<Bar>,
        at: DateTime<Utc>,
        cached: bool,
    },
    Snapshot(Box<Snapshot>),
    Trade {
        symbol: String,
        price: Decimal,
        time: DateTime<Utc>,
    },
    LiveBar {
        symbol: String,
        bar: Bar,
    },
    WatchQuote {
        symbol: String,
        price: Option<Decimal>,
        change_pct: Option<Decimal>,
    },
    WatchPrice {
        symbol: String,
        price: Decimal,
    },
    Settings {
        feed: Feed,
    },
    EquityLoading {
        range: EquityRange,
    },
    Equity {
        range: EquityRange,
        history: PortfolioHistory,
        cached: bool,
    },
    EquityError {
        range: EquityRange,
        message: String,
    },
    BenchmarkLoading {
        range: EquityRange,
    },
    Benchmark {
        range: EquityRange,
        series: BenchmarkSeries,
    },
    BenchmarkError {
        range: EquityRange,
        message: String,
    },
    SymbolNotFound {
        symbol: String,
        message: String,
    },
    StreamStatus {
        market: Market,
        state: StreamState,
    },
    Error(String),
    AuthError {
        message: String,
        hint: Option<String>,
    },
}

#[derive(Debug, Clone)]
pub enum Command {
    Select {
        symbol: String,
        timeframe: Timeframe,
    },
    Refresh,
    SetWatchlist {
        symbols: Vec<String>,
    },
    RefreshQuotes,
    SetActive(bool),
    SetSettings {
        feed: Feed,
        refresh_secs: u64,
        account_refresh_secs: u64,
        quote_refresh_secs: u64,
    },
    SetEquityView {
        visible: bool,
        range: EquityRange,
        reporting: IntradayReporting,
        benchmark: bool,
    },
    Retry,
    Reauthenticate,
    Stop,
}

#[derive(Debug, Clone)]
pub enum StreamState {
    Connecting,
    Live,
    RestOnly,
    Reconnecting { attempt: u32, delay_ms: u64 },
    Offline(String),
}

enum Outcome {
    Retry,
    Stop,
}

#[derive(PartialEq, Eq)]
enum Step {
    Continue,
    Retry,
}

#[derive(Clone, Copy)]
struct RefreshTarget<'a> {
    symbol: &'a str,
    timeframe: Timeframe,
    feed: Feed,
}

struct CachedSeries {
    bars: Vec<Bar>,
    updated_at: Instant,
    full_at: Instant,
    disk_saved_at: Instant,
}

struct CachedBenchmark {
    series: BenchmarkSeries,
    fetched_at: DateTime<Utc>,
}

#[derive(Clone, Copy)]
struct CachedQuote {
    price: Decimal,
    change_pct: Option<Decimal>,
    at: Instant,
}

#[derive(Default)]
struct QuoteCache {
    quotes: HashMap<String, CachedQuote>,
}

impl QuoteCache {
    fn is_stale(&self, symbol: &str, ttl: Duration) -> bool {
        self.quotes
            .get(symbol)
            .is_none_or(|quote| quote.at.elapsed() >= ttl)
    }

    fn get(&self, symbol: &str) -> Option<(Decimal, Option<Decimal>)> {
        self.quotes
            .get(symbol)
            .map(|quote| (quote.price, quote.change_pct))
    }

    fn insert(&mut self, symbol: &str, price: Decimal, change_pct: Option<Decimal>) {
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
pub fn spawn(
    options: ResolveOptions,
    initial_symbol: String,
    initial_timeframe: Timeframe,
    initial_feed: Feed,
    initial_refresh_secs: u64,
    initial_account_refresh_secs: u64,
    initial_quote_refresh_secs: u64,
) -> (Receiver<Update>, Sender<Command>) {
    let (update_tx, update_rx) = async_channel::unbounded();
    let (command_tx, command_rx) = async_channel::unbounded();

    std::thread::Builder::new()
        .name("alpa-engine".into())
        .spawn(move || {
            let runtime = match tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(error) => {
                    let _ = update_tx.send_blocking(Update::Error(format!(
                        "could not start the async runtime: {error}"
                    )));
                    return;
                }
            };
            runtime.block_on(run(
                options,
                update_tx,
                command_rx,
                initial_symbol,
                initial_timeframe,
                initial_feed,
                initial_refresh_secs,
                initial_account_refresh_secs,
                initial_quote_refresh_secs,
            ));
        })
        .expect("failed to spawn the engine thread");

    (update_rx, command_tx)
}

#[allow(clippy::too_many_arguments)]
async fn run(
    options: ResolveOptions,
    updates: Sender<Update>,
    commands: Receiver<Command>,
    initial_symbol: String,
    initial_timeframe: Timeframe,
    initial_feed: Feed,
    initial_refresh_secs: u64,
    initial_account_refresh_secs: u64,
    initial_quote_refresh_secs: u64,
) {
    let mut watchlist: Vec<String> = Vec::new();
    let asset_cache = AssetCache::discover();
    if let Some(cached) = asset_cache.load() {
        let _ = updates.send(Update::Assets(cached.assets)).await;
    }
    'session: loop {
        let auth = match Auth::resolve(&options) {
            Ok(auth) => auth,
            Err(error) => {
                send_auth(&updates, &error).await;
                if !wait_for_retry(&commands).await {
                    return;
                }
                continue 'session;
            }
        };

        let mut warnings = auth.warnings.clone();
        if !auth.can_stream() {
            warnings
                .push("OAuth profiles use REST polling; add API keys for live trades.".to_string());
        }
        let _ = updates
            .send(Update::Session {
                mode: auth.mode_label().to_string(),
                source: auth.describe_source_short(),
                live: auth.live,
                warnings,
            })
            .await;

        let client = match AlpacaClient::new(auth) {
            Ok(client) => client,
            Err(error) => {
                let _ = updates
                    .send(Update::Error(format!(
                        "could not build the HTTP client: {error}"
                    )))
                    .await;
                if !wait_for_retry(&commands).await {
                    return;
                }
                continue 'session;
            }
        };

        match session(
            &client,
            &updates,
            &commands,
            &mut watchlist,
            initial_symbol.clone(),
            initial_timeframe,
            initial_feed,
            initial_refresh_secs,
            initial_account_refresh_secs,
            initial_quote_refresh_secs,
        )
        .await
        {
            Outcome::Retry => continue 'session,
            Outcome::Stop => return,
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn session(
    client: &AlpacaClient,
    updates: &Sender<Update>,
    commands: &Receiver<Command>,
    watchlist: &mut Vec<String>,
    initial_symbol: String,
    initial_timeframe: Timeframe,
    initial_feed: Feed,
    initial_refresh_secs: u64,
    initial_account_refresh_secs: u64,
    initial_quote_refresh_secs: u64,
) -> Outcome {
    let mut symbol = initial_symbol;
    let mut timeframe = initial_timeframe;
    let mut feed = initial_feed;
    let mut refresh_secs = initial_refresh_secs;
    let mut account_refresh_secs = initial_account_refresh_secs;
    let mut quote_refresh_secs = initial_quote_refresh_secs;
    let mut cache: HashMap<(String, Timeframe, Feed), CachedSeries> = HashMap::new();
    let disk_cache = BarsCache::discover();
    let mut quotes = QuoteCache::default();
    let mut invalid_symbols: HashMap<String, Instant> = HashMap::new();
    let mut symbol_ok = true;
    let mut streams = StreamSet::default();
    let mut snapshot = Snapshot::default();
    let mut position_symbols: Vec<String> = Vec::new();
    let mut market_open = true;
    let mut active = true;
    let mut equity_range = EquityRange::default();
    let mut equity_reporting = IntradayReporting::MarketHours;
    let mut equity_visible = false;
    let mut account_id: Option<String> = None;
    let equity_cache = EquityCache::discover();
    let mut equity_memory: HashMap<(EquityRange, IntradayReporting), CachedEquity> = HashMap::new();
    let mut benchmark_visible = false;
    let mut benchmark_memory: HashMap<(EquityRange, IntradayReporting), CachedBenchmark> =
        HashMap::new();

    let asset_cache = AssetCache::discover();
    let known_assets: Option<HashSet<String>> = asset_cache
        .load()
        .filter(|cached| {
            Utc::now().signed_duration_since(cached.fetched_at) <= TimeDelta::hours(24)
        })
        .filter(|cached| {
            cached
                .assets
                .iter()
                .any(|asset| asset.asset_class == "crypto")
        })
        .map(|cached| {
            cached
                .assets
                .into_iter()
                .filter(|asset| asset.tradable || asset.asset_class == "crypto")
                .map(|asset| asset.symbol.to_ascii_uppercase())
                .collect::<HashSet<_>>()
        })
        .filter(|symbols| !symbols.is_empty());
    {
        let stale = asset_cache
            .load()
            .map(|cached| {
                Utc::now().signed_duration_since(cached.fetched_at) > TimeDelta::hours(24)
            })
            .unwrap_or(true);
        if stale {
            let auth = client.auth().clone();
            let updates = updates.clone();
            tokio::spawn(async move {
                let Ok(worker) = AlpacaClient::new(auth) else {
                    return;
                };
                match worker.assets().await {
                    Ok(assets) if !assets.is_empty() => {
                        let cache = AssetCache::discover();
                        if let Err(error) = cache.save(&assets, Utc::now()) {
                            tracing::debug!(%error, "asset cache write failed");
                        }
                        let _ = updates.send(Update::Assets(assets)).await;
                    }
                    Ok(_) => {}
                    Err(error) => tracing::debug!(%error, "asset refresh failed"),
                }
            });
        }
    }

    let _ = updates
        .send(Update::Loading {
            symbol: symbol.clone(),
            timeframe,
        })
        .await;

    if known_assets
        .as_ref()
        .is_some_and(|symbols| !symbols.contains(&symbol))
    {
        symbol_ok = false;
        invalid_symbols.insert(symbol.clone(), Instant::now());
    }

    let mut initial_full = true;
    let initial_key = BarKey::new(&symbol, timeframe, feed, Adjustment::All);
    if !symbol_ok {
        // The asset list says this ticker does not exist; skip cached bars.
    } else if let Some((series, fetched_at, fresh)) =
        load_disk_series(&disk_cache, &initial_key, true)
    {
        let bars = series.bars.clone();
        cache.insert((symbol.clone(), timeframe, feed), series);
        let _ = updates
            .send(Update::Bars {
                symbol: symbol.clone(),
                timeframe,
                bars,
                at: fetched_at,
                cached: true,
            })
            .await;
        initial_full = !fresh;
    }

    if refresh(
        client,
        updates,
        RefreshTarget {
            symbol: &symbol,
            timeframe,
            feed,
        },
        &mut cache,
        initial_full,
        &disk_cache,
        &mut symbol_ok,
        &mut invalid_symbols,
    )
    .await
        == Step::Retry
    {
        return Outcome::Retry;
    }
    if refresh_account(
        client,
        updates,
        &mut snapshot,
        &mut account_id,
        &mut market_open,
        &mut position_symbols,
    )
    .await
        == Step::Retry
    {
        return Outcome::Retry;
    }
    let mut last_refresh = Instant::now();
    let mut last_account = Instant::now();
    let mut last_quotes = Instant::now();
    let mut last_equity = Instant::now();
    let mut last_benchmark = Instant::now();
    if !watchlist.is_empty() {
        refresh_quotes(
            client,
            updates,
            &mut quotes,
            watchlist.as_slice(),
            feed,
            market_open,
            &invalid_symbols,
        )
        .await;
        last_quotes = Instant::now();
    }

    if client.auth().can_stream() {
        streams.restart(
            client.auth(),
            &symbol,
            symbol_ok,
            watchlist.as_slice(),
            &position_symbols,
            feed,
            updates,
        );
    } else {
        for market in [Market::Equity, Market::Crypto] {
            let _ = updates
                .send(Update::StreamStatus {
                    market,
                    state: StreamState::RestOnly,
                })
                .await;
        }
    }

    let mut ticker = tokio::time::interval(Duration::from_secs(BASE_TICK_SECS));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    ticker.tick().await;

    loop {
        tokio::select! {
            _ = ticker.tick() => {
                if streams.is_finished() {
                    streams.restart(
                        client.auth(),
                        &symbol,
                        symbol_ok,
                        watchlist.as_slice(),
                        &position_symbols,
                        feed,
                        updates,
                    );
                }

                if !active {
                    continue;
                }

                if last_account.elapsed()
                    >= account_interval(market_open, account_refresh_secs)
                {
                    let before = position_symbols.clone();
                    if refresh_account(
                        client,
                        updates,
                        &mut snapshot,
                        &mut account_id,
                        &mut market_open,
                        &mut position_symbols,
                    )
                    .await
                        == Step::Retry
                    {
                        return Outcome::Retry;
                    }
                    if before != position_symbols && client.auth().can_stream() {
                        streams.restart(
                            client.auth(),
                            &symbol,
                            symbol_ok,
                            watchlist.as_slice(),
                            &position_symbols,
                            feed,
                            updates,
                        );
                    }
                    last_account = Instant::now();
                }

                let selected_live = market_open || Market::from_symbol(&symbol).is_crypto();
                if last_refresh.elapsed() >= refresh_interval(selected_live, refresh_secs) {
                    let key = (symbol.clone(), timeframe, feed);
                    let full = cache
                        .get(&key)
                        .map(|series| series.full_at.elapsed() >= full_bars_interval(selected_live))
                        .unwrap_or(true);
                    let was_ok = symbol_ok;
                    if refresh(
                        client,
                        updates,
                        RefreshTarget { symbol: &symbol, timeframe, feed },
                        &mut cache,
                        full,
                        &disk_cache,
                        &mut symbol_ok,
                        &mut invalid_symbols,
                    )
                    .await
                        == Step::Retry
                    {
                        return Outcome::Retry;
                    }
                    if was_ok != symbol_ok {
                        streams.restart(
                            client.auth(),
                            &symbol,
                            symbol_ok,
                            watchlist.as_slice(),
                            &position_symbols,
                            feed,
                            updates,
                        );
                    }
                    last_refresh = Instant::now();
                }

                let quotes_live = market_open || any_crypto(&symbol, watchlist);
                if last_quotes.elapsed() >= quote_interval(quotes_live, quote_refresh_secs) {
                    refresh_quotes(
                        client,
                        updates,
                        &mut quotes,
                        watchlist.as_slice(),
                        feed,
                        market_open,
                        &invalid_symbols,
                    )
                    .await;
                    last_quotes = Instant::now();
                }

                if equity_visible
                    && last_equity.elapsed() >= equity_interval(market_open, refresh_secs)
                {
                    if serve_equity(
                        client,
                        updates,
                        equity_range, equity_reporting,
                        market_open,
                        refresh_secs,
                        false,
                        &mut equity_memory,
                        &equity_cache,
                        &mut account_id,
                    )
                    .await
                        == Step::Retry
                    {
                        return Outcome::Retry;
                    }
                    last_equity = Instant::now();
                }

                if equity_visible
                    && benchmark_visible
                    && last_benchmark.elapsed() >= equity_interval(market_open, refresh_secs)
                {
                    if serve_benchmark(
                        client,
                        updates,
                        equity_range,
                        equity_reporting,
                        market_open,
                        refresh_secs,
                        false,
                        &equity_memory,
                        &mut benchmark_memory,
                        feed,
                    )
                    .await
                        == Step::Retry
                    {
                        return Outcome::Retry;
                    }
                    last_benchmark = Instant::now();
                }
            }
            command = commands.recv() => {
                match command {
                    Ok(Command::Select { symbol: next_symbol, timeframe: next_timeframe }) => {
                        if next_symbol != symbol {
                            streams.abort();
                        }
                        symbol = next_symbol;
                        timeframe = next_timeframe;
                        let _ = updates
                            .send(Update::Loading {
                                symbol: symbol.clone(),
                                timeframe,
                            })
                            .await;

                        let known_invalid = invalid_symbols
                            .get(&symbol)
                            .is_some_and(|at| at.elapsed() < Duration::from_secs(INVALID_SYMBOL_SECS));
                        let known_asset = known_assets
                            .as_ref()
                            .is_none_or(|symbols| symbols.contains(&symbol));
                        if known_invalid || !known_asset {
                            symbol_ok = false;
                            send_symbol_not_found(updates, &symbol).await;
                            if client.auth().can_stream() {
                                streams.restart(
                                    client.auth(),
                                    &symbol,
                                    false,
                                    watchlist.as_slice(),
                                    &position_symbols,
                                    feed,
                                    updates,
                                );
                            }
                            continue;
                        }
                        symbol_ok = true;

                        let selected_live =
                            market_open || Market::from_symbol(&symbol).is_crypto();
                        let key = (symbol.clone(), timeframe, feed);
                        let mut served = false;
                        let memory = cache
                            .get(&key)
                            .filter(|series| {
                                series.updated_at.elapsed()
                                    <= cache_ttl(timeframe, selected_live)
                            })
                            .map(|series| series.bars.clone());
                        if let Some(bars) = memory {
                            let _ = updates
                                .send(Update::Bars {
                                    symbol: symbol.clone(),
                                    timeframe,
                                    bars,
                                    at: Utc::now(),
                                    cached: true,
                                })
                                .await;
                            served = true;
                        } else {
                            let bar_key =
                                BarKey::new(&symbol, timeframe, feed, Adjustment::All);
                            if let Some((series, fetched_at, fresh)) =
                                load_disk_series(&disk_cache, &bar_key, selected_live)
                            {
                                let bars = series.bars.clone();
                                cache.insert(key.clone(), series);
                                let _ = updates
                                    .send(Update::Bars {
                                        symbol: symbol.clone(),
                                        timeframe,
                                        bars,
                                        at: fetched_at,
                                        cached: true,
                                    })
                                    .await;
                                served = fresh;
                            }
                        }

                        if !served
                            && refresh(
                                client,
                                updates,
                                RefreshTarget { symbol: &symbol, timeframe, feed },
                                &mut cache,
                                true,
                        &disk_cache,
                                &mut symbol_ok,
                                &mut invalid_symbols,
                            )
                            .await
                                == Step::Retry
                        {
                            return Outcome::Retry;
                        } else if !served {
                            last_refresh = Instant::now();
                        }

                        if client.auth().can_stream() {
                            streams.restart(
                                client.auth(),
                                &symbol,
                                symbol_ok,
                                watchlist.as_slice(),
                                &position_symbols,
                                feed,
                                updates,
                            );
                        }
                    }
                    Ok(Command::Refresh) => {
                        let was_ok = symbol_ok;
                        if refresh(
                            client,
                            updates,
                            RefreshTarget { symbol: &symbol, timeframe, feed },
                            &mut cache,
                            true,
                        &disk_cache,
                            &mut symbol_ok,
                            &mut invalid_symbols,
                        )
                        .await
                            == Step::Retry
                        {
                            return Outcome::Retry;
                        }
                        let positions_before = position_symbols.clone();
                        if refresh_account(
                            client,
                            updates,
                            &mut snapshot,
                            &mut account_id,
                            &mut market_open,
                            &mut position_symbols,
                        )
                        .await
                            == Step::Retry
                        {
                            return Outcome::Retry;
                        }
                        last_account = Instant::now();
                        if (was_ok != symbol_ok || positions_before != position_symbols)
                            && client.auth().can_stream()
                        {
                            streams.restart(
                                client.auth(),
                                &symbol,
                                symbol_ok,
                                watchlist.as_slice(),
                                &position_symbols,
                                feed,
                                updates,
                            );
                        }
                        refresh_quotes(
                            client,
                            updates,
                            &mut quotes,
                            watchlist.as_slice(),
                            feed,
                            market_open,
                            &invalid_symbols,
                        )
                        .await;
                        if equity_visible
                            && serve_equity(
                                client,
                                updates,
                                equity_range, equity_reporting,
                                market_open,
                                refresh_secs,
                                true,
                                &mut equity_memory,
                                &equity_cache,
                                &mut account_id,
                            )
                            .await
                                == Step::Retry
                        {
                            return Outcome::Retry;
                        }
                        if equity_visible
                            && benchmark_visible
                            && serve_benchmark(
                                client,
                                updates,
                                equity_range,
                                equity_reporting,
                                market_open,
                                refresh_secs,
                                true,
                                &equity_memory,
                                &mut benchmark_memory,
                                feed,
                            )
                            .await
                                == Step::Retry
                        {
                            return Outcome::Retry;
                        }
                        last_refresh = Instant::now();
                        last_quotes = Instant::now();
                        last_equity = Instant::now();
                        last_benchmark = Instant::now();
                    }
                    Ok(Command::SetWatchlist { symbols }) => {
                        let mut next = symbols
                            .into_iter()
                            .map(|value| value.trim().to_ascii_uppercase())
                            .filter(|value| !value.is_empty())
                            .collect::<Vec<_>>();
                        next.sort();
                        next.dedup();
                        if next != *watchlist {
                            *watchlist = next;
                            if client.auth().can_stream() {
                                streams.restart(
                                    client.auth(),
                                    &symbol,
                                    symbol_ok,
                                    watchlist.as_slice(),
                                    &position_symbols,
                                    feed,
                                    updates,
                                );
                            }
                            refresh_quotes(
                                client,
                                updates,
                                &mut quotes,
                                watchlist.as_slice(),
                                feed,
                                market_open,
                                &invalid_symbols,
                            )
                            .await;
                            last_quotes = Instant::now();
                        }
                    }
                    Ok(Command::RefreshQuotes) => {
                        refresh_quotes(
                            client,
                            updates,
                            &mut quotes,
                            watchlist.as_slice(),
                            feed,
                            market_open,
                            &invalid_symbols,
                        )
                        .await;
                        last_quotes = Instant::now();
                    }
                    Ok(Command::SetActive(next)) => {
                        if next && !active {
                            let selected_live =
                                market_open || Market::from_symbol(&symbol).is_crypto();
                            let key = (symbol.clone(), timeframe, feed);
                            let full = cache
                                .get(&key)
                                .map(|series| {
                                    series.full_at.elapsed()
                                        >= full_bars_interval(selected_live)
                                })
                                .unwrap_or(true);
                            let was_ok = symbol_ok;
                            if refresh(
                                client,
                                updates,
                                RefreshTarget { symbol: &symbol, timeframe, feed },
                                &mut cache,
                                full,
                        &disk_cache,
                                &mut symbol_ok,
                                &mut invalid_symbols,
                            )
                            .await
                                == Step::Retry
                            {
                                return Outcome::Retry;
                            }
                            let positions_before = position_symbols.clone();
                            if refresh_account(
                                client,
                                updates,
                                &mut snapshot,
                                &mut account_id,
                                &mut market_open,
                                &mut position_symbols,
                            )
                            .await
                                == Step::Retry
                            {
                                return Outcome::Retry;
                            }
                            last_account = Instant::now();
                            if (was_ok != symbol_ok || positions_before != position_symbols)
                                && client.auth().can_stream()
                            {
                                streams.restart(
                                    client.auth(),
                                    &symbol,
                                    symbol_ok,
                                    watchlist.as_slice(),
                                    &position_symbols,
                                    feed,
                                    updates,
                                );
                            }
                            refresh_quotes(
                                client,
                                updates,
                                &mut quotes,
                                watchlist.as_slice(),
                                feed,
                                market_open,
                                &invalid_symbols,
                            )
                            .await;
                            if equity_visible
                                && serve_equity(
                                    client,
                                    updates,
                                    equity_range, equity_reporting,
                                    market_open,
                                    refresh_secs,
                                    false,
                                    &mut equity_memory,
                                    &equity_cache,
                                    &mut account_id,
                                )
                                .await
                                    == Step::Retry
                            {
                                return Outcome::Retry;
                            }
                            if equity_visible
                                && benchmark_visible
                                && serve_benchmark(
                                    client,
                                    updates,
                                    equity_range,
                                    equity_reporting,
                                    market_open,
                                    refresh_secs,
                                    false,
                                    &equity_memory,
                                    &mut benchmark_memory,
                                    feed,
                                )
                                .await
                                    == Step::Retry
                            {
                                return Outcome::Retry;
                            }
                            last_refresh = Instant::now();
                            last_quotes = Instant::now();
                            last_equity = Instant::now();
                            last_benchmark = Instant::now();
                        }
                        active = next;
                    }
                    Ok(Command::SetSettings {
                        feed: next_feed,
                        refresh_secs: next_refresh_secs,
                        account_refresh_secs: next_account_secs,
                        quote_refresh_secs: next_quote_secs,
                    }) => {
                        let next_feed = match next_feed {
                            Feed::Sip => Feed::Sip,
                            _ => Feed::Iex,
                        };
                        let next_refresh_secs = next_refresh_secs.max(10);
                        let next_account_secs = next_account_secs.max(5);
                        let next_quote_secs = next_quote_secs.max(5);
                        if next_feed != feed {
                            feed = next_feed;
                            cache.clear();
                            benchmark_memory.clear();
                            streams.abort();
                            let _ = updates.send(Update::Settings { feed }).await;
                            let _ = updates
                                .send(Update::Loading {
                                    symbol: symbol.clone(),
                                    timeframe,
                                })
                                .await;
                            if refresh(
                                client,
                                updates,
                                RefreshTarget {
                                    symbol: &symbol,
                                    timeframe,
                                    feed,
                                },
                                &mut cache,
                                true,
                                &disk_cache,

                                &mut symbol_ok,
                                &mut invalid_symbols,
                            )
                            .await
                                == Step::Retry
                            {
                                return Outcome::Retry;
                            }
                            if client.auth().can_stream() {
                                streams.restart(
                                    client.auth(),
                                    &symbol,
                                    symbol_ok,
                                    watchlist.as_slice(),
                                    &position_symbols,
                                    feed,
                                    updates,
                                );
                            }
                            refresh_quotes(
                                client,
                                updates,
                                &mut quotes,
                                watchlist.as_slice(),
                                feed,
                                market_open,
                                &invalid_symbols,
                            )
                            .await;
                            if equity_visible
                                && benchmark_visible
                                && serve_benchmark(
                                    client,
                                    updates,
                                    equity_range,
                                    equity_reporting,
                                    market_open,
                                    refresh_secs,
                                    true,
                                    &equity_memory,
                                    &mut benchmark_memory,
                                    feed,
                                )
                                .await
                                    == Step::Retry
                            {
                                return Outcome::Retry;
                            }
                            last_refresh = Instant::now();
                            last_quotes = Instant::now();
                            last_benchmark = Instant::now();
                        }
                        if next_refresh_secs != refresh_secs {
                            refresh_secs = next_refresh_secs;
                            last_refresh = Instant::now();
                        }
                        if next_account_secs != account_refresh_secs {
                            account_refresh_secs = next_account_secs;
                            last_account = Instant::now();
                        }
                        if next_quote_secs != quote_refresh_secs {
                            quote_refresh_secs = next_quote_secs;
                            last_quotes = Instant::now();
                        }
                    }
                    Ok(Command::SetEquityView {
                        visible,
                        range,
                        reporting,
                        benchmark,
                    }) => {
                        equity_visible = visible;
                        benchmark_visible = benchmark && visible;
                        if visible {
                            equity_range = range;
                            equity_reporting = reporting;
                            if serve_equity(
                                client,
                                updates,
                                range,
                                equity_reporting,
                                market_open,
                                refresh_secs,
                                false,
                                &mut equity_memory,
                                &equity_cache,
                                &mut account_id,
                            )
                            .await
                                == Step::Retry
                            {
                                return Outcome::Retry;
                            }
                            last_equity = Instant::now();
                            if benchmark_visible
                                && serve_benchmark(
                                    client,
                                    updates,
                                    range,
                                    reporting,
                                    market_open,
                                    refresh_secs,
                                    false,
                                    &equity_memory,
                                    &mut benchmark_memory,
                                    feed,
                                )
                                .await
                                    == Step::Retry
                            {
                                return Outcome::Retry;
                            }
                            last_benchmark = Instant::now();
                        }
                    }
                    Ok(Command::Retry) => {}
                    Ok(Command::Reauthenticate) => return Outcome::Retry,
                    Ok(Command::Stop) | Err(_) => return Outcome::Stop,
                }
            }
        }
    }
}

async fn equity_scope(
    client: &AlpacaClient,
    account_id: &mut Option<String>,
) -> Option<EquityScope> {
    if account_id.is_none() {
        *account_id = client.account().await.ok().map(|account| account.id);
    }
    account_id
        .as_ref()
        .map(|id| EquityScope::new(client.auth().live, id))
}

fn equity_is_fresh(fetched_at: DateTime<Utc>, interval: Duration) -> bool {
    Utc::now()
        .signed_duration_since(fetched_at)
        .to_std()
        .map(|age| age <= interval)
        .unwrap_or(false)
}

#[allow(clippy::too_many_arguments)]
async fn serve_equity(
    client: &AlpacaClient,
    updates: &Sender<Update>,
    range: EquityRange,
    reporting: IntradayReporting,
    market_open: bool,
    refresh_secs: u64,
    force: bool,
    memory: &mut HashMap<(EquityRange, IntradayReporting), CachedEquity>,
    disk: &EquityCache,
    account_id: &mut Option<String>,
) -> Step {
    let interval = equity_interval(market_open, refresh_secs);
    let key = (range, reporting);
    if !force {
        if let Some(cached) = memory.get(&key) {
            let fresh = equity_is_fresh(cached.fetched_at, interval);
            let _ = updates
                .send(Update::Equity {
                    range,
                    history: cached.history.clone(),
                    cached: true,
                })
                .await;
            if fresh {
                return Step::Continue;
            }
        } else if let Some(scope) = equity_scope(client, account_id).await {
            if let Some(cached) = disk.load(&scope, range, reporting) {
                let fresh = equity_is_fresh(cached.fetched_at, interval);
                memory.insert(key, cached.clone());
                let _ = updates
                    .send(Update::Equity {
                        range,
                        history: cached.history,
                        cached: true,
                    })
                    .await;
                if fresh {
                    return Step::Continue;
                }
            }
        }
    }

    let _ = updates.send(Update::EquityLoading { range }).await;
    fetch_equity(client, updates, range, reporting, memory, disk, account_id).await
}

async fn fetch_equity(
    client: &AlpacaClient,
    updates: &Sender<Update>,
    range: EquityRange,
    reporting: IntradayReporting,
    memory: &mut HashMap<(EquityRange, IntradayReporting), CachedEquity>,
    disk: &EquityCache,
    account_id: &mut Option<String>,
) -> Step {
    match client.portfolio_history(range, reporting).await {
        Ok(history) => {
            let fetched_at = Utc::now();
            if let Some(scope) = equity_scope(client, account_id).await {
                if let Err(error) = disk.save(&scope, &history, fetched_at) {
                    tracing::debug!(%error, "equity cache write failed");
                }
            }
            memory.insert(
                (range, reporting),
                CachedEquity {
                    history: history.clone(),
                    fetched_at,
                },
            );
            let _ = updates
                .send(Update::Equity {
                    range,
                    history,
                    cached: false,
                })
                .await;
            Step::Continue
        }
        Err(error) if error.is_auth() => {
            send_auth(updates, &error).await;
            Step::Retry
        }
        Err(error) => {
            let _ = updates
                .send(Update::EquityError {
                    range,
                    message: format!("equity history: {error}"),
                })
                .await;
            Step::Continue
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn serve_benchmark(
    client: &AlpacaClient,
    updates: &Sender<Update>,
    range: EquityRange,
    reporting: IntradayReporting,
    market_open: bool,
    refresh_secs: u64,
    force: bool,
    equity_memory: &HashMap<(EquityRange, IntradayReporting), CachedEquity>,
    benchmark_memory: &mut HashMap<(EquityRange, IntradayReporting), CachedBenchmark>,
    feed: Feed,
) -> Step {
    let key = (range, reporting);
    let interval = equity_interval(market_open, refresh_secs);
    if !force {
        if let Some(cached) = benchmark_memory.get(&key) {
            let fresh = equity_is_fresh(cached.fetched_at, interval);
            let _ = updates
                .send(Update::Benchmark {
                    range,
                    series: cached.series.clone(),
                })
                .await;
            if fresh {
                return Step::Continue;
            }
        }
    }

    let Some(cached) = equity_memory.get(&key) else {
        return Step::Continue;
    };
    let (Some(first), Some(last)) = (cached.history.points.first(), cached.history.points.last())
    else {
        return Step::Continue;
    };
    let timeframe = benchmark_timeframe(range.timeframe());
    let padding = if timeframe == Timeframe::Day1 {
        TimeDelta::days(2)
    } else {
        TimeDelta::days(1)
    };
    let query = BarsQuery {
        timeframe,
        limit: 10_000,
        feed,
        adjustment: Adjustment::All,
        start: Some(first.time - padding),
        end: Some(last.time + padding),
    };

    let _ = updates.send(Update::BenchmarkLoading { range }).await;
    match client.bars(&Symbol::new("SPY"), &query).await {
        Ok(bars) => {
            let series = BenchmarkSeries {
                symbol: "SPY".to_string(),
                points: bars
                    .into_iter()
                    .map(|bar| EquityPoint {
                        time: bar.time,
                        equity: bar.close,
                    })
                    .collect(),
            };
            let fetched_at = Utc::now();
            benchmark_memory.insert(
                key,
                CachedBenchmark {
                    series: series.clone(),
                    fetched_at,
                },
            );
            let _ = updates.send(Update::Benchmark { range, series }).await;
            Step::Continue
        }
        Err(error) if error.is_auth() => {
            send_auth(updates, &error).await;
            Step::Retry
        }
        Err(error) => {
            tracing::warn!(%error, "SPY benchmark fetch failed");
            let _ = updates
                .send(Update::BenchmarkError {
                    range,
                    message: format!("SPY benchmark: {error}"),
                })
                .await;
            Step::Continue
        }
    }
}

fn benchmark_timeframe(raw: &str) -> Timeframe {
    match raw {
        "1Min" => Timeframe::Min1,
        "5Min" => Timeframe::Min5,
        "1H" => Timeframe::Hour1,
        _ => Timeframe::Day1,
    }
}

/// Refresh watchlist quotes from Alpaca snapshots.
///
/// Requests are batched per market and cached for a few seconds so opening a
/// list, switching lists, and reopening the pane share one round trip.
async fn refresh_quotes(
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

fn quote_from_bars(bars: &[Bar]) -> Option<(Decimal, Option<Decimal>)> {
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

async fn send_symbol_not_found(updates: &Sender<Update>, symbol: &str) {
    tracing::debug!(%symbol, "symbol not found");
    let _ = updates
        .send(Update::SymbolNotFound {
            symbol: symbol.to_string(),
            message: format!("Ticker {symbol} does not exist"),
        })
        .await;
}

#[allow(clippy::too_many_arguments)]
async fn refresh(
    client: &AlpacaClient,
    updates: &Sender<Update>,
    target: RefreshTarget<'_>,
    cache: &mut HashMap<(String, Timeframe, Feed), CachedSeries>,
    full_bars: bool,
    disk_cache: &BarsCache,
    symbol_ok: &mut bool,
    invalid: &mut HashMap<String, Instant>,
) -> Step {
    let symbol = target.symbol;
    let timeframe = target.timeframe;
    let key = (symbol.to_string(), timeframe, target.feed);
    let limit = bar_limit(timeframe);
    let has_cache = cache.contains_key(&key);

    let mut skip_bars = false;
    if let Some(at) = invalid.get(symbol) {
        if at.elapsed() < Duration::from_secs(INVALID_SYMBOL_SECS) {
            *symbol_ok = false;
            send_symbol_not_found(updates, symbol).await;
            skip_bars = true;
        } else {
            invalid.remove(symbol);
        }
    }

    if skip_bars {
        // Keep account data fresh even while the selected symbol is invalid.
    } else if full_bars || !has_cache {
        match load_bars(client, symbol, timeframe, target.feed, limit).await {
            Ok(bars) => {
                *symbol_ok = true;
                invalid.remove(symbol);
                let bar_key = BarKey::new(symbol, timeframe, target.feed, Adjustment::All);
                if let Err(error) = disk_cache.save(&bar_key, &bars, Utc::now()) {
                    tracing::debug!(%error, "bars cache write failed");
                }
                let update = bars.clone();
                cache.insert(
                    key,
                    CachedSeries {
                        bars,
                        updated_at: Instant::now(),
                        full_at: Instant::now(),
                        disk_saved_at: Instant::now(),
                    },
                );
                let _ = updates
                    .send(Update::Bars {
                        symbol: symbol.to_string(),
                        timeframe,
                        bars: update,
                        at: Utc::now(),
                        cached: false,
                    })
                    .await;
            }
            Err(error) if error.is_auth() => {
                send_auth(updates, &error).await;
                return Step::Retry;
            }
            Err(error) if error.is_symbol_not_found() => {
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
    } else {
        match load_bars(client, symbol, timeframe, target.feed, 2).await {
            Ok(latest) => {
                *symbol_ok = true;
                invalid.remove(symbol);
                if let Some(series) = cache.get_mut(&key) {
                    merge_rest_bars(&mut series.bars, latest, limit as usize);
                    series.updated_at = Instant::now();
                    if series.disk_saved_at.elapsed() >= Duration::from_secs(DISK_SAVE_SECS) {
                        let bar_key = BarKey::new(symbol, timeframe, target.feed, Adjustment::All);
                        if let Err(error) = disk_cache.save(&bar_key, &series.bars, Utc::now()) {
                            tracing::debug!(%error, "bars cache write failed");
                        }
                        series.disk_saved_at = Instant::now();
                    }
                    let bars = series.bars.clone();
                    let _ = updates
                        .send(Update::Bars {
                            symbol: symbol.to_string(),
                            timeframe,
                            bars,
                            at: Utc::now(),
                            cached: false,
                        })
                        .await;
                }
            }
            Err(error) if error.is_auth() => {
                send_auth(updates, &error).await;
                return Step::Retry;
            }
            Err(error) if error.is_symbol_not_found() => {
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
    }

    Step::Continue
}

async fn refresh_account(
    client: &AlpacaClient,
    updates: &Sender<Update>,
    snapshot: &mut Snapshot,
    account_id: &mut Option<String>,
    market_open: &mut bool,
    position_symbols: &mut Vec<String>,
) -> Step {
    let (account, positions, orders, clock) = tokio::join!(
        client.account(),
        client.positions(),
        client.orders(OrderStatusFilter::Open),
        client.clock(),
    );

    let mut changed = false;
    match account {
        Ok(account) => {
            *account_id = Some(account.id.clone());
            snapshot.account = Some(account);
            changed = true;
        }
        Err(error) if error.is_auth() => {
            send_auth(updates, &error).await;
            return Step::Retry;
        }
        Err(error) => tracing::debug!(%error, "account refresh failed"),
    }
    match positions {
        Ok(positions) => {
            snapshot.positions = positions;
            changed = true;
        }
        Err(error) if error.is_auth() => {
            send_auth(updates, &error).await;
            return Step::Retry;
        }
        Err(error) => tracing::debug!(%error, "positions refresh failed"),
    }
    match orders {
        Ok(orders) => {
            snapshot.orders = orders;
            changed = true;
        }
        Err(error) if error.is_auth() => {
            send_auth(updates, &error).await;
            return Step::Retry;
        }
        Err(error) => tracing::debug!(%error, "orders refresh failed"),
    }
    match clock {
        Ok(clock) => {
            *market_open = clock.is_open;
            snapshot.clock = Some(clock);
            changed = true;
        }
        Err(error) if error.is_auth() => {
            send_auth(updates, &error).await;
            return Step::Retry;
        }
        Err(error) => tracing::debug!(%error, "clock refresh failed"),
    }

    let mut symbols = snapshot
        .positions
        .iter()
        .map(|position| position.symbol.as_str().to_string())
        .collect::<Vec<_>>();
    symbols.sort();
    symbols.dedup();
    *position_symbols = symbols;

    if changed {
        let _ = updates
            .send(Update::Snapshot(Box::new(snapshot.clone())))
            .await;
    }
    Step::Continue
}

async fn load_bars(
    client: &AlpacaClient,
    symbol: &str,
    timeframe: Timeframe,
    feed: Feed,
    limit: u32,
) -> Result<Vec<Bar>, Error> {
    let query = BarsQuery::recent(timeframe, limit, feed);
    client.bars(&Symbol::new(symbol), &query).await
}

fn bar_limit(timeframe: Timeframe) -> u32 {
    match timeframe {
        Timeframe::Day1 | Timeframe::Week1 | Timeframe::Month1 => 260,
        _ => 300,
    }
}

fn refresh_interval(market_open: bool, refresh_secs: u64) -> Duration {
    let base = refresh_secs.max(10);
    Duration::from_secs(if market_open {
        base
    } else {
        (base * 4).max(REFRESH_CLOSED_SECS)
    })
}

fn quote_interval(market_open: bool, quote_refresh_secs: u64) -> Duration {
    let base = quote_refresh_secs.max(5);
    Duration::from_secs(if market_open {
        base
    } else {
        (base * 4).max(120)
    })
}

fn equity_interval(market_open: bool, refresh_secs: u64) -> Duration {
    let base = refresh_secs.max(10);
    Duration::from_secs(if market_open {
        (base * 2).max(60)
    } else {
        (base * 10).max(300)
    })
}

fn account_interval(market_open: bool, account_refresh_secs: u64) -> Duration {
    let base = account_refresh_secs.max(5);
    Duration::from_secs(if market_open {
        base
    } else {
        (base * 4).max(60)
    })
}

fn full_bars_interval(market_open: bool) -> Duration {
    Duration::from_secs(if market_open {
        FULL_BARS_SECS
    } else {
        FULL_BARS_CLOSED_SECS
    })
}

fn cache_ttl(timeframe: Timeframe, market_open: bool) -> Duration {
    let seconds = match (timeframe, market_open) {
        (Timeframe::Min1, true) => 30,
        (Timeframe::Min5, true) => 60,
        (Timeframe::Min15, true) => 120,
        (Timeframe::Min30, true) => 180,
        (Timeframe::Hour1, true) => 300,
        (Timeframe::Hour4, true) => 600,
        (Timeframe::Day1, true) => 300,
        (Timeframe::Week1 | Timeframe::Month1, true) => 1800,
        (Timeframe::Min1, false) => 300,
        (Timeframe::Min5, false) => 600,
        (Timeframe::Min15, false) => 900,
        (Timeframe::Min30 | Timeframe::Hour1, false) => 1800,
        (Timeframe::Hour4, false) => 3600,
        (Timeframe::Day1 | Timeframe::Week1 | Timeframe::Month1, false) => 3600,
    };
    Duration::from_secs(seconds)
}

fn load_disk_series(
    disk: &BarsCache,
    key: &BarKey,
    market_open: bool,
) -> Option<(CachedSeries, DateTime<Utc>, bool)> {
    let cached = disk.load(key)?;
    let fresh = Utc::now()
        .signed_duration_since(cached.fetched_at)
        .to_std()
        .map(|age| age <= cache_ttl(key.timeframe, market_open))
        .unwrap_or(false);
    Some((
        CachedSeries {
            bars: cached.bars,
            updated_at: Instant::now(),
            full_at: Instant::now(),
            disk_saved_at: Instant::now(),
        },
        cached.fetched_at,
        fresh,
    ))
}

fn merge_rest_bars(series: &mut Vec<Bar>, updates: Vec<Bar>, limit: usize) {
    for bar in updates {
        match series.binary_search_by(|existing| existing.time.cmp(&bar.time)) {
            Ok(index) => series[index] = bar,
            Err(index) => series.insert(index, bar),
        }
    }
    if series.len() > limit {
        let excess = series.len() - limit;
        series.drain(0..excess);
    }
}

async fn send_auth(updates: &Sender<Update>, error: &Error) {
    let _ = updates
        .send(Update::AuthError {
            message: error.to_string(),
            hint: error.hint().map(str::to_string),
        })
        .await;
}

async fn wait_for_retry(commands: &Receiver<Command>) -> bool {
    loop {
        match commands.recv().await {
            Ok(Command::Retry) | Ok(Command::Reauthenticate) => return true,
            Ok(Command::Stop) | Err(_) => return false,
            _ => {}
        }
    }
}

struct StreamHandle {
    stream_task: tokio::task::JoinHandle<()>,
    forward_task: tokio::task::JoinHandle<()>,
}

impl StreamHandle {
    fn abort(&self) {
        self.stream_task.abort();
        self.forward_task.abort();
    }

    fn is_finished(&self) -> bool {
        self.stream_task.is_finished() || self.forward_task.is_finished()
    }
}

impl Drop for StreamHandle {
    fn drop(&mut self) {
        self.abort();
    }
}

const MAX_STREAM_SYMBOLS: usize = 30;

#[derive(Default)]
struct StreamSet {
    handles: Vec<StreamHandle>,
}

impl StreamSet {
    fn abort(&mut self) {
        for handle in self.handles.drain(..) {
            handle.abort();
        }
    }

    fn is_finished(&self) -> bool {
        self.handles.iter().any(StreamHandle::is_finished)
    }

    #[allow(clippy::too_many_arguments)]
    fn restart(
        &mut self,
        auth: &Auth,
        selected: &str,
        selected_ok: bool,
        watchlist: &[String],
        positions: &[String],
        feed: Feed,
        updates: &Sender<Update>,
    ) {
        self.abort();
        for market in [Market::Equity, Market::Crypto] {
            let mut trades = Vec::new();
            let mut bars = Vec::new();
            if selected_ok && Market::from_symbol(selected) == market {
                trades.push(selected.to_string());
                bars.push(selected.to_string());
            }
            // Alpaca counts trade and bar subscriptions together. Keep room
            // for the selected bar feed even with a full watchlist.
            let trade_limit = MAX_STREAM_SYMBOLS.saturating_sub(bars.len());
            for symbol in positions {
                if Market::from_symbol(symbol) == market {
                    push_unique(&mut trades, symbol, trade_limit);
                }
            }
            for symbol in watchlist {
                if !selected_ok && symbol.eq_ignore_ascii_case(selected) {
                    continue;
                }
                if Market::from_symbol(symbol) == market {
                    push_unique(&mut trades, symbol, trade_limit);
                }
            }
            if trades.is_empty() {
                continue;
            }
            self.handles.push(start_stream(
                auth.clone(),
                market,
                trades,
                bars,
                feed,
                updates,
            ));
        }
    }
}

fn push_unique(list: &mut Vec<String>, symbol: &str, limit: usize) {
    if list.len() >= limit {
        return;
    }
    if list
        .iter()
        .any(|existing| existing.eq_ignore_ascii_case(symbol))
    {
        return;
    }
    list.push(symbol.to_string());
}

fn any_crypto(symbol: &str, watchlist: &[String]) -> bool {
    Market::from_symbol(symbol).is_crypto()
        || watchlist
            .iter()
            .any(|next| Market::from_symbol(next).is_crypto())
}

fn start_stream(
    auth: Auth,
    market: Market,
    trades: Vec<String>,
    bars: Vec<String>,
    feed: Feed,
    updates: &Sender<Update>,
) -> StreamHandle {
    let url = auth.market_data_ws_url_for(market, feed);
    tracing::debug!(%url, ?market, "starting market stream");
    let forward_symbol = bars.first().cloned().unwrap_or_default();
    let (tx, mut rx) = tokio::sync::mpsc::channel(512);
    let subscriptions = MarketSubscriptions {
        trades,
        bars,
        quotes: Vec::new(),
    };
    let stream = MarketStream::new(auth).with_market(market).with_feed(feed);
    let stream_task = tokio::spawn(async move {
        let _ = stream.run(subscriptions, tx).await;
    });

    let updates_for_forward = updates.clone();
    let forward_task = tokio::spawn(async move {
        while let Some(event) = rx.recv().await {
            forward_event(event, &updates_for_forward, &forward_symbol, market).await;
        }
    });

    let _ = updates.try_send(Update::StreamStatus {
        market,
        state: StreamState::Connecting,
    });
    StreamHandle {
        stream_task,
        forward_task,
    }
}

async fn forward_event(event: StreamEvent, updates: &Sender<Update>, symbol: &str, market: Market) {
    match event {
        StreamEvent::Connected | StreamEvent::Authenticated => {
            let _ = updates.try_send(Update::StreamStatus {
                market,
                state: StreamState::Connecting,
            });
        }
        StreamEvent::Subscription { .. } => {
            let _ = updates.try_send(Update::StreamStatus {
                market,
                state: StreamState::Live,
            });
        }
        StreamEvent::Trade {
            symbol: trade_symbol,
            price,
            time,
            ..
        } => {
            let _ = updates.try_send(Update::WatchPrice {
                symbol: trade_symbol.clone(),
                price,
            });
            if trade_symbol == symbol {
                let _ = updates.try_send(Update::Trade {
                    symbol: trade_symbol,
                    price,
                    time: time.unwrap_or_else(Utc::now),
                });
            }
        }
        StreamEvent::Bar {
            symbol: bar_symbol,
            bar,
        } if bar_symbol == symbol => {
            let bar = Bar {
                time: bar.time.unwrap_or_else(Utc::now),
                open: bar.open,
                high: bar.high,
                low: bar.low,
                close: bar.close,
                volume: bar.volume,
                trade_count: None,
                vwap: None,
            };
            let _ = updates.try_send(Update::LiveBar {
                symbol: bar_symbol,
                bar,
            });
        }
        StreamEvent::Reconnecting { attempt, delay_ms } => {
            let _ = updates.try_send(Update::StreamStatus {
                market,
                state: StreamState::Reconnecting { attempt, delay_ms },
            });
        }
        StreamEvent::Error(message) => {
            let _ = updates.try_send(Update::StreamStatus {
                market,
                state: StreamState::Offline(message),
            });
        }
        _ => {}
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn bar(day: u32, close: i64) -> Bar {
        Bar {
            time: Utc
                .with_ymd_and_hms(2026, 11, day, 4, 0, 0)
                .single()
                .expect("valid test date"),
            open: Decimal::from(close),
            high: Decimal::from(close),
            low: Decimal::from(close),
            close: Decimal::from(close),
            volume: 1,
            trade_count: None,
            vwap: None,
        }
    }

    #[test]
    fn merge_rest_bars_replaces_and_trims() {
        let mut series = vec![bar(24, 1), bar(25, 2), bar(26, 3)];
        merge_rest_bars(&mut series, vec![bar(26, 4), bar(27, 5)], 3);
        assert_eq!(series.len(), 3);
        assert_eq!(series[1].close, Decimal::from(4));
        assert_eq!(series[2].close, Decimal::from(5));
    }

    #[test]
    fn configured_cadence_drives_open_market_polling() {
        assert_eq!(refresh_interval(true, 20), Duration::from_secs(20));
        assert_eq!(refresh_interval(true, 60), Duration::from_secs(60));
        assert!(quote_interval(true, 60) > quote_interval(true, 20));
    }

    #[test]
    fn benchmark_timeframes_follow_the_equity_resolution() {
        assert_eq!(benchmark_timeframe("1Min"), Timeframe::Min1);
        assert_eq!(benchmark_timeframe("5Min"), Timeframe::Min5);
        assert_eq!(benchmark_timeframe("1H"), Timeframe::Hour1);
        assert_eq!(benchmark_timeframe("1D"), Timeframe::Day1);
        assert_eq!(benchmark_timeframe("unknown"), Timeframe::Day1);
    }

    #[test]
    fn quote_from_bars_uses_the_last_two_closes() {
        let bars = vec![bar(25, 100), bar(26, 105)];
        let (price, change) = quote_from_bars(&bars).expect("quote");
        assert_eq!(price, Decimal::from(105));
        assert_eq!(change, Some(Decimal::from(5)));
        assert_eq!(quote_from_bars(&[]), None);
    }

    #[test]
    fn quote_cache_expires_entries() {
        let mut cache = QuoteCache::default();
        cache.insert("BTC/USD", Decimal::from(64000), Some(Decimal::from(2)));
        assert_eq!(
            cache.get("BTC/USD"),
            Some((Decimal::from(64000), Some(Decimal::from(2))))
        );
        assert!(!cache.is_stale("BTC/USD", Duration::from_secs(60)));
        assert!(cache.is_stale("ETH/USD", Duration::from_secs(60)));
    }

    #[test]
    fn polling_slows_when_the_market_is_closed() {
        assert!(cache_ttl(Timeframe::Day1, true) < cache_ttl(Timeframe::Day1, false));
        assert!(refresh_interval(false, 30) > refresh_interval(true, 30));
        assert!(quote_interval(false, 30) > quote_interval(true, 30));
        assert!(equity_interval(false, 30) > equity_interval(true, 30));
        assert!(full_bars_interval(false) > full_bars_interval(true));
    }

    #[test]
    fn configured_account_and_quote_cadences_are_used() {
        assert_eq!(account_interval(true, 5), Duration::from_secs(5));
        assert_eq!(account_interval(true, 10), Duration::from_secs(10));
        assert_eq!(quote_interval(true, 15), Duration::from_secs(15));
        assert_eq!(quote_interval(true, 60), Duration::from_secs(60));
        assert!(account_interval(false, 5) >= Duration::from_secs(60));
        assert!(quote_interval(false, 15) >= Duration::from_secs(120));
    }

    #[test]
    fn stream_symbol_helpers_deduplicate_and_stop_at_the_limit() {
        let mut symbols = Vec::new();
        push_unique(&mut symbols, "SPY", 3);
        push_unique(&mut symbols, "spy", 3);
        push_unique(&mut symbols, "AAPL", 3);
        push_unique(&mut symbols, "MSFT", 3);
        push_unique(&mut symbols, "NVDA", 3);
        assert_eq!(symbols, vec!["SPY", "AAPL", "MSFT"]);
    }
}
