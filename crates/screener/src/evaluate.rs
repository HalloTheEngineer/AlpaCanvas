//! Pure universe, metric, filter, and sort logic for the local screener.

use alpa_client::{MostActive, QuoteSnapshot};
use alpa_domain::{
    Bar, Fundamentals, ScreenField, ScreenFilter, ScreenProvider, ScreenQuery, ScreenResult,
    ScreenRow, ScreenSort, ScreenValue,
};
use alpa_indicators::{compute, IndicatorParams, LineRole};
use rust_decimal::prelude::ToPrimitive;
use std::cmp::Ordering;
use std::collections::HashSet;

pub const MAX_LOCAL_UNIVERSE: usize = 150;

/// Trading sessions in each trailing-return window.
const RETURN_1M_SESSIONS: usize = 21;
const RETURN_3M_SESSIONS: usize = 63;
const RETURN_6M_SESSIONS: usize = 126;
const RETURN_1Y_SESSIONS: usize = 252;

/// Whether a symbol is safe to load on the chart and scan locally.
pub fn chartable_symbol(symbol: &str) -> bool {
    let symbol = symbol.trim();
    !symbol.is_empty()
        && symbol.len() <= 16
        && symbol
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '.' | '-'))
}

/// Normalize caller symbols, drop duplicates and unsupported shapes.
pub fn clean_symbols(symbols: &[String], limit: usize) -> Vec<String> {
    let mut output = Vec::new();
    let mut seen = HashSet::new();
    for symbol in symbols {
        let symbol = symbol.trim().to_ascii_uppercase();
        if !chartable_symbol(&symbol) || !seen.insert(symbol.clone()) {
            continue;
        }
        output.push(symbol);
        if output.len() >= limit {
            break;
        }
    }
    output
}

/// The caller's symbols first, then movers, then most-active stocks,
/// deduplicated and capped so a scan stays bounded.
pub fn build_universe(
    base: &[String],
    movers: &[String],
    most_active: &[MostActive],
    limit: usize,
) -> Vec<String> {
    let mut output = Vec::new();
    let mut seen = HashSet::new();
    for symbol in base
        .iter()
        .chain(movers.iter())
        .chain(most_active.iter().map(|item| &item.symbol))
    {
        let symbol = symbol.trim().to_ascii_uppercase();
        if !chartable_symbol(&symbol) || !seen.insert(symbol.clone()) {
            continue;
        }
        output.push(symbol);
        if output.len() >= limit {
            break;
        }
    }
    output
}

/// Build one row from daily bars and an optional quote snapshot.
pub fn metrics(
    symbol: &str,
    bars: &[Bar],
    quote: Option<&QuoteSnapshot>,
    active_volume: Option<u64>,
) -> Option<ScreenRow> {
    if bars.len() < 2 {
        return None;
    }
    let last = bars.last()?;
    let previous = &bars[bars.len() - 2];
    let price = quote
        .and_then(|quote| quote.price)
        .and_then(|value| value.to_f64())
        .or_else(|| last.close.to_f64());
    let previous_close = quote
        .and_then(|quote| quote.prev_close)
        .and_then(|value| value.to_f64())
        .or_else(|| previous.close.to_f64());
    let change = match (price, previous_close) {
        (Some(price), Some(previous)) if previous > 0.0 => Some((price / previous - 1.0) * 100.0),
        _ => None,
    };
    let volume = active_volume
        .map(|volume| volume as f64)
        .or(Some(last.volume as f64));
    let average_volume = average_volume(bars, 10);
    let relative_volume = match (volume, average_volume) {
        (Some(volume), Some(average)) if average > 0.0 => Some(volume / average),
        _ => None,
    };
    let week52_high = bars
        .iter()
        .filter_map(|bar| bar.high.to_f64())
        .reduce(f64::max);
    let week52_low = bars
        .iter()
        .filter_map(|bar| bar.low.to_f64())
        .reduce(f64::min);
    let macd = IndicatorParams::Macd {
        fast: 12,
        slow: 26,
        signal: 9,
    };
    let histogram = macd_histogram(&macd, bars);
    let sma50 = last_value(&IndicatorParams::Sma { period: 50 }, bars);
    let sma200 = last_value(&IndicatorParams::Sma { period: 200 }, bars);
    Some(ScreenRow {
        symbol: symbol.to_ascii_uppercase(),
        name: String::new(),
        price,
        change,
        volume,
        market_cap: None,
        pe: None,
        dividend_yield: None,
        sector: String::new(),
        rsi: last_value(&IndicatorParams::Rsi { period: 14 }, bars),
        sma50,
        sma200,
        macd: last_value(&macd, bars),
        average_volume,
        relative_volume,
        week52_high,
        week52_low,
        macd_histogram: histogram.last().copied().flatten(),
        sma50_vs_sma200: distance(sma50, sma200),
        macd_cross_up: cross_up(&histogram),
        return_1m: trailing_return(bars, RETURN_1M_SESSIONS),
        return_3m: trailing_return(bars, RETURN_3M_SESSIONS),
        return_6m: trailing_return(bars, RETURN_6M_SESSIONS),
        return_1y: trailing_return(bars, RETURN_1Y_SESSIONS),
        excess_1m: None,
        excess_3m: None,
        excess_6m: None,
        excess_1y: None,
        recommendation: None,
        provider_id: None,
        provider_exchange: None,
    })
}

