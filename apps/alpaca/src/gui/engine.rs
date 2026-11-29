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
    IntradayReporting, Order, OrderStatusFilter, PortfolioHistory, Position, Symbol, Timeframe,
};
use async_channel::{Receiver, Sender};
use chrono::{DateTime, TimeDelta, Utc};
use rust_decimal::Decimal;
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub const DEFAULT_SYMBOL: &str = "SPY";
pub const DEFAULT_TIMEFRAME: Timeframe = Timeframe::Day1;

const BASE_TICK_SECS: u64 = 10;
const REFRESH_CLOSED_SECS: u64 = 120;
const QUOTE_OPEN_SECS: u64 = 60;
const QUOTE_CLOSED_SECS: u64 = 300;
const FULL_BARS_SECS: u64 = 300;
const FULL_BARS_CLOSED_SECS: u64 = 900;
const DISK_SAVE_SECS: u64 = 60;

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
    StreamStatus(StreamState),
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
    SetActive(bool),
    SetSettings {
        feed: Feed,
        refresh_secs: u64,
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

/// Start the engine thread. The returned receiver is consumed on the GTK main
/// thread with `glib::spawn_future_local`.
pub fn spawn(
    options: ResolveOptions,
    initial_symbol: String,
    initial_timeframe: Timeframe,
    initial_feed: Feed,
    initial_refresh_secs: u64,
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
            ));
        })
        .expect("failed to spawn the engine thread");

    (update_rx, command_tx)
}

