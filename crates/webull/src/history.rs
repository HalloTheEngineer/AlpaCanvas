//! Parsing for guest daily and weekly history.

use crate::error::{Error, Result};
use crate::types::{integer, text};
use alpa_domain::Bar;
use chrono::{TimeZone, Utc};
use rust_decimal::Decimal;
use serde_json::Value;
use std::str::FromStr;

/// Guest history rows are comma-separated strings:
/// timestamp,open,close,high,low,preClose,volume,vwap.
pub(crate) fn parse_history(body: &[u8], ticker_id: u64) -> Result<(Vec<Bar>, String, bool)> {
    let value: Value = serde_json::from_slice(body)?;
    let rows = value
        .as_array()
        .ok_or_else(|| Error::Data("history response is not a list".to_string()))?;
    let row = rows
        .iter()
        .find(|row| integer(row.get("tickerId")).is_some_and(|value| value == ticker_id as i64))
        .ok_or_else(|| Error::Data("history has no row for this ticker".to_string()))?;
    let timezone = text(row.get("timeZone")).unwrap_or_default();
    let has_more = integer(row.get("hasMore")).is_some_and(|value| value != 0);
    let mut bars = match row.get("data") {
        Some(Value::Array(rows)) => rows
            .iter()
            .filter_map(|entry| entry.as_str().and_then(parse_bar_row))
            .collect::<Vec<_>>(),
        _ => Vec::new(),
    };
    if bars.is_empty() {
        return Err(Error::Data("history returned no usable bars".to_string()));
    }
    bars.sort_by_key(|bar| bar.time);
    bars.dedup_by(|left, right| left.time == right.time);
    Ok((bars, timezone, has_more))
}

fn parse_bar_row(row: &str) -> Option<Bar> {
    let mut fields = row.split(',');
    let timestamp = fields.next()?.trim().parse::<i64>().ok()?;
    let open = decimal(fields.next()?)?;
    let close = decimal(fields.next()?)?;
    let high = decimal(fields.next()?)?;
    let low = decimal(fields.next()?)?;
    let _pre_close = fields.next()?;
    let volume = fields
        .next()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .unwrap_or(0);
    let vwap = fields.next().and_then(decimal);
    Some(Bar {
        time: Utc.timestamp_opt(timestamp, 0).single()?,
        open,
        high,
        low,
        close,
        volume,
        trade_count: None,
        vwap,
    })
}

fn decimal(value: &str) -> Option<Decimal> {
    Decimal::from_str(value.trim()).ok()
}