/// Trailing returns for one series at every supported window.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WindowReturns {
    pub m1: Option<f64>,
    pub m3: Option<f64>,
    pub m6: Option<f64>,
    pub y1: Option<f64>,
}

impl WindowReturns {
    /// Returns for the benchmark series, used to compute excess returns.
    pub fn from_bars(bars: &[Bar]) -> Self {
        Self {
            m1: trailing_return(bars, RETURN_1M_SESSIONS),
            m3: trailing_return(bars, RETURN_3M_SESSIONS),
            m6: trailing_return(bars, RETURN_6M_SESSIONS),
            y1: trailing_return(bars, RETURN_1Y_SESSIONS),
        }
    }
}

/// Subtract the benchmark's return from the row's, per window.
///
/// A window is only filled when both sides have a value, so a short history
/// on either side leaves the excess blank instead of reporting a bogus alpha.
pub fn apply_excess_returns(row: &mut ScreenRow, benchmark: &WindowReturns) {
    row.excess_1m = subtract(row.return_1m, benchmark.m1);
    row.excess_3m = subtract(row.return_3m, benchmark.m3);
    row.excess_6m = subtract(row.return_6m, benchmark.m6);
    row.excess_1y = subtract(row.return_1y, benchmark.y1);
}

fn subtract(value: Option<f64>, reference: Option<f64>) -> Option<f64> {
    match (value, reference) {
        (Some(value), Some(reference)) => Some(value - reference),
        _ => None,
    }
}

/// Fill a row's fundamental fields from an optional source.
///
/// Only name, market cap, P/E, dividend yield, and sector are touched, and
/// only when the source has a value. Price, volume, and every indicator stay
/// derived from bars. A row without fundamentals is left untouched.
pub fn merge_fundamentals(row: &mut ScreenRow, fundamentals: Option<&Fundamentals>) {
    let Some(fundamentals) = fundamentals else {
        return;
    };
    if row.name.is_empty() {
        if let Some(name) = fundamentals.name.as_deref() {
            row.name = name.trim().to_string();
        }
    }
    if row.market_cap.is_none() {
        row.market_cap = fundamentals.market_cap.filter(|value| value.is_finite());
    }
    if row.pe.is_none() {
        row.pe = fundamentals.pe.filter(|value| value.is_finite());
    }
    if row.dividend_yield.is_none() {
        row.dividend_yield = fundamentals
            .dividend_yield
            .filter(|value| value.is_finite());
    }
    if row.sector.is_empty() {
        if let Some(sector) = fundamentals.sector.as_deref() {
            row.sector = sector.trim().to_string();
        }
    }
}

/// Percent change from the close this many sessions back to the latest
/// close. Returns are blank when the history is too short.
fn trailing_return(bars: &[Bar], sessions: usize) -> Option<f64> {
    let latest = bars.last()?.close.to_f64()?;
    let past = bars
        .get(bars.len().checked_sub(sessions + 1)?)?
        .close
        .to_f64()?;
    if past <= 0.0 || !latest.is_finite() || !past.is_finite() {
        return None;
    }
    Some((latest / past - 1.0) * 100.0)
}

fn average_volume(bars: &[Bar], days: usize) -> Option<f64> {
    let recent = bars.iter().rev().take(days).collect::<Vec<_>>();
    if recent.is_empty() {
        return None;
    }
    let total = recent.iter().map(|bar| bar.volume as f64).sum::<f64>();
    Some(total / recent.len() as f64)
}

fn macd_histogram(params: &IndicatorParams, bars: &[Bar]) -> Vec<Option<f64>> {
    compute(params, bars)
        .lines
        .iter()
        .find(|line| line.role == LineRole::Histogram)
        .map(|line| line.values.clone())
        .unwrap_or_default()
}

/// Whether the latest value is positive and the previous one was not. A
/// positive MACD histogram means MACD sits above its signal line.
fn cross_up(histogram: &[Option<f64>]) -> Option<bool> {
    let mut values = histogram.iter().rev().filter_map(|value| *value);
    let latest = values.next()?;
    let previous = values.next()?;
    Some(latest > 0.0 && previous <= 0.0)
}

fn last_value(params: &IndicatorParams, bars: &[Bar]) -> Option<f64> {
    last_value_for(params, bars, LineRole::Main)
}

fn last_value_for(params: &IndicatorParams, bars: &[Bar], role: LineRole) -> Option<f64> {
    compute(params, bars)
        .lines
        .iter()
        .find(|line| line.role == role)
        .and_then(|line| line.values.last().copied().flatten())
}