async fn run(
    options: ResolveOptions,
    updates: Sender<Update>,
    commands: Receiver<Command>,
    initial_symbol: String,
    initial_timeframe: Timeframe,
    initial_feed: Feed,
    initial_refresh_secs: u64,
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
) -> Outcome {
    let mut symbol = initial_symbol;
    let mut timeframe = initial_timeframe;
    let mut feed = initial_feed;
    let mut refresh_secs = initial_refresh_secs;
    let mut cache: HashMap<(String, Timeframe, Feed), CachedSeries> = HashMap::new();
    let disk_cache = BarsCache::discover();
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

    {
        let cache = AssetCache::discover();
        let stale = cache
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

    let mut initial_full = true;
    let initial_key = BarKey::new(&symbol, timeframe, feed, Adjustment::All);
    if let Some((series, fetched_at, fresh)) = load_disk_series(&disk_cache, &initial_key, true) {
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
        &mut account_id,
        &mut market_open,
    )
    .await
        == Step::Retry
    {
        return Outcome::Retry;
    }
    let mut last_refresh = Instant::now();
    let mut last_quotes = Instant::now();
    let mut last_equity = Instant::now();
    let mut last_benchmark = Instant::now();
    if !watchlist.is_empty() {
        refresh_quotes(client, updates, watchlist.as_slice(), feed).await;
        last_quotes = Instant::now();
    }

    let mut stream = if client.auth().can_stream() {
        Some(start_stream(
            client.auth().clone(),
            &symbol,
            watchlist.as_slice(),
            feed,
            updates,
        ))
    } else {
        let _ = updates
            .send(Update::StreamStatus(StreamState::RestOnly))
            .await;
        None
    };

    let mut ticker = tokio::time::interval(Duration::from_secs(BASE_TICK_SECS));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    ticker.tick().await;

    loop {
        tokio::select! {
            _ = ticker.tick() => {
                if stream
                    .as_ref()
                    .is_some_and(|handle| handle.is_finished())
                {
                    stream = Some(start_stream(client.auth().clone(), &symbol, watchlist.as_slice(), feed, updates));
                }

                if !active {
                    continue;
                }

                if last_refresh.elapsed() >= refresh_interval(market_open, refresh_secs) {
                    let key = (symbol.clone(), timeframe, feed);
                    let full = cache
                        .get(&key)
                        .map(|series| series.full_at.elapsed() >= full_bars_interval(market_open))
                        .unwrap_or(true);
                    if refresh(
                        client,
                        updates,
                        RefreshTarget { symbol: &symbol, timeframe, feed },
                        &mut cache,
                        full,
                        &disk_cache, &mut account_id, &mut market_open,
                    )
                    .await
                        == Step::Retry
                    {
                        return Outcome::Retry;
                    }
                    last_refresh = Instant::now();
                }

                if last_quotes.elapsed() >= quote_interval(market_open, refresh_secs) {
                    refresh_quotes(client, updates, watchlist.as_slice(), feed).await;
                    last_quotes = Instant::now();
                }

                if equity_visible
                    && last_equity.elapsed() >= quote_interval(market_open, refresh_secs)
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
                    && last_benchmark.elapsed() >= quote_interval(market_open, refresh_secs)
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
                            if let Some(handle) = stream.as_ref() {
                                handle.abort();
                            }
                            stream = if client.auth().can_stream() {
                                Some(start_stream(client.auth().clone(), &next_symbol, watchlist.as_slice(), feed, updates))
                            } else {
                                None
                            };
                        }
                        symbol = next_symbol;
                        timeframe = next_timeframe;
                        let _ = updates
                            .send(Update::Loading {
                                symbol: symbol.clone(),
                                timeframe,
                            })
                            .await;

                        let key = (symbol.clone(), timeframe, feed);
                        let mut served = false;
                        let memory = cache
                            .get(&key)
                            .filter(|series| {
                                series.updated_at.elapsed() <= cache_ttl(timeframe, market_open)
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
                                load_disk_series(&disk_cache, &bar_key, market_open)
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
                                &disk_cache, &mut account_id, &mut market_open,
                            )
                            .await
                                == Step::Retry
                        {
                            return Outcome::Retry;
                        } else if !served {
                            last_refresh = Instant::now();
                        }
                    }
                    Ok(Command::Refresh) => {
                        if refresh(
                            client,
                            updates,
                            RefreshTarget { symbol: &symbol, timeframe, feed },
                            &mut cache,
                            true,
                            &disk_cache, &mut account_id, &mut market_open,
                        )
                        .await
                            == Step::Retry
                        {
                            return Outcome::Retry;
                        }
                        refresh_quotes(client, updates, watchlist.as_slice(), feed).await;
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
                                if let Some(handle) = stream.as_ref() {
                                    handle.abort();
                                }
                                stream = Some(start_stream(
                                    client.auth().clone(),
                                    &symbol,
                                    watchlist.as_slice(),
                                    feed,
                                    updates,
                                ));
                            }
                            refresh_quotes(client, updates, watchlist.as_slice(), feed).await;
                            last_quotes = Instant::now();
                        }
                    }
                    Ok(Command::SetActive(next)) => {
                        if next && !active {
                            let key = (symbol.clone(), timeframe, feed);
                            let full = cache
                                .get(&key)
                                .map(|series| {
                                    series.full_at.elapsed() >= full_bars_interval(market_open)
                                })
                                .unwrap_or(true);
                            if refresh(
                                client,
                                updates,
                                RefreshTarget { symbol: &symbol, timeframe, feed },
                                &mut cache,
                                full,
                                &disk_cache, &mut account_id, &mut market_open,
                            )
                            .await
                                == Step::Retry
                            {
                                return Outcome::Retry;
                            }
                            refresh_quotes(client, updates, watchlist.as_slice(), feed).await;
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
                    }) => {
                        let next_feed = match next_feed {
                            Feed::Sip => Feed::Sip,
                            _ => Feed::Iex,
                        };
                        let next_refresh_secs = next_refresh_secs.max(10);
                        if next_feed != feed {
                            feed = next_feed;
                            cache.clear();
                            benchmark_memory.clear();
                            if let Some(handle) = stream.as_ref() {
                                handle.abort();
                            }
                            stream = if client.auth().can_stream() {
                                Some(start_stream(
                                    client.auth().clone(),
                                    &symbol,
                                    watchlist.as_slice(),
                                    feed,
                                    updates,
                                ))
                            } else {
                                None
                            };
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
                                &mut account_id, &mut market_open,
                            )
                            .await
                                == Step::Retry
                            {
                                return Outcome::Retry;
                            }
                            refresh_quotes(client, updates, watchlist.as_slice(), feed).await;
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
    let interval = quote_interval(market_open, refresh_secs);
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
    let interval = quote_interval(market_open, refresh_secs);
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

async fn refresh_quotes(
    client: &AlpacaClient,
    updates: &Sender<Update>,
    symbols: &[String],
    feed: Feed,
) {
    if symbols.is_empty() {
        return;
    }
    let query = BarsQuery::recent(Timeframe::Day1, 2, feed);
    let requested = symbols.iter().map(Symbol::new).collect::<Vec<_>>();

    match client.bars_multi(&requested, &query).await {
        Ok(quotes) => {
            for symbol in symbols {
                if let Some(bars) = quotes.get(symbol.as_str()) {
                    send_quote(updates, symbol, bars).await;
                }
            }
        }
        Err(error) => {
            tracing::debug!(%error, "multi-symbol quote request failed; falling back");
            for symbol in symbols {
                if let Ok(bars) = client.bars(&Symbol::new(symbol), &query).await {
                    send_quote(updates, symbol, &bars).await;
                }
            }
        }
    }
}

async fn send_quote(updates: &Sender<Update>, symbol: &str, bars: &[Bar]) {
    let price = bars.last().map(|bar| bar.close);
    let change_pct = if bars.len() >= 2 {
        let last = bars[bars.len() - 1].close;
        let previous = bars[bars.len() - 2].close;
        if previous.is_zero() {
            None
        } else {
            Some((last - previous) / previous * Decimal::from(100))
        }
    } else {
        None
    };
    if price.is_some() {
        let _ = updates
            .send(Update::WatchQuote {
                symbol: symbol.to_string(),
                price,
                change_pct,
            })
            .await;
    }
}

#[allow(clippy::too_many_arguments)]
async fn refresh(
    client: &AlpacaClient,
    updates: &Sender<Update>,
    target: RefreshTarget<'_>,
    cache: &mut HashMap<(String, Timeframe, Feed), CachedSeries>,
    full_bars: bool,
    disk_cache: &BarsCache,
    account_id: &mut Option<String>,
    market_open: &mut bool,
) -> Step {
    let symbol = target.symbol;
    let timeframe = target.timeframe;
    let key = (symbol.to_string(), timeframe, target.feed);
    let limit = bar_limit(timeframe);
    let has_cache = cache.contains_key(&key);

    if full_bars || !has_cache {
        match load_bars(client, symbol, timeframe, target.feed, limit).await {
            Ok(bars) => {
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
            Err(error) => {
                let _ = updates
                    .send(Update::Error(format!("{symbol} bars: {error}")))
                    .await;
            }
        }
    } else {
        match load_bars(client, symbol, timeframe, target.feed, 2).await {
            Ok(latest) => {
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
            Err(error) => {
                let _ = updates
                    .send(Update::Error(format!("{symbol} bars: {error}")))
                    .await;
            }
        }
    }

    match client.account().await {
        Ok(account) => {
            *account_id = Some(account.id.clone());
            let positions = client.positions().await.unwrap_or_default();
            let orders = client
                .orders(OrderStatusFilter::Open)
                .await
                .unwrap_or_default();
            let clock = client.clock().await.ok();
            if let Some(clock) = &clock {
                *market_open = clock.is_open;
            }
            let _ = updates
                .send(Update::Snapshot(Box::new(Snapshot {
                    account: Some(account),
                    positions,
                    orders,
                    clock,
                })))
                .await;
        }
        Err(error) if error.is_auth() => {
            send_auth(updates, &error).await;
            return Step::Retry;
        }
        Err(error) => {
            let _ = updates
                .send(Update::Error(format!("account: {error}")))
                .await;
        }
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

fn quote_interval(market_open: bool, refresh_secs: u64) -> Duration {
    let base = refresh_secs.max(10);
    Duration::from_secs(if market_open {
        (base * 2).max(QUOTE_OPEN_SECS)
    } else {
        (base * 10).max(QUOTE_CLOSED_SECS)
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

fn start_stream(
    auth: Auth,
    symbol: &str,
    watchlist: &[String],
    feed: Feed,
    updates: &Sender<Update>,
) -> StreamHandle {
    tracing::debug!(url = %auth.market_data_ws_url(Feed::Iex), %symbol, "starting market stream");
    let mut trades = vec![symbol.to_string()];
    for next in watchlist {
        if trades.iter().any(|existing| existing == next) {
            continue;
        }
        trades.push(next.clone());
        if trades.len() >= 30 {
            break;
        }
    }
    if watchlist.len() + 1 > trades.len() {
        tracing::debug!(
            subscribed = trades.len(),
            "watchlist exceeds the stream subscription cap; using REST for the remainder"
        );
    }
    let (tx, mut rx) = tokio::sync::mpsc::channel(512);
    let subscriptions = MarketSubscriptions {
        trades,
        bars: vec![symbol.to_string()],
        quotes: Vec::new(),
    };
    let stream = MarketStream::new(auth).with_feed(feed);
    let stream_task = tokio::spawn(async move {
        let _ = stream.run(subscriptions, tx).await;
    });

    let updates_for_forward = updates.clone();
    let forward_symbol = symbol.to_string();
    let forward_task = tokio::spawn(async move {
        while let Some(event) = rx.recv().await {
            forward_event(event, &updates_for_forward, &forward_symbol).await;
        }
    });

    let _ = updates.try_send(Update::StreamStatus(StreamState::Connecting));
    StreamHandle {
        stream_task,
        forward_task,
    }
}

async fn forward_event(event: StreamEvent, updates: &Sender<Update>, symbol: &str) {
    match event {
        StreamEvent::Connected | StreamEvent::Authenticated => {
            let _ = updates.try_send(Update::StreamStatus(StreamState::Connecting));
        }
        StreamEvent::Subscription { .. } => {
            let _ = updates.try_send(Update::StreamStatus(StreamState::Live));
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
            let _ = updates.try_send(Update::StreamStatus(StreamState::Reconnecting {
                attempt,
                delay_ms,
            }));
        }
        StreamEvent::Error(message) => {
            let _ = updates.try_send(Update::StreamStatus(StreamState::Offline(message)));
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
    fn polling_slows_when_the_market_is_closed() {
        assert!(cache_ttl(Timeframe::Day1, true) < cache_ttl(Timeframe::Day1, false));
        assert!(refresh_interval(false, 30) > refresh_interval(true, 30));
        assert!(quote_interval(false, 30) > quote_interval(true, 30));
        assert!(full_bars_interval(false) > full_bars_interval(true));
    }
}
