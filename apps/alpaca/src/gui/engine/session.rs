//! Engine session orchestration and command loop.

use super::account::{refresh_account, serve_benchmark, serve_equity};
use super::bars::{
    account_interval, cache_ttl, equity_interval, extended_hours_active, full_bars_interval,
    load_disk_series, quote_interval, refresh_interval,
};
use super::market::{
    refresh_bars, refresh_quotes as refresh_market_quotes, restart_streams, MarketRefresh,
};
use super::news;
use super::quotes::{send_symbol_not_found, QuoteCache};
use super::streams::{any_crypto, StreamSet};
use super::tv::TvMarket;
use super::tv_live::{quote_symbols, TvChartRequest, TvLiveSet};
use super::types::{
    CachedBenchmark, CachedSeries, Command, Outcome, RefreshTarget, Snapshot, Step, StreamState,
    Update, BASE_TICK_SECS, INVALID_SYMBOL_SECS,
};
use crate::gui::state::MarketDataSource;
use alpa_client::{
    AlpacaClient, AssetCache, BarKey, BarsCache, CachedEquity, EquityCache, NetworkTap,
    ResolveOptions,
};
use alpa_domain::{Adjustment, EquityRange, Feed, IntradayReporting, Market, Timeframe};
use async_channel::{Receiver, Sender};
use chrono::{TimeDelta, Utc};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

