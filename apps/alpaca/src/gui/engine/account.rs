//! Account snapshots, equity history, and benchmark data.

use super::bars::equity_interval;
use super::helpers::send_auth;
use super::types::{CachedBenchmark, Snapshot, Step, Update};
use alpa_client::{AlpacaClient, BarsQuery, CachedEquity, EquityCache, EquityScope};
use alpa_domain::{
    Adjustment, BenchmarkSeries, EquityPoint, EquityRange, Feed, IntradayReporting,
    OrderStatusFilter, Symbol, Timeframe,
};
use async_channel::Sender;
use chrono::{DateTime, TimeDelta, Utc};
use std::collections::HashMap;
use std::time::Duration;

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
pub(super) async fn serve_equity(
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
pub(super) async fn serve_benchmark(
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

pub(super) fn benchmark_timeframe(raw: &str) -> Timeframe {
    match raw {
        "1Min" => Timeframe::Min1,
        "5Min" => Timeframe::Min5,
        "1H" => Timeframe::Hour1,
        _ => Timeframe::Day1,
    }
}

pub(super) async fn refresh_account(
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