/// Apply filters, sort, and paginate a set of local rows.
pub fn apply_query(query: &ScreenQuery, mut rows: Vec<ScreenRow>) -> ScreenResult {
    rows.retain(|row| {
        query
            .filters
            .iter()
            .all(|filter| filter_matches(row, filter))
    });
    rows.sort_by(|left, right| compare_rows(left, right, query.sort));
    let total = rows.len();
    let start = query.offset.min(total);
    let rows = rows.into_iter().skip(start).take(query.limit).collect();
    ScreenResult {
        total,
        rows,
        provider: ScreenProvider::Local,
    }
}

fn filter_matches(row: &ScreenRow, filter: &ScreenFilter) -> bool {
    if let ScreenValue::Text(text) = &filter.value {
        return match filter.field {
            ScreenField::Symbol => row.plain_symbol().eq_ignore_ascii_case(text.trim()),
            ScreenField::Sector => row.sector.eq_ignore_ascii_case(text.trim()),
            _ => false,
        };
    }
    let Some(value) = value_of(row, filter.field) else {
        return false;
    };
    match (filter.op, &filter.value) {
        (alpa_domain::FilterOp::Greater, ScreenValue::Number(target)) => value > *target,
        (alpa_domain::FilterOp::Less, ScreenValue::Number(target)) => value < *target,
        (alpa_domain::FilterOp::Between, ScreenValue::Range([low, high])) => {
            value >= *low && value <= *high
        }
        (alpa_domain::FilterOp::Equals, ScreenValue::Number(target)) => {
            let tolerance = f64::EPSILON.max(target.abs() * 1e-9);
            (value - *target).abs() <= tolerance
        }
        _ => false,
    }
}

fn value_of(row: &ScreenRow, field: ScreenField) -> Option<f64> {
    match field {
        ScreenField::Price => row.price,
        ScreenField::Change => row.change,
        ScreenField::Volume => row.volume,
        ScreenField::MarketCap => row.market_cap,
        ScreenField::Pe => row.pe,
        ScreenField::DividendYield => row.dividend_yield,
        ScreenField::Rsi => row.rsi,
        ScreenField::Sma50 => row.sma50,
        ScreenField::Sma200 => row.sma200,
        ScreenField::Macd => row.macd,
        ScreenField::AverageVolume => row.average_volume,
        ScreenField::RelativeVolume => row.relative_volume,
        ScreenField::Week52High => row.week52_high,
        ScreenField::Week52Low => row.week52_low,
        ScreenField::FromWeek52High => distance(row.price, row.week52_high),
        ScreenField::FromWeek52Low => distance(row.price, row.week52_low),
        ScreenField::PriceVsSma50 => distance(row.price, row.sma50),
        ScreenField::PriceVsSma200 => distance(row.price, row.sma200),
        ScreenField::MacdHistogram => row.macd_histogram,
        ScreenField::Sma50VsSma200 => row.sma50_vs_sma200,
        ScreenField::MacdCrossUp => row.macd_cross_up.map(|flag| if flag { 1.0 } else { 0.0 }),
        ScreenField::Return1M => row.return_1m,
        ScreenField::Return3M => row.return_3m,
        ScreenField::Return6M => row.return_6m,
        ScreenField::Return1Y => row.return_1y,
        ScreenField::Excess1M => row.excess_1m,
        ScreenField::Excess3M => row.excess_3m,
        ScreenField::Excess6M => row.excess_6m,
        ScreenField::Excess1Y => row.excess_1y,
        ScreenField::Recommendation => row.recommendation,
        ScreenField::Symbol | ScreenField::Name | ScreenField::Sector => None,
    }
}

fn distance(value: Option<f64>, reference: Option<f64>) -> Option<f64> {
    match (value, reference) {
        (Some(value), Some(reference)) if reference > 0.0 => {
            Some((value / reference - 1.0) * 100.0)
        }
        _ => None,
    }
}

fn compare_rows(left: &ScreenRow, right: &ScreenRow, sort: ScreenSort) -> Ordering {
    let ordering = match sort.field {
        ScreenField::Symbol => left.plain_symbol().cmp(right.plain_symbol()),
        ScreenField::Name => left.name.cmp(&right.name),
        ScreenField::Sector => left.sector.cmp(&right.sector),
        field => match (value_of(left, field), value_of(right, field)) {
            (Some(left), Some(right)) => {
                let ordering = left.partial_cmp(&right).unwrap_or(Ordering::Equal);
                if sort.descending {
                    ordering.reverse()
                } else {
                    ordering
                }
            }
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        },
    };
    let ordering = if sort.descending
        && matches!(
            sort.field,
            ScreenField::Symbol | ScreenField::Name | ScreenField::Sector
        ) {
        ordering.reverse()
    } else {
        ordering
    };
    ordering.then_with(|| left.plain_symbol().cmp(right.plain_symbol()))
}

#[cfg(test)]
mod tests;
