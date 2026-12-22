//! Public TradingView scanner queries.
//!
//! The scanner endpoint is public and unauthenticated, but it is unofficial:
//! columns and filter syntax can change without notice. Responses are mapped
//! into the provider-neutral alpa_domain screen model so another provider can
//! replace this one later.

use crate::error::{Result, TvError};
use alpa_domain::{
    FilterOp, Fundamentals, FundamentalsMap, ScreenField, ScreenFilter, ScreenProvider,
    ScreenQuery, ScreenResult, ScreenRow, ScreenValue,
};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

pub const SCANNER_URL: &str = "https://scanner.tradingview.com/america/scan";
const MAX_SCAN_BYTES: usize = 2 * 1024 * 1024;
const EXCHANGES: [&str; 3] = ["NASDAQ", "NYSE", "AMEX"];

/// Symbols per fundamentals request. The scanner rejects very long symbol
/// lists, so the join runs in bounded chunks.
pub const FUNDAMENTALS_CHUNK: usize = 100;
/// Most symbols one fundamentals join will ask about.
pub const FUNDAMENTALS_MAX_SYMBOLS: usize = 150;

/// Fundamental columns for the local screener join, in response order.
const FUNDAMENTALS_COLUMNS: [&str; 5] = [
    "description",
    "market_cap_basic",
    "price_earnings_ttm",
    "dividend_yield_recent",
    "sector",
];

/// Scanner columns, in the same order as the response data array.
const COLUMNS: [&str; 18] = [
    "name",
    "description",
    "close",
    "change",
    "volume",
    "market_cap_basic",
    "price_earnings_ttm",
    "dividend_yield_recent",
    "sector",
    "RSI",
    "SMA50",
    "SMA200",
    "MACD.macd",
    "Recommend.All",
    "average_volume_10d_calc",
    "relative_volume_10d_calc",
    "price_52_week_high",
    "price_52_week_low",
];

/// A scan result plus transport metadata for the developer network panel.
#[derive(Debug, Clone)]
pub struct ScanResponse {
    pub result: ScreenResult,
    pub url: String,
    pub status: u16,
    pub bytes: usize,
    pub elapsed_ms: u64,
}

/// Run a screen against TradingView's public scanner.
pub async fn scan(query: &ScreenQuery) -> Result<ScanResponse> {
    scan_url(SCANNER_URL, query).await
}

/// Run a screen against an explicit URL. Used by tests with a local server.
pub async fn scan_url(url: &str, query: &ScreenQuery) -> Result<ScanResponse> {
    let query = query.clone().normalize();
    query
        .validate_for(ScreenProvider::TradingView)
        .map_err(TvError::Protocol)?;
    let body = scanner_request(&query);
    let posted = crate::scanner::post(url, &body, MAX_SCAN_BYTES).await?;
    let result = parse_result(&posted.value)?;
    Ok(ScanResponse {
        result,
        url: url.to_string(),
        status: posted.status,
        bytes: posted.bytes,
        elapsed_ms: posted.elapsed_ms,
    })
}

/// Build the scanner JSON request. Exposed for tests.
pub fn scanner_request(query: &ScreenQuery) -> Value {
    let mut filters = vec![
        json!({
            "left": "exchange",
            "operation": "in_range",
            "right": EXCHANGES,
        }),
        // Keep ordinary stocks and ADRs, but drop preferreds and depositary shares.
        json!({
            "left": "type",
            "operation": "in_range",
            "right": ["stock", "dr"],
        }),
        json!({
            "left": "typespecs",
            "operation": "has_none_of",
            "right": ["preferred"],
        }),
    ];
    for filter in &query.filters {
        filters.push(scanner_filter(filter));
    }
    json!({
        "filter": filters,
        "options": { "lang": "en" },
        "markets": ["america"],
        "columns": COLUMNS,
        "sort": {
            "sortBy": column(query.sort.field),
            "sortOrder": if query.sort.descending { "desc" } else { "asc" },
        },
        "range": [query.offset, query.offset.saturating_add(query.limit)],
    })
}

fn scanner_filter(filter: &ScreenFilter) -> Value {
    let operation = match filter.op {
        FilterOp::Greater => "greater",
        FilterOp::Less => "less",
        FilterOp::Between => "in_range",
        FilterOp::Equals => "equal",
    };
    let right = match &filter.value {
        ScreenValue::Number(value) => json!(value),
        ScreenValue::Text(value) => json!(value.trim()),
        ScreenValue::Range([low, high]) => json!([low, high]),
    };
    json!({
        "left": column(filter.field),
        "operation": operation,
        "right": right,
    })
}

