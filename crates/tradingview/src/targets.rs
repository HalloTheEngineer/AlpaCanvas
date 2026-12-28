//! Analyst consensus from the public scanner.
//!
//! TradingView publishes average and median price targets and the count of
//! analysts behind them on the same unofficial scanner the screener uses. The
//! values are guest data: no key, no account, and no promise of stability, so a
//! missing or unparsable row leaves the field unstated rather than guessed.

use crate::error::{Result, TvError};
use crate::scanner;
use chrono::{DateTime, NaiveDate, Utc};
use serde_json::{json, Value};
use std::collections::HashMap;

pub const TARGETS_URL: &str = "https://scanner.tradingview.com/america/scan";
const MAX_BYTES: usize = 512 * 1024;

/// Columns, in the order the scanner answers.
const COLUMNS: [&str; 8] = [
    "price_target_average",
    "price_target_median",
    "recommendation_buy",
    "recommendation_hold",
    "recommendation_sell",
    "recommendation_total",
    "name",
    "earnings_release_next_date",
];

/// One symbol's consensus, as the scanner states it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Targets {
    pub average: Option<f64>,
    pub median: Option<f64>,
    pub buy: Option<u32>,
    pub hold: Option<u32>,
    pub sell: Option<u32>,
    pub analysts: Option<u32>,
    /// The date the provider expects the next report, as a session date.
    pub next_earnings: Option<NaiveDate>,
}

impl Targets {
    /// True when nothing was stated, so the caller can leave the fields alone.
    pub fn is_empty(&self) -> bool {
        self.average.is_none()
            && self.median.is_none()
            && self.buy.is_none()
            && self.next_earnings.is_none()
    }
}

/// Consensus for exchange-qualified symbols, keyed by the plain ticker.
pub async fn price_targets(symbols: &[String]) -> Result<HashMap<String, Targets>> {
    let tickers = symbols
        .iter()
        .map(|symbol| symbol.trim())
        .filter(|symbol| !symbol.is_empty())
        .map(str::to_string)
        .collect::<Vec<_>>();
    if tickers.is_empty() {
        return Ok(HashMap::new());
    }
    let body = json!({
        "symbols": { "tickers": tickers, "query": { "types": [] } },
        "columns": COLUMNS,
    });
    let post = scanner::post(TARGETS_URL, &body, MAX_BYTES).await?;
    parse(&post.value)
}

/// Map a scanner answer into plain-symbol targets.
fn parse(value: &Value) -> Result<HashMap<String, Targets>> {
    let rows = value
        .get("data")
        .and_then(Value::as_array)
        .ok_or_else(|| TvError::Protocol("scanner answer has no data".to_string()))?;
    let mut output = HashMap::new();
    for row in rows {
        let symbol = row.get("s").and_then(Value::as_str).unwrap_or_default();
        let plain = symbol
            .rsplit(':')
            .next()
            .unwrap_or(symbol)
            .to_ascii_uppercase();
        if plain.is_empty() {
            continue;
        }
        let Some(values) = row.get("d").and_then(Value::as_array) else {
            continue;
        };
        let number = |index: usize| values.get(index).and_then(Value::as_f64);
        let count = |index: usize| {
            values
                .get(index)
                .and_then(Value::as_f64)
                .filter(|value| *value >= 0.0)
                .and_then(|value| u32::try_from(value as i64).ok())
        };
        let targets = Targets {
            average: number(0),
            median: number(1),
            buy: count(2),
            hold: count(3),
            sell: count(4),
            analysts: count(5),
            next_earnings: values
                .get(7)
                .and_then(Value::as_i64)
                .and_then(|stamp| DateTime::<Utc>::from_timestamp(stamp, 0))
                .map(|at| at.date_naive()),
        };
        if !targets.is_empty() {
            output.insert(plain, targets);
        }
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scanner_row_becomes_six_numbers() {
        let value = json!({
            "totalCount": 1,
            "data": [{
                "s": "NASDAQ:NVDA",
                "d": [225.30329, 222.5, 50, 14, 2, 72, "NVDA", 1803470400]
            }]
        });
        let map = parse(&value).expect("a scanner answer");
        let targets = map.get("NVDA").expect("the plain ticker");
        assert!((targets.average.unwrap() - 225.30329).abs() < 1e-9);
        assert_eq!(targets.median, Some(222.5));
        assert_eq!(targets.analysts, Some(72));
        assert_eq!(targets.buy, Some(50));
        // 2027-02-24 12:00 UTC.
        assert_eq!(targets.next_earnings, NaiveDate::from_ymd_opt(2027, 2, 24));
    }

    #[test]
    fn an_etf_row_with_nulls_says_nothing() {
        let value = json!({
            "data": [{"s": "AMEX:SPY", "d": [null, null, null, null, null, null, "SPY", null]}]
        });
        assert!(parse(&value).expect("an answer").is_empty());
    }

    #[test]
    fn an_answer_without_data_is_an_error() {
        assert!(parse(&json!({"totalCount": 0})).is_err());
    }
}