#[allow(clippy::too_many_arguments)]
pub(super) async fn session(
    client: &AlpacaClient,
    options: &ResolveOptions,
    updates: &Sender<Update>,
    commands: &Receiver<Command>,
    watchlist: &mut Vec<String>,
    initial_symbol: String,
    initial_timeframe: Timeframe,
    initial_feed: Feed,
    initial_market_data: MarketDataSource,
    initial_refresh_secs: u64,
    initial_account_refresh_secs: u64,
    initial_quote_refresh_secs: u64,
    initial_chart_extended: bool,
    network: &NetworkTap,
) -> Outcome {
    let mut symbol = initial_symbol;
    let mut timeframe = initial_timeframe;
    let mut feed = initial_feed;
    let mut source = initial_market_data;
    let tv_session = match crate::tv_session::load(options) {
        Ok(session) => session,
        Err(error) => {
            tracing::warn!(%error, "TradingView session load failed");
            None
        }
    };
    let mut chart_extended = initial_chart_extended;
    let mut tv = TvMarket::new(tv_session.clone(), chart_extended);
    let mut tv_live = TvLiveSet::new(tv_session);
    tv_live.set_network(network.clone());
    let mut refresh_secs = initial_refresh_secs;
    let mut account_refresh_secs = initial_account_refresh_secs;
    let mut quote_refresh_secs = initial_quote_refresh_secs;
    let mut cache: HashMap<(String, Timeframe, Feed), CachedSeries> = HashMap::new();
    let disk_cache = BarsCache::discover();
    let mut quotes = QuoteCache::default();
    let mut invalid_symbols: HashMap<String, Instant> = HashMap::new();
    let mut symbol_ok = true;
    let mut streams = StreamSet::default();
    streams.set_network(network.clone());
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
            let network = network.clone();
            tokio::spawn(async move {
                let Ok(worker) = AlpacaClient::with_network(auth, network.clone()) else {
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

    if source == MarketDataSource::Alpaca
        && known_assets
            .as_ref()
            .is_some_and(|symbols| !symbols.contains(&symbol))
    {
        symbol_ok = false;
        invalid_symbols.insert(symbol.clone(), Instant::now());
    }

    let mut initial_full = true;
    let initial_key = BarKey::new(&symbol, timeframe, feed, Adjustment::All);
    if source == MarketDataSource::TradingView {
        // TradingView history is fetched fresh; Alpaca disk bars must not leak
        // into a different provider's chart.
    } else if !symbol_ok {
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

    {
        let mut market = MarketRefresh {
            source,
            tv: &mut tv,
        };
        if refresh_bars(
            &mut market,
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
        let mut market = MarketRefresh {
            source,
            tv: &mut tv,
        };
        refresh_market_quotes(
            &mut market,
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

    if tv.take_session_lost() {
        let _ = crate::tv_session::clear(options);
        let _ = updates
            .send(Update::TradingViewAccount { account: None })
            .await;
    }

    if client.auth().can_stream() {
        restart_streams(
            &mut streams,
            client,
            source,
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

    tv_live.apply(
        updates,
        Some(TvChartRequest {
            symbol: symbol.clone(),
            timeframe,
            extended: chart_extended,
        }),
        &quote_symbols(&symbol, watchlist),
        source == MarketDataSource::TradingView,
    );

    let mut ticker = tokio::time::interval(Duration::from_secs(BASE_TICK_SECS));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    ticker.tick().await;

    loop {
        tokio::select! {
            _ = ticker.tick() => {
                if streams.is_finished() {
                    restart_streams(
                        &mut streams,
                        client,
                        source,
                        &symbol,
                        symbol_ok,
                        watchlist.as_slice(),
                        &position_symbols,
                        feed,
                        updates,
                    );
                }

                tv_live.apply(
                    updates,
                    Some(TvChartRequest {
            symbol: symbol.clone(),
            timeframe,
            extended: chart_extended,
        }),
                    &quote_symbols(&symbol, watchlist),
                    source == MarketDataSource::TradingView,
                );

                if tv.take_session_lost() {
                    let _ = crate::tv_session::clear(options);
                    let _ = updates
                        .send(Update::TradingViewAccount { account: None })
                        .await;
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
                    if before != position_symbols {
                        restart_streams(
                            &mut streams,
                            client,
                            source,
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

                let session_live = market_open || extended_hours_active(Utc::now());
                let selected_live = session_live || Market::from_symbol(&symbol).is_crypto();
                // Live bars keep the TradingView chart current; the periodic
                // fetch is a slower reconciliation pass.
                let chart_every = if source == MarketDataSource::TradingView {
                    full_bars_interval(selected_live)
                } else {
                    refresh_interval(selected_live, refresh_secs)
                };
                if last_refresh.elapsed() >= chart_every {
                    let key = (symbol.clone(), timeframe, feed);
                    let full = cache
                        .get(&key)
                        .map(|series| series.full_at.elapsed() >= full_bars_interval(selected_live))
                        .unwrap_or(true);
                    let was_ok = symbol_ok;
                    {
                        let mut market = MarketRefresh {
                            source,
                            tv: &mut tv,
                        };
                        if refresh_bars(
                            &mut market,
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
                    }
                    if was_ok != symbol_ok {
                        restart_streams(
                            &mut streams,
                            client,
                            source,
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

                let quotes_live = session_live || any_crypto(&symbol, watchlist);
                // TradingView quotes stream over the live socket; keep polling
                // only for Alpaca, plus the one-shot refreshes on selection and
                // watchlist changes.
                if source == MarketDataSource::Alpaca
                    && last_quotes.elapsed() >= quote_interval(quotes_live, quote_refresh_secs)
                {
                    let mut market = MarketRefresh {
                        source,
                        tv: &mut tv,
                    };
                    refresh_market_quotes(
                        &mut market,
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
                        if source == MarketDataSource::Alpaca && (known_invalid || !known_asset) {
                            symbol_ok = false;
                            send_symbol_not_found(updates, &symbol).await;
                            restart_streams(
                                &mut streams,
                                client,
                                source,
                                &symbol,
                                false,
                                watchlist.as_slice(),
                                &position_symbols,
                                feed,
                                updates,
                            );
                            continue;
                        }
                        symbol_ok = true;

                        let selected_live =
                            market_open || Market::from_symbol(&symbol).is_crypto();
                        let key = (symbol.clone(), timeframe, feed);
                        let mut served = false;
                        if source == MarketDataSource::Alpaca {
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
                        }

                        if !served {
                            let mut market = MarketRefresh {
                                source,
                                tv: &mut tv,
                            };
                            if refresh_bars(
                                &mut market,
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
                            last_refresh = Instant::now();
                        }

                        restart_streams(
                            &mut streams,
                            client,
                            source,
                            &symbol,
                            symbol_ok,
                            watchlist.as_slice(),
                            &position_symbols,
                            feed,
                            updates,
                        );
                        tv_live.apply(
                            updates,
                            Some(TvChartRequest {
            symbol: symbol.clone(),
            timeframe,
            extended: chart_extended,
        }),
                            &quote_symbols(&symbol, watchlist),
                            source == MarketDataSource::TradingView,
                        );
                    }
                    Ok(Command::SetChartExtended { extended }) => {
                        if extended != chart_extended {
                            chart_extended = extended;
                            tv.set_extended(extended);
                            if source == MarketDataSource::TradingView {
                                cache.clear();
                                let _ = updates
                                    .send(Update::Loading {
                                        symbol: symbol.clone(),
                                        timeframe,
                                    })
                                    .await;
                                let mut market = MarketRefresh {
                                    source,
                                    tv: &mut tv,
                                };
                                if refresh_bars(
                                    &mut market,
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
                                last_refresh = Instant::now();
                            }
                        }
                    }
                    Ok(Command::ReloadTradingViewSession { session }) => {
                        tv.set_session(session.clone());
                        tv_live.set_session(session);
                        tv_live.stop();
                        if source == MarketDataSource::TradingView {
                            cache.clear();
                            quotes.reset(feed);
                            let _ = updates
                                .send(Update::Loading {
                                    symbol: symbol.clone(),
                                    timeframe,
                                })
                                .await;
                            {
                                let mut market = MarketRefresh {
                                    source,
                                    tv: &mut tv,
                                };
                                if refresh_bars(
                                    &mut market,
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
                            }
                            {
                                let mut market = MarketRefresh {
                                    source,
                                    tv: &mut tv,
                                };
                                refresh_market_quotes(
                                    &mut market,
                                    client,
                                    updates,
                                    &mut quotes,
                                    watchlist.as_slice(),
                                    feed,
                                    market_open,
                                    &invalid_symbols,
                                )
                                .await;
                            }
                            last_refresh = Instant::now();
                            last_quotes = Instant::now();
                        }
                    }
                    Ok(Command::Refresh) => {
                        let was_ok = symbol_ok;
                        {
                            let mut market = MarketRefresh {
                                source,
                                tv: &mut tv,
                            };
                            if refresh_bars(
                                &mut market,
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
                        if was_ok != symbol_ok || positions_before != position_symbols {
                            restart_streams(
                                &mut streams,
                                client,
                                source,
                                &symbol,
                                symbol_ok,
                                watchlist.as_slice(),
                                &position_symbols,
                                feed,
                                updates,
                            );
                        }
                        {
                            let mut market = MarketRefresh {
                                source,
                                tv: &mut tv,
                            };
                            refresh_market_quotes(
                                &mut market,
                                client,
                                updates,
                                &mut quotes,
                                watchlist.as_slice(),
                                feed,
                                market_open,
                                &invalid_symbols,
                            )
                            .await;
                        }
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
                            restart_streams(
                                &mut streams,
                                client,
                                source,
                                &symbol,
                                symbol_ok,
                                watchlist.as_slice(),
                                &position_symbols,
                                feed,
                                updates,
                            );
                            let mut market = MarketRefresh {
                                source,
                                tv: &mut tv,
                            };
                            refresh_market_quotes(
                                &mut market,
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
                        let mut market = MarketRefresh {
                            source,
                            tv: &mut tv,
                        };
                        refresh_market_quotes(
                            &mut market,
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
                        tv_live.apply(
                            updates,
                            Some(TvChartRequest {
            symbol: symbol.clone(),
            timeframe,
            extended: chart_extended,
        }),
                            &quote_symbols(&symbol, watchlist),
                            source == MarketDataSource::TradingView,
                        );
                    }
                    Ok(Command::RefreshNews { symbols }) => {
                        news::refresh(client, &mut tv, updates, network, &symbols).await;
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
                            {
                                let mut market = MarketRefresh {
                                    source,
                                    tv: &mut tv,
                                };
                                if refresh_bars(
                                    &mut market,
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
                            if was_ok != symbol_ok || positions_before != position_symbols {
                                restart_streams(
                                    &mut streams,
                                    client,
                                    source,
                                    &symbol,
                                    symbol_ok,
                                    watchlist.as_slice(),
                                    &position_symbols,
                                    feed,
                                    updates,
                                );
                            }
                            {
                                let mut market = MarketRefresh {
                                    source,
                                    tv: &mut tv,
                                };
                                refresh_market_quotes(
                                    &mut market,
                                    client,
                                    updates,
                                    &mut quotes,
                                    watchlist.as_slice(),
                                    feed,
                                    market_open,
                                    &invalid_symbols,
                                )
                                .await;
                            }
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
                        market_data: next_source,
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
                        if next_source != source {
                            source = next_source;
                            cache.clear();
                            quotes.reset(feed);
                            benchmark_memory.clear();
                            streams.abort();
                            tv.reset();
                            tv_live.stop();
                            let _ = updates
                                .send(Update::Settings {
                                    feed,
                                    market_data: source,
                                })
                                .await;
                            let _ = updates
                                .send(Update::Loading {
                                    symbol: symbol.clone(),
                                    timeframe,
                                })
                                .await;
                            {
                                let mut market = MarketRefresh {
                                    source,
                                    tv: &mut tv,
                                };
                                if refresh_bars(
                                    &mut market,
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
                            }
                            restart_streams(
                                &mut streams,
                                client,
                                source,
                                &symbol,
                                symbol_ok,
                                watchlist.as_slice(),
                                &position_symbols,
                                feed,
                                updates,
                            );
                            {
                                let mut market = MarketRefresh {
                                    source,
                                    tv: &mut tv,
                                };
                                refresh_market_quotes(
                                    &mut market,
                                    client,
                                    updates,
                                    &mut quotes,
                                    watchlist.as_slice(),
                                    feed,
                                    market_open,
                                    &invalid_symbols,
                                )
                                .await;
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
                            last_benchmark = Instant::now();
                        }
                        if next_feed != feed {
                            feed = next_feed;
                            benchmark_memory.clear();
                            if source == MarketDataSource::Alpaca {
                                cache.clear();
                                quotes.reset(feed);
                                streams.abort();
                                let _ = updates
                                    .send(Update::Settings {
                                        feed,
                                        market_data: source,
                                    })
                                    .await;
                                let _ = updates
                                    .send(Update::Loading {
                                        symbol: symbol.clone(),
                                        timeframe,
                                    })
                                    .await;
                                {
                                    let mut market = MarketRefresh {
                                        source,
                                        tv: &mut tv,
                                    };
                                    if refresh_bars(
                                        &mut market,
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
                                }
                                restart_streams(
                                    &mut streams,
                                    client,
                                    source,
                                    &symbol,
                                    symbol_ok,
                                    watchlist.as_slice(),
                                    &position_symbols,
                                    feed,
                                    updates,
                                );
                                {
                                    let mut market = MarketRefresh {
                                        source,
                                        tv: &mut tv,
                                    };
                                    refresh_market_quotes(
                                        &mut market,
                                        client,
                                        updates,
                                        &mut quotes,
                                        watchlist.as_slice(),
                                        feed,
                                        market_open,
                                        &invalid_symbols,
                                    )
                                    .await;
                                }
                                last_refresh = Instant::now();
                                last_quotes = Instant::now();
                            } else {
                                let _ = updates
                                    .send(Update::Settings {
                                        feed,
                                        market_data: source,
                                    })
                                    .await;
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