fn column(field: ScreenField) -> &'static str {
    match field {
        ScreenField::Symbol => "name",
        ScreenField::Name => "description",
        ScreenField::Price => "close",
        ScreenField::Change => "change",
        ScreenField::Volume => "volume",
        ScreenField::MarketCap => "market_cap_basic",
        ScreenField::Pe => "price_earnings_ttm",
        ScreenField::DividendYield => "dividend_yield_recent",
        ScreenField::Sector => "sector",
        ScreenField::Rsi => "RSI",
        ScreenField::Sma50 => "SMA50",
        ScreenField::Sma200 => "SMA200",
        ScreenField::Macd => "MACD.macd",
        ScreenField::AverageVolume => "average_volume_10d_calc",
        ScreenField::RelativeVolume => "relative_volume_10d_calc",
        ScreenField::Week52High => "price_52_week_high",
        ScreenField::Week52Low => "price_52_week_low",
        ScreenField::FromWeek52High
        | ScreenField::FromWeek52Low
        | ScreenField::PriceVsSma50
        | ScreenField::PriceVsSma200
        | ScreenField::MacdHistogram
        | ScreenField::Sma50VsSma200
        | ScreenField::MacdCrossUp
        | ScreenField::Return1M
        | ScreenField::Return3M
        | ScreenField::Return6M
        | ScreenField::Return1Y
        | ScreenField::Excess1M
        | ScreenField::Excess3M
        | ScreenField::Excess6M
        | ScreenField::Excess1Y => {
            debug_assert!(false, "local-only screener field reached TradingView");
            "close"
        }
        ScreenField::Recommendation => "Recommend.All",
    }
}

/// Look up fundamentals for locally computed screener rows.
///
/// Only the requested symbols are returned, keyed by plain symbol. Symbols
/// the scanner does not know are simply absent from the map, and a symbol
/// list larger than [`FUNDAMENTALS_MAX_SYMBOLS`] is truncated.
pub async fn fundamentals_for(symbols: &[String]) -> Result<FundamentalsMap> {
    fundamentals_for_url(SCANNER_URL, symbols).await
}

/// Fundamentals join against an explicit URL. Used by tests.
pub async fn fundamentals_for_url(url: &str, symbols: &[String]) -> Result<FundamentalsMap> {
    let mut wanted = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for symbol in symbols {
        let symbol = symbol.trim().to_ascii_uppercase();
        if symbol.is_empty()
            || !symbol.chars().all(|character| {
                character.is_ascii_alphanumeric() || matches!(character, '.' | '-')
            })
            || !seen.insert(symbol.clone())
        {
            continue;
        }
        wanted.push(symbol);
        if wanted.len() >= FUNDAMENTALS_MAX_SYMBOLS {
            break;
        }
    }
    let mut map = FundamentalsMap::new();
    if wanted.is_empty() {
        return Ok(map);
    }
    let client = crate::scanner::client()?;
    for chunk in wanted.chunks(FUNDAMENTALS_CHUNK) {
        let posted =
            crate::scanner::post_with(&client, url, &fundamentals_request(chunk), MAX_SCAN_BYTES)
                .await?;
        map.extend(parse_fundamentals(&posted.value));
    }
    Ok(map)
}

/// Build the scanner request for a fundamentals join. Exposed for tests.
pub fn fundamentals_request(symbols: &[String]) -> Value {
    json!({
        "filter": [
            {
                "left": "name",
                "operation": "in_range",
                "right": symbols,
            },
            {
                "left": "exchange",
                "operation": "in_range",
                "right": EXCHANGES,
            },
        ],
        "options": { "lang": "en" },
        "markets": ["america"],
        "columns": FUNDAMENTALS_COLUMNS,
        "sort": { "sortBy": "market_cap_basic", "sortOrder": "desc" },
        "range": [0, symbols.len()],
    })
}

