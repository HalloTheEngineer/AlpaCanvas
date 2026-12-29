//! The daily bars behind the technical line, and their arithmetic.
//!
//! The series follows the chart's provider, so the block describes the
//! candles on screen; Alpaca is the fallback and the source when the chart
//! is drawn from it.

use super::Pivots;
use super::Session;
use alpa_client::{BarKey, BarsCache, BarsQuery};
use alpa_domain::{Adjustment, Bar, Feed, Symbol, Timeframe};
use chrono::{DateTime, Datelike, Duration, Utc};
use std::collections::HashMap;

/// Daily bars read per symbol: enough for a 52-week range and the averages.
pub(super) const BAR_LIMIT: u32 = 260;

pub(super) struct Tech {
    pub(super) day: Option<f64>,
    pub(super) return_1m: Option<f64>,
    pub(super) low_52w: Option<f64>,
    pub(super) high_52w: Option<f64>,
    pub(super) rsi: Option<f64>,
    pub(super) rel_vol: Option<f64>,
    pub(super) vs_sma50: Option<f64>,
    pub(super) vs_sma200: Option<f64>,
}

pub(super) async fn technical_rows(
    client: &dyn alpa_client::MarketData,
    symbols: &[String],
    feed: Feed,
    cache: &BarsCache,
) -> HashMap<String, Tech> {
    if symbols.is_empty() {
        return HashMap::new();
    }
    let universe = alpa_screener::LocalUniverse {
        symbols: symbols.to_vec(),
        most_active: Vec::new(),
        notice: None,
    };
    let query = alpa_domain::ScreenQuery {
        filters: Vec::new(),
        sort: alpa_domain::ScreenSort {
            field: alpa_domain::ScreenField::Symbol,
            descending: false,
        },
        limit: symbols.len(),
        offset: 0,
    };
    let Ok(scan) = alpa_screener::scan_universe(
        client,
        &query,
        &universe,
        feed,
        &alpa_domain::FundamentalsMap::new(),
        false,
        Some(cache),
    )
    .await
    else {
        return HashMap::new();
    };
    scan.result
        .rows
        .iter()
        .map(|row| {
            let vs = |sma: Option<f64>| match (row.price, sma) {
                (Some(price), Some(sma)) if sma > 0.0 => Some((price / sma - 1.0) * 100.0),
                _ => None,
            };
            (
                row.plain_symbol().to_ascii_uppercase(),
                Tech {
                    day: row.change,
                    return_1m: row.return_1m,
                    low_52w: row.week52_low,
                    high_52w: row.week52_high,
                    rsi: row.rsi,
                    rel_vol: row.relative_volume,
                    vs_sma50: vs(row.sma50),
                    vs_sma200: vs(row.sma200),
                },
            )
        })
        .collect()
}

/// One row of technicals from a series already in hand.
pub(super) fn tech_from_bars(symbol: &str, bars: &[Bar]) -> Option<Tech> {
    let row = alpa_screener::metrics(symbol, bars, None, None)?;
    let vs = |sma: Option<f64>| match (row.price, sma) {
        (Some(price), Some(sma)) if sma > 0.0 => Some((price / sma - 1.0) * 100.0),
        _ => None,
    };
    Some(Tech {
        day: row.change,
        return_1m: row.return_1m,
        low_52w: row.week52_low,
        high_52w: row.week52_high,
        rsi: row.rsi,
        rel_vol: row.relative_volume,
        vs_sma50: vs(row.sma50),
        vs_sma200: vs(row.sma200),
    })
}

/// The session a fresh daily series must reach: today once its close is in,
/// and the previous trading day while today's session is still running.
pub(super) fn last_completed_session(
    today: chrono::NaiveDate,
    session: Session,
) -> chrono::NaiveDate {
    use chrono::Timelike;
    let mut day = today - Duration::days(1);
    let closed_today = session == Session::Closed
        && alpa_chart::et_clock(Utc::now()).hour() >= 16
        && alpa_domain::calendar::is_trading_day(today);
    if closed_today {
        return today;
    }
    for _ in 0..10 {
        if alpa_domain::calendar::is_trading_day(day) {
            return day;
        }
        day -= Duration::days(1);
    }
    today
}

