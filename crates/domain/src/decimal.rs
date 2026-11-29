//! Lenient decimal deserialization.
//!
//! Alpaca sends decimal fields as strings (`"123.45"`) but a few endpoints use
//! JSON numbers. We accept both and reject anything lossy.

use rust_decimal::Decimal;
use serde::{Deserialize, Deserializer};
use serde_json::Value;
use std::collections::HashMap;
use std::str::FromStr;

/// Deserialize an optional decimal from a string, number, or null.
pub fn opt<'de, D>(deserializer: D) -> Result<Option<Decimal>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.trim().is_empty() => Ok(None),
        Some(Value::String(s)) => Decimal::from_str(s.trim())
            .map(Some)
            .map_err(serde::de::Error::custom),
        Some(Value::Number(n)) => Decimal::from_str(&n.to_string())
            .map(Some)
            .map_err(serde::de::Error::custom),
        Some(other) => Err(serde::de::Error::custom(format!(
            "expected a decimal string or number, got {other}"
        ))),
    }
}

/// Deserialize a required decimal from a string or number.
pub fn required<'de, D>(deserializer: D) -> Result<Decimal, D::Error>
where
    D: Deserializer<'de>,
{
    opt(deserializer)?.ok_or_else(|| serde::de::Error::custom("missing decimal value"))
}

/// Deserialize an unsigned integer from a string or number.
///
/// Crypto bars report volume as a fractional number (for example `6.891`),
/// while equity bars use a whole number. Truncate the fraction so one `Bar`
/// type can represent both markets.
pub fn unsigned<'de, D>(deserializer: D) -> Result<u64, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    match value {
        None | Some(Value::Null) => Ok(0),
        Some(value) => parse_unsigned(value).map_err(serde::de::Error::custom),
    }
}

/// Deserialize an optional unsigned integer from a string or number.
pub fn opt_unsigned<'de, D>(deserializer: D) -> Result<Option<u64>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(raw)) if raw.trim().is_empty() => Ok(None),
        Some(value) => parse_unsigned(value)
            .map(Some)
            .map_err(serde::de::Error::custom),
    }
}

fn parse_unsigned(value: Value) -> Result<u64, String> {
    let parsed = match value {
        Value::Number(number) => {
            if let Some(value) = number.as_u64() {
                return Ok(value);
            }
            number
                .as_f64()
                .ok_or_else(|| format!("expected an unsigned number, got {number}"))?
        }
        Value::String(raw) => {
            let raw = raw.trim();
            if raw.is_empty() {
                return Ok(0);
            }
            if let Ok(value) = raw.parse::<u64>() {
                return Ok(value);
            }
            raw.parse::<f64>()
                .map_err(|_| format!("expected an unsigned number, got {raw:?}"))?
        }
        other => return Err(format!("expected an unsigned number, got {other}")),
    };
    if !parsed.is_finite() || parsed < 0.0 {
        return Err(format!("expected an unsigned number, got {parsed}"));
    }
    Ok(parsed.trunc() as u64)
}

/// Deserialize a map of nullable decimal vectors from strings or numbers.
pub fn opt_vec_map<'de, D>(
    deserializer: D,
) -> Result<HashMap<String, Vec<Option<Decimal>>>, D::Error>
where
    D: Deserializer<'de>,
{
    let Some(values) = Option::<HashMap<String, Vec<Value>>>::deserialize(deserializer)? else {
        return Ok(HashMap::new());
    };
    values
        .into_iter()
        .map(|(key, values)| {
            let parsed = values
                .into_iter()
                .map(|value| match value {
                    Value::Null => Ok(None),
                    Value::String(s) if s.trim().is_empty() => Ok(None),
                    Value::String(s) => Decimal::from_str(s.trim())
                        .map(Some)
                        .map_err(serde::de::Error::custom),
                    Value::Number(n) => Decimal::from_str(&n.to_string())
                        .map(Some)
                        .map_err(serde::de::Error::custom),
                    other => Err(serde::de::Error::custom(format!(
                        "expected a decimal string, number, or null, got {other}"
                    ))),
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok((key, parsed))
        })
        .collect()
}

/// Deserialize a vector of nullable decimals from strings or numbers.
pub fn opt_vec<'de, D>(deserializer: D) -> Result<Vec<Option<Decimal>>, D::Error>
where
    D: Deserializer<'de>,
{
    let values = Vec::<Value>::deserialize(deserializer)?;
    values
        .into_iter()
        .map(|value| match value {
            Value::Null => Ok(None),
            Value::String(s) if s.trim().is_empty() => Ok(None),
            Value::String(s) => Decimal::from_str(s.trim())
                .map(Some)
                .map_err(serde::de::Error::custom),
            Value::Number(n) => Decimal::from_str(&n.to_string())
                .map(Some)
                .map_err(serde::de::Error::custom),
            other => Err(serde::de::Error::custom(format!(
                "expected a decimal string, number, or null, got {other}"
            ))),
        })
        .collect()
}
