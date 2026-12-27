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
    /// Last regular-session trade.
    pub last: Option<Decimal>,
    pub change: Option<Decimal>,
    pub change_percent: Option<Decimal>,
    pub volume: Option<Decimal>,
    pub update_mode: Option<String>,
    pub session: Option<String>,
    pub time: Option<DateTime<Utc>>,
    /// Last trade including pre- and post-market, when the session spec
    /// carried by `extended_quote_spec` is subscribed.
    pub extended: Option<Decimal>,
    pub extended_time: Option<DateTime<Utc>>,
    /// Close of the most recent regular session.
    pub regular_close: Option<Decimal>,
    /// Close of the session before that, used for the daily change.
    pub previous_close: Option<Decimal>,
}

impl Quote {
    pub fn from_qsd(value: &Value) -> Option<Self> {
        let entry = value.as_object()?;
        let symbol = quote_symbol(entry.get("n")?.as_str()?);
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
            extended: field("rtc").and_then(decimal_value),
            extended_time: field("rtc_time").and_then(timestamp_value),
            regular_close: field("regular_close").and_then(decimal_value),
            previous_close: field("prev_close_price").and_then(decimal_value),
        })
    }

    /// Fill fields from a partial update, keeping the ones it omits.
    pub fn merge(&mut self, from: &Self) {
        if from.status.is_some() {
            self.status = from.status.clone();
        }
        if from.last.is_some() {
            self.last = from.last;
            self.time = from.time;
        }
        if from.change.is_some() {
            self.change = from.change;
        }
        if from.change_percent.is_some() {
            self.change_percent = from.change_percent;
        }
        if from.volume.is_some() {
            self.volume = from.volume;
        }
        if from.update_mode.is_some() {
            self.update_mode = from.update_mode.clone();
        }
        if from.session.is_some() {
            self.session = from.session.clone();
        }
        if from.extended.is_some() {
            self.extended = from.extended;
            self.extended_time = from.extended_time;
        }
        if from.regular_close.is_some() {
            self.regular_close = from.regular_close;
        }
        if from.previous_close.is_some() {
            self.previous_close = from.previous_close;
        }
    }

    pub fn delayed(&self) -> bool {
        self.update_mode
            .as_deref()
            .is_some_and(|mode| mode.starts_with("delayed"))
    }
}

/// Canonical symbol from a quote `n` field.
///
/// TradingView echoes session-qualified subscriptions as a spec such as
/// `={"session":"24h","symbol":"NASDAQ:NVDA"}`; the plain symbol is used for
/// ordinary subscriptions.
fn quote_symbol(raw: &str) -> String {
    raw.strip_prefix('=')
        .and_then(|spec| serde_json::from_str::<Value>(spec).ok())
        .and_then(|spec| {
            spec.get("symbol")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .unwrap_or_else(|| raw.to_string())
}

/// Quote subscription that includes pre- and post-market prices.
///
/// The plain symbol only carries the regular-session last price (`lp`). The
/// `24h` session spec adds `rtc` (last trade including extended sessions),
/// `regular_close`, and `prev_close_price`.
pub fn extended_quote_spec(symbol: &str) -> String {
    format!(
        "={}",
        serde_json::json!({"session": "24h", "symbol": symbol})
    )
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
        assert_eq!(quote.extended, None);
        assert!(!quote.delayed());
    }

    #[test]
    fn parses_extended_quotes_and_session_specs() {
        let quote = Quote::from_qsd(&json!({
            "n": "={\"session\":\"24h\",\"symbol\":\"NASDAQ:NVDA\"}",
            "s": "ok",
            "v": {
                "lp": 123.62,
                "ch": -3.91,
                "chp": -3.07,
                "rtc": 124.10,
                "rtc_time": 1_797_287_442,
                "regular_close": 123.62,
                "prev_close_price": 127.53,
                "current_session": "post_market"
            }
        }))
        .unwrap();
        // The session spec is reported as the symbol; the canonical symbol is
        // what the rest of the app matches against.
        assert_eq!(quote.symbol, "NASDAQ:NVDA");
        assert_eq!(quote.last, Some(Decimal::from_str("123.62").unwrap()));
        assert_eq!(quote.extended, Some(Decimal::from_str("124.10").unwrap()));
        assert_eq!(
            quote.regular_close,
            Some(Decimal::from_str("123.62").unwrap())
        );
        assert_eq!(
            quote.previous_close,
            Some(Decimal::from_str("127.53").unwrap())
        );
        assert_eq!(quote.session.as_deref(), Some("post_market"));
    }

    #[test]
    fn merges_partial_quote_updates_into_the_extended_fields() {
        let mut quote = Quote::from_qsd(&json!({
            "n": "NASDAQ:NVDA",
            "s": "ok",
            "v": {"lp": 123.62, "rtc": 124.10, "regular_close": 123.62}
        }))
        .unwrap();
        quote.merge(
            &Quote::from_qsd(&json!({
                "n": "NASDAQ:NVDA",
                "s": "ok",
                "v": {"rtc": 124.17}
            }))
            .unwrap(),
        );
        assert_eq!(quote.last, Some(Decimal::from_str("123.62").unwrap()));
        assert_eq!(quote.extended, Some(Decimal::from_str("124.17").unwrap()));
        assert_eq!(
            quote.regular_close,
            Some(Decimal::from_str("123.62").unwrap())
        );
    }

    #[test]
    fn partial_frames_do_not_pair_an_old_price_with_a_new_timestamp() {
        let mut quote = Quote {
            last: Some(Decimal::ONE),
            time: DateTime::from_timestamp(1_795_964_019, 0),
            ..Default::default()
        };
        let later = DateTime::from_timestamp(1_795_964_020, 0);
        quote.merge(&Quote {
            time: later,
            ..Default::default()
        });
        assert_ne!(quote.time, later);
        quote.merge(&Quote {
            last: Some(Decimal::TWO),
            ..Default::default()
        });
        assert_eq!(quote.time, None);
    }

    #[test]
    fn builds_extended_quote_specs() {
        assert_eq!(
            extended_quote_spec("NASDAQ:NVDA"),
            "={\"session\":\"24h\",\"symbol\":\"NASDAQ:NVDA\"}"
        );
    }
}