/// Map a fundamentals response into a symbol-keyed map. Rows without a
/// symbol and empty payloads are skipped.
pub fn parse_fundamentals(value: &Value) -> FundamentalsMap {
    let mut map = FundamentalsMap::new();
    let Some(rows) = value.get("data").and_then(Value::as_array) else {
        return map;
    };
    for row in rows {
        let Some(qualified) = row.get("s").and_then(Value::as_str) else {
            continue;
        };
        let symbol = qualified
            .rsplit(':')
            .next()
            .map(str::to_ascii_uppercase)
            .unwrap_or_default();
        if symbol.is_empty() {
            continue;
        }
        let data = row.get("d").and_then(Value::as_array);
        let cell = |index: usize| data.and_then(|data| data.get(index));
        let fundamentals = Fundamentals {
            name: cell(0).and_then(text_value),
            market_cap: cell(1).and_then(number_value),
            pe: cell(2).and_then(number_value),
            dividend_yield: cell(3).and_then(number_value),
            sector: cell(4).and_then(text_value),
        }
        .clean();
        if fundamentals.is_empty() {
            continue;
        }
        map.insert(symbol, fundamentals);
    }
    map
}

/// Scanner columns for the watchlist's exact-symbol metric snapshot.
const METRIC_COLUMNS: [&str; 17] = [
    "name",
    "description",
    "close",
    "change",
    "volume",
    "market_cap_basic",
    "RSI",
    "SMA50",
    "SMA200",
    "MACD.macd",
    "MACD.signal",
    "average_volume_10d_calc",
    "relative_volume_10d_calc",
    "Perf.1M",
    "Perf.3M",
    "Perf.6M",
    "Perf.Y",
];

/// Load metrics for only the requested watchlist symbols. Plain tickers use
/// the same primary-US-listing resolution as custom heatmaps; qualified
/// tickers keep their exchange and crypto pairs use TradingView's CRYPTO
/// symbols. Missing listings are absent rather than replaced with another
/// provider's data.
pub async fn metrics_for(symbols: &[String]) -> Result<ScanResponse> {
    metrics_for_url(crate::heatmap::HEATMAP_URL, symbols).await
}

/// Explicit-url form used by offline tests.
pub async fn metrics_for_url(url: &str, symbols: &[String]) -> Result<ScanResponse> {
    let requested = crate::heatmap::requested_symbols(symbols);
    if requested.is_empty() {
        return Ok(ScanResponse {
            result: ScreenResult {
                total: 0,
                rows: Vec::new(),
                provider: ScreenProvider::TradingView,
            },
            url: url.to_string(),
            status: 200,
            bytes: 0,
            elapsed_ms: 0,
        });
    }

    let mut aliases = HashMap::new();
    let mut plain = Vec::new();
    let mut resolved = Vec::new();
    for symbol in requested {
        if symbol.contains(':') {
            aliases.insert(symbol.to_ascii_uppercase(), symbol.clone());
            resolved.push(symbol);
        } else if alpa_domain::Market::from_symbol(&symbol).is_crypto() {
            let qualified = format!("CRYPTO:{}", symbol.replace('/', ""));
            aliases.insert(qualified.to_ascii_uppercase(), symbol);
            resolved.push(qualified);
        } else {
            plain.push(symbol);
        }
    }

    let mut status = 200;
    let mut bytes = 0;
    let mut elapsed_ms = 0;
    if !plain.is_empty() {
        let posted = crate::scanner::post(
            url,
            &crate::heatmap::resolve_request(&plain),
            MAX_SCAN_BYTES,
        )
        .await?;
        status = posted.status;
        bytes += posted.bytes;
        elapsed_ms += posted.elapsed_ms;
        let mapping = crate::heatmap::resolve_plain(&posted.value, &plain);
        for symbol in plain {
            if let Some(found) = mapping.get(&symbol) {
                aliases.insert(found.to_ascii_uppercase(), symbol);
                resolved.push(found.clone());
            }
        }
    }
    let mut seen = HashSet::new();
    resolved.retain(|symbol| seen.insert(symbol.clone()));

    let mut rows = Vec::new();
    for chunk in resolved.chunks(crate::heatmap::TICKERS_CHUNK) {
        let posted = crate::scanner::post(url, &metrics_request(chunk), MAX_SCAN_BYTES).await?;
        status = posted.status;
        bytes += posted.bytes;
        elapsed_ms += posted.elapsed_ms;
        for mut row in parse_metrics(&posted.value) {
            let key = row.symbol.to_ascii_uppercase();
            let Some(original) = aliases.get(&key) else {
                continue;
            };
            row.symbol = original.clone();
            rows.push(row);
        }
    }
    let total = rows.len();
    Ok(ScanResponse {
        result: ScreenResult {
            total,
            rows,
            provider: ScreenProvider::TradingView,
        },
        url: url.to_string(),
        status,
        bytes,
        elapsed_ms,
    })
}

