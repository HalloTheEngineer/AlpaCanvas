//! Bar loading, reconciliation, cache freshness, and polling intervals.

use super::helpers::send_auth;
use super::quotes::send_symbol_not_found;
use super::types::{
    CachedSeries, RefreshTarget, Step, Update, DISK_SAVE_SECS, FULL_BARS_CLOSED_SECS,
    FULL_BARS_SECS, INVALID_SYMBOL_SECS, REFRESH_CLOSED_SECS,
};
use crate::gui::history::MAX_LOADED_BARS;
use alpa_client::{AlpacaClient, BarKey, BarsCache, BarsQuery, Error};
use alpa_domain::{Adjustment, Bar, Feed, Symbol, Timeframe};
use async_channel::Sender;
use chrono::{DateTime, Utc};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

#[allow(clippy::too_many_arguments)]
pub(super) async fn refresh(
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
                // Keep bars loaded by a viewport backfill; a full refresh only
                // replaces the recent window.
                let mut merged = cache
                    .get(&key)
                    .map(|series| series.bars.clone())
                    .unwrap_or_default();
                merge_rest_bars(&mut merged, bars, MAX_LOADED_BARS);
                let update = merged.clone();
                cache.insert(
                    key,
                    CachedSeries {
                        bars: merged,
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
                        fallback: None,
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
                    merge_rest_bars(&mut series.bars, latest, MAX_LOADED_BARS);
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
                            fallback: None,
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

/// Whether the clock time falls inside an extended trading session.
///
/// Used for refresh cadence only; the Alpaca clock still decides whether the
/// regular session is open for account and stream behavior.
pub(super) fn extended_hours_active(now: DateTime<Utc>) -> bool {
    !matches!(
        alpa_chart::session_at(now),
        alpa_chart::MarketSession::Closed
    )
}

pub(super) fn refresh_interval(market_open: bool, refresh_secs: u64) -> Duration {
    let base = refresh_secs.max(10);
    Duration::from_secs(if market_open {
        base
    } else {
        (base * 4).max(REFRESH_CLOSED_SECS)
    })
}

pub(super) fn quote_interval(market_open: bool, quote_refresh_secs: u64) -> Duration {
    let base = quote_refresh_secs.max(5);
    Duration::from_secs(if market_open {
        base
    } else {
        (base * 4).max(120)
    })
}

pub(super) fn equity_interval(market_open: bool, refresh_secs: u64) -> Duration {
    let base = refresh_secs.max(10);
    Duration::from_secs(if market_open {
        (base * 2).max(60)
    } else {
        (base * 10).max(300)
    })
}

pub(super) fn account_interval(market_open: bool, account_refresh_secs: u64) -> Duration {
    let base = account_refresh_secs.max(5);
    Duration::from_secs(if market_open {
        base
    } else {
        (base * 4).max(60)
    })
}

pub(super) fn full_bars_interval(market_open: bool) -> Duration {
    Duration::from_secs(if market_open {
        FULL_BARS_SECS
    } else {
        FULL_BARS_CLOSED_SECS
    })
}

pub(super) fn cache_ttl(timeframe: Timeframe, market_open: bool) -> Duration {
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

pub(super) fn load_disk_series(
    disk: &BarsCache,
    key: &BarKey,
    market_open: bool,
) -> Option<(CachedSeries, DateTime<Utc>, bool)> {
    let cached = disk.load(key)?;
    // A saved series with no bars records a provider that answered with
    // nothing. Treating it as data would serve an empty chart and skip the
    // refresh that finds a fallback series.
    if cached.bars.is_empty() {
        return None;
    }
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

/// How far an overlapping close may move before a merge is read as a new
/// adjustment rather than a refreshed bar.
///
/// A split is at least 1.25x, so a re-adjusted history shows up far above
/// this; a completed session's close does not move, and a forming bar moves
/// by a fraction of a percent.
const READJUSTED_RATIO: f64 = 0.02;

/// Whether the incoming page prices the same sessions on another scale.
///
/// Providers re-adjust history after a split (and, more subtly, after a
/// dividend). Merging pre-split cached bars with post-split bars leaves a
/// phantom jump that moving averages read as a real move, so the cached
/// series is dropped instead of patched.
fn adjusted_scale_changed(series: &[Bar], updates: &[Bar]) -> bool {
    // The newest bar is still forming and may legitimately have moved.
    let completed = updates.len().saturating_sub(1);
    let mut ratios = Vec::new();
    for bar in &updates[..completed] {
        let Ok(index) = series.binary_search_by(|existing| existing.time.cmp(&bar.time)) else {
            continue;
        };
        let before = alpa_chart::to_f64(series[index].close);
        let after = alpa_chart::to_f64(bar.close);
        if before > 0.0 && after > 0.0 {
            ratios.push(after / before);
        }
    }
    if ratios.len() < 3 {
        return false;
    }
    ratios.sort_by(|left, right| left.partial_cmp(right).unwrap_or(std::cmp::Ordering::Equal));
    let median = ratios[ratios.len() / 2];
    (median - 1.0).abs() > READJUSTED_RATIO
}

pub(super) fn merge_rest_bars(series: &mut Vec<Bar>, updates: Vec<Bar>, limit: usize) {
    if adjusted_scale_changed(series, &updates) {
        // Every cached bar is on the other scale, so none of it can stay.
        series.clear();
    }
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

#[cfg(test)]
mod split_tests {
    use super::*;
    use rust_decimal::Decimal;

    fn bar(day: i64, close: i64) -> Bar {
        Bar {
            time: chrono::DateTime::from_timestamp(day * 86_400, 0).unwrap(),
            open: Decimal::from(close),
            high: Decimal::from(close + 1),
            low: Decimal::from(close - 1),
            close: Decimal::from(close),
            volume: 1_000,
            trade_count: None,
            vwap: None,
        }
    }

    fn series() -> Vec<Bar> {
        (0..6).map(|day| bar(day, 400)).collect()
    }

    #[test]
    fn a_four_to_one_split_drops_the_pre_split_bars() {
        // The provider re-adjusted a 4:1 split: the same sessions now close
        // at a quarter of the cached price.
        let mut held = series();
        let updates = (2..6).map(|day| bar(day, 100)).collect::<Vec<_>>();
        merge_rest_bars(&mut held, updates, 260);
        assert_eq!(held.len(), 4, "the cached 400s must not survive");
        assert!(held.iter().all(|bar| bar.close == Decimal::from(100)));
    }

    #[test]
    fn a_dividend_sized_correction_still_merges() {
        let mut held = series();
        let updates = (2..6).map(|day| bar(day, 398)).collect::<Vec<_>>();
        merge_rest_bars(&mut held, updates, 260);
        assert_eq!(
            held.len(),
            6,
            "a half-percent move is a refresh, not a split"
        );
    }

    #[test]
    fn a_short_overlap_is_not_enough_to_call_a_re_adjustment() {
        let mut held = series();
        let updates = vec![bar(5, 100)];
        merge_rest_bars(&mut held, updates, 260);
        assert_eq!(held.len(), 6);
    }
}
