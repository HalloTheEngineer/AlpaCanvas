//! Pure universe, metric, filter, and sort logic for the local screener.

use alpa_client::{MostActive, QuoteSnapshot};
use alpa_domain::{
    Bar, ScreenField, ScreenFilter, ScreenProvider, ScreenQuery, ScreenResult, ScreenRow,
    ScreenSort, ScreenValue,
};
use alpa_indicators::{compute, IndicatorParams, LineRole};
use rust_decimal::prelude::ToPrimitive;
use std::cmp::Ordering;
use std::collections::HashSet;

pub const MAX_LOCAL_UNIVERSE: usize = 150;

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
        sma50: last_value(&IndicatorParams::Sma { period: 50 }, bars),
        sma200: last_value(&IndicatorParams::Sma { period: 200 }, bars),
        macd: last_value(&macd, bars),
        average_volume,
        relative_volume,
        week52_high,
        week52_low,
        macd_histogram: last_value_for(&macd, bars, LineRole::Histogram),
        recommendation: None,
    })
}

fn average_volume(bars: &[Bar], days: usize) -> Option<f64> {
    let recent = bars.iter().rev().take(days).collect::<Vec<_>>();
    if recent.is_empty() {
        return None;
    }
    let total = recent.iter().map(|bar| bar.volume as f64).sum::<f64>();
    Some(total / recent.len() as f64)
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
        ScreenField::PriceVsSma50 => distance(row.price, row.sma50),
        ScreenField::PriceVsSma200 => distance(row.price, row.sma200),
        ScreenField::MacdHistogram => row.macd_histogram,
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
mod tests {
    use super::*;
    use alpa_domain::FilterOp;
    use chrono::{TimeDelta, Utc};
    use rust_decimal::Decimal;

    fn bar(close: i64, volume: u64) -> Bar {
        Bar {
            time: Utc::now() - TimeDelta::days(1),
            open: Decimal::from(close),
            high: Decimal::from(close),
            low: Decimal::from(close),
            close: Decimal::from(close),
            volume,
            trade_count: None,
            vwap: None,
        }
    }

    fn row(symbol: &str, price: f64, change: f64, volume: f64, rsi: f64) -> ScreenRow {
        ScreenRow {
            symbol: symbol.to_string(),
            name: symbol.to_string(),
            price: Some(price),
            change: Some(change),
            volume: Some(volume),
            market_cap: None,
            pe: None,
            dividend_yield: None,
            sector: String::new(),
            rsi: Some(rsi),
            sma50: None,
            sma200: None,
            macd: None,
            average_volume: None,
            relative_volume: None,
            week52_high: None,
            week52_low: None,
            macd_histogram: None,
            recommendation: None,
        }
    }

    #[test]
    fn universe_prefers_caller_symbols_and_dedupes() {
        let most = vec![
            MostActive {
                symbol: "AAPL".to_string(),
                volume: 10,
                trade_count: 1,
            },
            MostActive {
                symbol: "BRK.B".to_string(),
                volume: 9,
                trade_count: 1,
            },
            MostActive {
                symbol: "BTC/USD".to_string(),
                volume: 8,
                trade_count: 1,
            },
        ];
        let movers = vec!["NVDA".to_string(), "msft".to_string()];
        let base = vec!["MSFT".to_string(), "aapl".to_string()];
        let universe = build_universe(&base, &movers, &most, 4);
        assert_eq!(universe, vec!["MSFT", "AAPL", "NVDA", "BRK.B"]);
    }

    #[test]
    fn chartable_rejects_pairs_and_odd_symbols() {
        assert!(chartable_symbol("AAPL"));
        assert!(chartable_symbol("BRK.B"));
        assert!(!chartable_symbol("BTC/USD"));
        assert!(!chartable_symbol(""));
        assert!(!chartable_symbol("^.SPX"));
        assert!(!chartable_symbol(&"X".repeat(20)));
    }

    #[test]
    fn filters_sort_and_paginate() {
        let query = ScreenQuery {
            filters: vec![
                ScreenFilter {
                    field: ScreenField::Price,
                    op: FilterOp::Greater,
                    value: ScreenValue::number(10.0),
                },
                ScreenFilter {
                    field: ScreenField::Rsi,
                    op: FilterOp::Less,
                    value: ScreenValue::number(60.0),
                },
            ],
            sort: ScreenSort {
                field: ScreenField::Price,
                descending: true,
            },
            limit: 1,
            offset: 1,
        };
        let rows = vec![
            row("LOW", 5.0, 1.0, 100.0, 40.0),
            row("AAA", 20.0, 1.0, 300.0, 30.0),
            row("BBB", 30.0, 1.0, 200.0, 50.0),
            row("CCC", 40.0, 1.0, 100.0, 70.0),
        ];
        let result = apply_query(&query, rows);
        assert_eq!(result.provider, ScreenProvider::Local);
        assert_eq!(result.total, 2);
        assert_eq!(result.rows.len(), 1);
        assert_eq!(result.rows[0].symbol, "AAA");
    }

    #[test]
    fn text_filter_matches_plain_symbols() {
        let filter = ScreenFilter {
            field: ScreenField::Symbol,
            op: FilterOp::Equals,
            value: ScreenValue::text("aapl"),
        };
        assert!(filter_matches(
            &row("NASDAQ:AAPL", 10.0, 0.0, 0.0, 50.0),
            &filter
        ));
        assert!(!filter_matches(
            &row("NASDAQ:MSFT", 10.0, 0.0, 0.0, 50.0),
            &filter
        ));
    }

    #[test]
    fn metrics_use_bars_and_quote_snapshot() {
        let bars = (1..=210).map(|close| bar(close, 1_000)).collect::<Vec<_>>();
        let quote = QuoteSnapshot {
            price: Some(Decimal::from(210)),
            prev_close: Some(Decimal::from(209)),
        };
        let row = metrics("aapl", &bars, Some(&quote), Some(5_000)).unwrap();
        assert_eq!(row.symbol, "AAPL");
        assert_eq!(row.price, Some(210.0));
        assert_eq!(row.volume, Some(5_000.0));
        let change = row.change.unwrap();
        assert!((change - (1.0 / 209.0 * 100.0)).abs() < 1e-9);
        assert_eq!(row.rsi, Some(100.0));
        assert_eq!(row.sma50, Some((161..=210).sum::<i64>() as f64 / 50.0));
        assert_eq!(row.sma200, Some((11..=210).sum::<i64>() as f64 / 200.0));
        assert!(row.macd.is_some());
        assert!(row.macd_histogram.is_some());
        assert_eq!(row.average_volume, Some(1_000.0));
        assert_eq!(row.relative_volume, Some(5.0));
        assert_eq!(row.week52_high, Some(210.0));
        assert_eq!(row.week52_low, Some(1.0));
        assert_eq!(value_of(&row, ScreenField::FromWeek52High), Some(0.0));
        assert!(value_of(&row, ScreenField::PriceVsSma50).is_some());
        assert!(row.market_cap.is_none());
        assert!(row.sector.is_empty());
    }

    #[test]
    fn metrics_fall_back_to_bars_without_a_quote() {
        let bars = (1..=30).map(|close| bar(close, 10)).collect::<Vec<_>>();
        let row = metrics("MSFT", &bars, None, None).unwrap();
        assert_eq!(row.price, Some(30.0));
        assert_eq!(row.volume, Some(10.0));
        assert!(row.change.is_some());
        assert!(row.sma50.is_none());
    }

    #[test]
    fn derived_filters_use_price_vs_sma_and_histogram() {
        let mut strong = row("AAA", 120.0, 2.0, 300.0, 60.0);
        strong.sma50 = Some(100.0);
        strong.macd_histogram = Some(0.8);
        let mut weak = row("BBB", 80.0, -2.0, 100.0, 40.0);
        weak.sma50 = Some(100.0);
        weak.macd_histogram = Some(-0.4);
        let above_sma = ScreenFilter {
            field: ScreenField::PriceVsSma50,
            op: FilterOp::Greater,
            value: ScreenValue::number(0.0),
        };
        let positive_hist = ScreenFilter {
            field: ScreenField::MacdHistogram,
            op: FilterOp::Greater,
            value: ScreenValue::number(0.0),
        };
        assert!(filter_matches(&strong, &above_sma));
        assert!(!filter_matches(&weak, &above_sma));
        assert!(filter_matches(&strong, &positive_hist));
        assert!(!filter_matches(&weak, &positive_hist));
    }

    #[test]
    fn missing_values_sort_last() {
        let mut rows = vec![
            row("A", 1.0, 0.0, 0.0, 50.0),
            ScreenRow {
                symbol: "B".to_string(),
                price: None,
                ..row("B", 0.0, 0.0, 0.0, 50.0)
            },
            row("C", 3.0, 0.0, 0.0, 50.0),
        ];
        let query = ScreenQuery {
            sort: ScreenSort {
                field: ScreenField::Price,
                descending: true,
            },
            ..ScreenQuery::default()
        };
        rows = apply_query(&query, rows).rows;
        assert_eq!(rows[0].symbol, "C");
        assert_eq!(rows[1].symbol, "A");
        assert_eq!(rows[2].symbol, "B");
    }
}