/// Build an exact-ticker scanner request. Exposed for request-schema tests.
pub fn metrics_request(tickers: &[String]) -> Value {
    json!({
        "filter": [],
        "options": { "lang": "en" },
        "markets": [],
        "symbols": {
            "symbolset": [],
            "query": { "types": [] },
            "tickers": tickers,
        },
        "columns": METRIC_COLUMNS,
        "sort": { "sortBy": "name", "sortOrder": "asc" },
        "range": [0, tickers.len().max(1)],
    })
}

fn parse_metrics(value: &Value) -> Vec<ScreenRow> {
    value
        .get("data")
        .and_then(Value::as_array)
        .map(|rows| rows.iter().filter_map(parse_metric_row).collect())
        .unwrap_or_default()
}

fn parse_metric_row(value: &Value) -> Option<ScreenRow> {
    let symbol = value
        .get("s")
        .and_then(Value::as_str)
        .filter(|symbol| !symbol.is_empty())?
        .to_string();
    let data = value.get("d").and_then(Value::as_array);
    let cell = |index: usize| data.and_then(|data| data.get(index));
    let macd = cell(9).and_then(number_value);
    let signal = cell(10).and_then(number_value);
    let macd_histogram = match (macd, signal) {
        (Some(macd), Some(signal)) => Some(macd - signal),
        _ => None,
    };
    Some(ScreenRow {
        symbol,
        name: cell(1).and_then(text_value).unwrap_or_default(),
        price: cell(2).and_then(number_value),
        change: cell(3).and_then(number_value),
        volume: cell(4).and_then(number_value),
        market_cap: cell(5).and_then(number_value),
        rsi: cell(6).and_then(number_value),
        sma50: cell(7).and_then(number_value),
        sma200: cell(8).and_then(number_value),
        macd,
        macd_histogram,
        average_volume: cell(11).and_then(number_value),
        relative_volume: cell(12).and_then(number_value),
        return_1m: cell(13).and_then(number_value),
        return_3m: cell(14).and_then(number_value),
        return_6m: cell(15).and_then(number_value),
        return_1y: cell(16).and_then(number_value),
        ..ScreenRow::default()
    })
}

fn parse_result(value: &Value) -> Result<ScreenResult> {
    let total = value
        .get("totalCount")
        .and_then(Value::as_u64)
        .unwrap_or_default() as usize;
    let rows = value
        .get("data")
        .and_then(Value::as_array)
        .map(|data| data.iter().filter_map(parse_row).collect())
        .unwrap_or_default();
    Ok(ScreenResult {
        total,
        rows,
        provider: alpa_domain::ScreenProvider::TradingView,
    })
}

fn parse_row(value: &Value) -> Option<ScreenRow> {
    let symbol = value
        .get("s")
        .and_then(Value::as_str)
        .filter(|symbol| !symbol.is_empty())?
        .to_string();
    let data = value.get("d").and_then(Value::as_array);
    let cell = |index: usize| data.and_then(|data| data.get(index));
    Some(ScreenRow {
        symbol,
        name: cell(1).and_then(text_value).unwrap_or_default(),
        price: cell(2).and_then(number_value),
        change: cell(3).and_then(number_value),
        volume: cell(4).and_then(number_value),
        market_cap: cell(5).and_then(number_value),
        pe: cell(6).and_then(number_value),
        dividend_yield: cell(7).and_then(number_value),
        sector: cell(8).and_then(text_value).unwrap_or_default(),
        rsi: cell(9).and_then(number_value),
        sma50: cell(10).and_then(number_value),
        sma200: cell(11).and_then(number_value),
        macd: cell(12).and_then(number_value),
        recommendation: cell(13).and_then(number_value),
        average_volume: cell(14).and_then(number_value),
        relative_volume: cell(15).and_then(number_value),
        week52_high: cell(16).and_then(number_value),
        week52_low: cell(17).and_then(number_value),
        ..ScreenRow::default()
    })
}

fn number_value(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str().and_then(|value| value.parse().ok()))
        .filter(|value| value.is_finite())
}

fn text_value(value: &Value) -> Option<String> {
    value.as_str().map(str::to_string)
}

#[cfg(test)]
mod tests;
