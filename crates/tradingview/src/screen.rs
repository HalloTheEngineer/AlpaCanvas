//! Public TradingView scanner queries.
//!
//! The scanner endpoint is public and unauthenticated, but it is unofficial:
//! columns and filter syntax can change without notice. Responses are mapped
//! into the provider-neutral alpa_domain screen model so another provider can
//! replace this one later.

use crate::error::{Result, TvError};
use alpa_domain::{
    FilterOp, ScreenField, ScreenFilter, ScreenProvider, ScreenQuery, ScreenResult, ScreenRow,
    ScreenValue,
};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

pub const SCANNER_URL: &str = "https://scanner.tradingview.com/america/scan";
const SCAN_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_SCAN_BYTES: usize = 2 * 1024 * 1024;
const EXCHANGES: [&str; 3] = ["NASDAQ", "NYSE", "AMEX"];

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
    let client = reqwest::Client::builder()
        .user_agent(crate::auth::USER_AGENT)
        .timeout(SCAN_TIMEOUT)
        .build()?;
    let body = scanner_request(&query);
    let started = Instant::now();
    let request = client
        .post(url)
        .header(reqwest::header::ORIGIN, "https://www.tradingview.com")
        .header(
            reqwest::header::REFERER,
            "https://www.tradingview.com/screener/",
        )
        .header(reqwest::header::ACCEPT, "application/json")
        .json(&body)
        .build()?;
    let response = client.execute(request).await?;
    let status = response.status();
    let declared = response.content_length().unwrap_or(0) as usize;
    if declared > MAX_SCAN_BYTES {
        return Err(TvError::Protocol(
            "scanner response is too large".to_string(),
        ));
    }
    let bytes = response.bytes().await?;
    let elapsed_ms = started.elapsed().as_millis() as u64;
    if bytes.len() > MAX_SCAN_BYTES {
        return Err(TvError::Protocol(
            "scanner response is too large".to_string(),
        ));
    }
    if !status.is_success() {
        return Err(TvError::Protocol(format!(
            "scanner HTTP {}: {}",
            status.as_u16(),
            String::from_utf8_lossy(&bytes)
                .chars()
                .take(160)
                .collect::<String>()
        )));
    }
    let value: Value = serde_json::from_slice(&bytes)?;
    let result = parse_result(&value)?;
    Ok(ScanResponse {
        result,
        url: url.to_string(),
        status: status.as_u16(),
        bytes: bytes.len(),
        elapsed_ms,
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
        | ScreenField::Return3M => {
            debug_assert!(false, "local-only screener field reached TradingView");
            "close"
        }
        ScreenField::Recommendation => "Recommend.All",
    }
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
