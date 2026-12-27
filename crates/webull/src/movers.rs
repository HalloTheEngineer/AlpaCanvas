//! Anonymous Webull daily movers ranking.
//!
//! The guest route is the one Webull's own gainers and losers pages call. The
//! values it returns match the quote snapshot for the same trade time, and the
//! order is the provider's rank: descending change for gainers, ascending for
//! losers. Only the one-day window is verified against quotes, so no other
//! window is offered.

use crate::client::{base, WebullClient};
use crate::error::Result;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

const RANK_PREFIX: &str = "/api/wlas/ranking/v9/";
/// U.S. listings, the only region the changelog for this route covers.
const REGION_RULE: &str = "regionId=6";
/// The verified window. Other tabs on the site are unconfirmed here.
pub const RANK_TYPE: &str = "1d";
/// Most rows the guest route returns in one page.
pub const MAX_MOVERS_ROWS: usize = 100;
/// A ranking moves with the session, so it is cached briefly, like the
/// screener's page.
const MOVERS_TTL: Duration = Duration::from_secs(60);

/// Which side of the daily ranking to read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoversSide {
    /// Gainers, highest change first.
    #[default]
    Rise,
    /// Losers, lowest change first.
    Fall,
}

impl MoversSide {
    /// The route segment: the guest API calls the lists `rise` and `fall`.
    const fn path(self) -> &'static str {
        match self {
            Self::Rise => "rise",
            Self::Fall => "fall",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Rise => "gainers",
            Self::Fall => "losers",
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Rise => "rise",
            Self::Fall => "fall",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "rise" | "gainers" | "gain" => Some(Self::Rise),
            "fall" | "losers" | "loss" => Some(Self::Fall),
            _ => None,
        }
    }
}

/// One ranked listing. `change_ratio` is a fraction, as the provider reports
/// it; a display layer converts it to percent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MoverRow {
    pub ticker_id: u64,
    pub symbol: String,
    pub name: String,
    pub exchange: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_ratio: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pre_close: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub market_value: Option<f64>,
    /// The provider's trade time for the values in this row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trade_time: Option<DateTime<Utc>>,
}

/// One page of the ranking, in provider order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MoversPage {
    pub side: MoversSide,
    /// The provider's own "as of" stamp for the whole ranking.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<DateTime<Utc>>,
    pub fetched_at: DateTime<Utc>,
    pub rows: Vec<MoverRow>,
}

fn numeric(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str().and_then(|text| text.trim().parse().ok()))
        .filter(|value| value.is_finite())
}

/// The provider's stamp, in milliseconds since the epoch.
fn epoch_millis(value: &Value) -> Option<DateTime<Utc>> {
    let millis = numeric(value)?;
    if millis <= 0.0 {
        return None;
    }
    DateTime::from_timestamp_millis(millis.round() as i64)
}

fn trade_time(value: &Value) -> Option<DateTime<Utc>> {
    let text = value.as_str()?;
    DateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S%.3f%z")
        .ok()
        .map(|parsed| parsed.with_timezone(&Utc))
}

pub(crate) fn parse_page(body: &[u8]) -> Result<(Option<DateTime<Utc>>, Vec<MoverRow>)> {
    let value: Value = serde_json::from_slice(body)?;
    let updated_at = value.get("latestUpdateTime").and_then(epoch_millis);
    let data = value
        .get("data")
        .and_then(Value::as_array)
        .ok_or_else(|| crate::error::Error::Data("movers response has no data".to_string()))?;
    let mut rows = Vec::with_capacity(data.len());
    for item in data {
        let Some(ticker) = item.get("ticker") else {
            continue;
        };
        let Some(symbol) = ticker.get("symbol").and_then(Value::as_str) else {
            continue;
        };
        let Some(ticker_id) = ticker.get("tickerId").and_then(numeric) else {
            continue;
        };
        let values = item.get("values");
        let get = |name: &str| values.and_then(|values| values.get(name));
        rows.push(MoverRow {
            symbol: symbol.to_string(),
            name: ticker
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            exchange: ticker
                .get("disExchangeCode")
                .or_else(|| ticker.get("exchangeCode"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            ticker_id: ticker_id as u64,
            // `close` and `price` carry the same last trade; either is enough.
            price: get("price")
                .and_then(numeric)
                .or_else(|| get("close").and_then(numeric)),
            change_ratio: get("changeRatio").and_then(numeric),
            pre_close: get("preClose").and_then(numeric),
            volume: get("volume").and_then(numeric),
            market_value: get("marketValue").and_then(numeric),
            trade_time: get("tradeTime").and_then(trade_time),
        });
    }
    Ok((updated_at, rows))
}

impl WebullClient {
    /// One page of the daily gainers or losers ranking. The provider decides
    /// the order; it is never re-sorted here.
    pub async fn movers(&self, side: MoversSide, limit: usize) -> Result<MoversPage> {
        let base = base();
        let limit = limit.clamp(1, MAX_MOVERS_ROWS);
        let url = format!(
            "{base}{RANK_PREFIX}{}?{REGION_RULE}&pageIndex=1&pageSize={limit}&rankType={RANK_TYPE}",
            side.path()
        );
        let name = format!("movers-{}-{RANK_TYPE}-{limit}.json", side.as_str());
        let fetched = self.cached(&name, MOVERS_TTL, &url, None).await?;
        let (updated_at, rows) = parse_page(&fetched.body)?;
        Ok(MoversPage {
            side,
            updated_at,
            fetched_at: fetched.fetched_at,
            rows,
        })
    }
}

#[cfg(test)]
mod tests;
