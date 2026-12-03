//! TradingView payload types and mapping helpers.

use crate::error::{Result, TvError};
use alpa_domain::Timeframe;
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::Serialize;
use serde_json::Value;
use std::str::FromStr;

#[derive(Debug, Clone, Serialize)]
pub struct SessionInfo {
    pub session_id: String,
    pub release: Option<String>,
    pub timestamp: Option<i64>,
}

impl SessionInfo {
    pub fn from_value(value: &Value) -> Result<Self> {
        let session_id = value
            .get("session_id")
            .and_then(Value::as_str)
            .ok_or_else(|| TvError::Protocol("session info has no session_id".to_string()))?;
        Ok(Self {
            session_id: session_id.to_string(),
            release: value
                .get("release")
                .and_then(Value::as_str)
                .map(str::to_string),
            timestamp: value.get("timestamp").and_then(Value::as_i64),
        })
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SymbolInfo {
    pub requested: String,
    pub symbol: String,
    pub name: Option<String>,
    pub description: Option<String>,
    pub exchange: Option<String>,
    pub kind: Option<String>,
    pub update_mode: Option<String>,
    pub session: Option<String>,
    pub timezone: Option<String>,
    pub currency: Option<String>,
    pub pricescale: Option<i64>,
    pub minmov: Option<i64>,
}

impl SymbolInfo {
    pub fn from_value(requested: &str, value: &Value) -> Self {
        let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_string);
        Self {
            requested: requested.to_string(),
            symbol: text("full_name")
                .or_else(|| text("pro_name"))
                .unwrap_or_else(|| requested.to_string()),
            name: text("name"),
            description: text("description"),
            exchange: text("exchange"),
            kind: text("type"),
            update_mode: text("update_mode"),
            session: text("session"),
            timezone: text("timezone"),
            currency: text("currency_code"),
            pricescale: value.get("pricescale").and_then(Value::as_i64),
            minmov: value.get("minmov").and_then(Value::as_i64),
        }
    }

    pub fn delayed(&self) -> bool {
        self.update_mode
            .as_deref()
            .is_some_and(|mode| mode.starts_with("delayed"))
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Quote {
    pub symbol: String,
    pub status: Option<String>,
    pub last: Option<Decimal>,
    pub change: Option<Decimal>,
    pub change_percent: Option<Decimal>,
    pub volume: Option<Decimal>,
    pub update_mode: Option<String>,
    pub session: Option<String>,
    pub time: Option<DateTime<Utc>>,
}

impl Quote {
    pub fn from_qsd(value: &Value) -> Option<Self> {
        let entry = value.as_object()?;
        let symbol = entry.get("n")?.as_str()?.to_string();
        let fields = entry.get("v").and_then(Value::as_object);
        let field = |key: &str| fields.and_then(|fields| fields.get(key));
        Some(Self {
            symbol,
            status: entry.get("s").and_then(Value::as_str).map(str::to_string),
            last: field("lp").and_then(decimal_value),
            change: field("ch").and_then(decimal_value),
            change_percent: field("chp").and_then(decimal_value),
            volume: field("volume").and_then(decimal_value),
            update_mode: field("update_mode")
                .and_then(Value::as_str)
                .map(str::to_string),
            session: field("current_session")
                .and_then(Value::as_str)
                .map(str::to_string),
            time: field("lp_time").and_then(timestamp_value),
        })
    }

    pub fn delayed(&self) -> bool {
        self.update_mode
            .as_deref()
            .is_some_and(|mode| mode.starts_with("delayed"))
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchHit {
    pub symbol: String,
    pub name: String,
    pub description: String,
    pub exchange: String,
    pub kind: String,
    pub provider: Option<String>,
}

impl SearchHit {
    pub fn from_value(value: &Value) -> Option<Self> {
        let symbol = value.get("symbol").and_then(Value::as_str)?;
        let exchange = value.get("exchange").and_then(Value::as_str)?;
        let symbol = strip_highlights(symbol);
        let full = if symbol.contains(':') {
            symbol
        } else {
            format!("{exchange}:{symbol}")
        };
        Some(Self {
            symbol: full,
            name: strip_highlights(value.get("name").and_then(Value::as_str).unwrap_or("")),
            description: strip_highlights(
                value
                    .get("description")
                    .and_then(Value::as_str)
                    .unwrap_or(""),
            ),
            exchange: exchange.to_string(),
            kind: value
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            provider: value
                .get("provider_id")
                .and_then(Value::as_str)
                .map(str::to_string),
        })
    }
}

pub fn strip_highlights(text: &str) -> String {
    text.replace("<em>", "").replace("</em>", "")
}

pub fn decimal_value(value: &Value) -> Option<Decimal> {
    match value {
        Value::Number(number) => Decimal::from_str(&number.to_string()).ok(),
        Value::String(text) => Decimal::from_str(text).ok(),
        _ => None,
    }
}

pub fn timestamp_value(value: &Value) -> Option<DateTime<Utc>> {
    let seconds = value.as_i64()?;
    DateTime::from_timestamp(seconds, 0)
}

/// Map the UI timeframe names to TradingView resolutions.
pub const fn resolution_for(timeframe: Timeframe) -> &'static str {
    match timeframe {
        Timeframe::Min1 => "1",
        Timeframe::Min5 => "5",
        Timeframe::Min15 => "15",
        Timeframe::Min30 => "30",
        Timeframe::Hour1 => "60",
        Timeframe::Hour4 => "240",
        Timeframe::Day1 => "D",
        Timeframe::Week1 => "W",
        Timeframe::Month1 => "M",
    }
}

/// Accept the common aliases used on the command line.
pub fn normalize_resolution(raw: &str) -> Result<String> {
    let raw = raw.trim();
    let upper = raw.to_ascii_uppercase();
    let value = match upper.as_str() {
        "1M" | "MONTH" => "M".to_string(),
        "1W" | "WEEK" => "W".to_string(),
        "1D" | "DAY" => "D".to_string(),
        _ => raw.to_string(),
    };
    let valid = matches!(
        value.as_str(),
        "1" | "3"
            | "5"
            | "15"
            | "30"
            | "45"
            | "60"
            | "120"
            | "180"
            | "240"
            | "D"
            | "W"
            | "M"
            | "1S"
            | "5S"
            | "10S"
            | "15S"
            | "30S"
            | "45S"
            | "1T"
            | "10T"
            | "100T"
            | "1000T"
    );
    if valid {
        Ok(value)
    } else {
        Err(TvError::Protocol(format!(
            "unsupported TradingView resolution {raw:?}; use bar, second, or tick resolutions"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn maps_resolutions_and_aliases() {
        assert_eq!(resolution_for(Timeframe::Min5), "5");
        assert_eq!(resolution_for(Timeframe::Day1), "D");
        assert_eq!(normalize_resolution("1D").unwrap(), "D");
        assert_eq!(normalize_resolution("1M").unwrap(), "M");
        assert_eq!(normalize_resolution("5").unwrap(), "5");
        assert_eq!(normalize_resolution("1S").unwrap(), "1S");
    }

    #[test]
    fn parses_resolved_symbols_and_search_hits() {
        let resolved = json!({
            "full_name": "BATS:AAPL",
            "name": "AAPL",
            "description": "Apple Inc.",
            "exchange": "BATS",
            "type": "stock",
            "update_mode": "delayed_streaming_900",
            "session": "0930-1600",
            "timezone": "America/New_York",
            "currency_code": "USD",
            "pricescale": 100,
            "minmov": 1
        });
        let info = SymbolInfo::from_value("NASDAQ:AAPL", &resolved);
        assert_eq!(info.symbol, "BATS:AAPL");
        assert!(info.delayed());

        let hit = SearchHit::from_value(&json!({
            "symbol": "<em>AAPL</em>",
            "name": "<em>AAPL</em>",
            "description": "Apple Inc.",
            "exchange": "NASDAQ",
            "type": "stock",
            "provider_id": "ice"
        }))
        .unwrap();
        assert_eq!(hit.symbol, "NASDAQ:AAPL");
        assert_eq!(hit.name, "AAPL");
    }

    #[test]
    fn parses_quotes_and_missing_fields() {
        let quote = Quote::from_qsd(&json!({
            "n": "NASDAQ:AAPL",
            "s": "ok",
            "v": {"lp": 190.12, "ch": 1.2, "chp": 0.63, "lp_time": 1_795_964_019}
        }))
        .unwrap();
        assert_eq!(quote.symbol, "NASDAQ:AAPL");
        assert_eq!(quote.last, Some(Decimal::from_str("190.12").unwrap()));
        assert_eq!(quote.session, None);
        assert!(!quote.delayed());
    }
}