/// Daily bars for the whole list: fresh cache hits, then one batched fetch.
///
/// Freshness matters more than the network here: a cached series from an older
/// session would report yesterday's change as today's. The window is the one
/// the screener uses for the same data.
pub(super) async fn load_bars(
    client: &dyn alpa_client::MarketData,
    cache: &BarsCache,
    symbols: &[String],
    feed: Feed,
    now: DateTime<Utc>,
) -> HashMap<String, Vec<Bar>> {
    let query = BarsQuery::recent(Timeframe::Day1, BAR_LIMIT, feed);
    let mut series = HashMap::new();
    let mut missing = Vec::new();
    for symbol in symbols {
        let key = BarKey::new(symbol, query.timeframe, query.feed, Adjustment::All);
        match cache.load(&key) {
            Some(cached)
                if cached.bars.len() >= 2
                    && now
                        .signed_duration_since(cached.fetched_at)
                        .to_std()
                        .is_ok_and(|age| age <= alpa_screener::CACHE_TTL) =>
            {
                // A cache hit can hold the chart's longer history; only the
                // window this build asked for is used.
                let limit = query.limit as usize;
                let start = cached.bars.len().saturating_sub(limit);
                series.insert(symbol.clone(), cached.bars[start..].to_vec());
            }
            _ => missing.push(Symbol::from(symbol.as_str())),
        }
    }
    if missing.is_empty() {
        return series;
    }
    let Ok(fetched) = client.bars_multi(&missing, &query).await else {
        return series;
    };
    for (symbol, bars) in fetched {
        if bars.is_empty() {
            continue;
        }
        let key = BarKey::new(&symbol, query.timeframe, query.feed, Adjustment::All);
        if let Err(error) = cache.save(&key, &bars, Utc::now()) {
            tracing::debug!(%error, %symbol, "bars cache write failed");
        }
        series.insert(symbol.to_ascii_uppercase(), bars);
    }
    series
}

pub(super) fn week_change(bars: &[Bar]) -> Option<f64> {
    let last = close(bars.last()?)?;
    let base = close(bars.iter().rev().nth(5)?)?;
    (base > 0.0).then_some((last / base - 1.0) * 100.0)
}

/// Year to date: the last close of the previous year against the newest close.
///
/// A series that does not reach back that far has no year-to-date figure; its
/// first bar is the listing, not January, and calling it YTD would overstate.
pub(super) fn ytd_change(bars: &[Bar], now: DateTime<Utc>) -> Option<f64> {
    let year = alpa_chart::et_date(now).year();
    let base = bars
        .iter()
        .rev()
        .find(|bar| alpa_chart::et_date(bar.time).year() < year)
        .and_then(close)?;
    let last = close(bars.last()?)?;
    (base > 0.0).then_some((last / base - 1.0) * 100.0)
}

/// Classic floor-trader pivots from the last completed session.
pub(super) fn pivots(bars: &[Bar], now: DateTime<Utc>) -> Option<Pivots> {
    let today = alpa_chart::et_date(now);
    let session = bars
        .iter()
        .rev()
        .find(|bar| alpa_chart::et_date(bar.time) < today)?;
    let high = f64::try_from(session.high).ok()?;
    let low = f64::try_from(session.low).ok()?;
    let last = close(session)?;
    let pivot = (high + low + last) / 3.0;
    Some(Pivots {
        s1: 2.0 * pivot - high,
        s2: pivot - (high - low),
        r1: 2.0 * pivot - low,
        r2: pivot + (high - low),
    })
}

pub(super) fn close(bar: &Bar) -> Option<f64> {
    f64::try_from(bar.close).ok()
}
