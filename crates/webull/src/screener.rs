//! Anonymous Webull screener: rows, match counts, and distributions.
//!
//! The guest route silently ignores a rule id it does not recognize, so only
//! the filters verified against a live response are ever sent. Rows, the match
//! count, and a distribution all use the same rule map, so they describe one
//! filtered universe.

use crate::{Error, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The region rule that scopes every query to United States listings.
pub(crate) const REGION_RULE: &str = "wlas.screener.rule.region";
pub(crate) const REGION_US: &str = "securities.region.name.6";
/// Most rows one guest query returns in practice.
pub const MAX_SCREEN_ROWS: usize = 500;

/// Filters whose rule id, unit, and value format were verified against a live
/// guest response. An unverified id would be ignored without an error.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScreenerFilter {
    /// Last trade price in US dollars.
    Price,
    /// Market capitalization in US dollars.
    #[default]
    MarketValue,
    /// Session volume in shares.
    Volume,
}

impl ScreenerFilter {
    pub const ALL: [Self; 3] = [Self::Price, Self::MarketValue, Self::Volume];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Price => "wlas.screener.rule.price",
            Self::MarketValue => "wlas.screener.rule.marketvalue",
            Self::Volume => "wlas.screener.rule.volume",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Price => "price",
            Self::MarketValue => "market capitalization",
            Self::Volume => "volume",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "price" => Some(Self::Price),
            "marketvalue" | "market-value" | "market-cap" | "market cap" | "market_cap"
            | "marketcap" => Some(Self::MarketValue),
            "volume" => Some(Self::Volume),
            _ => None,
        }
    }
}

/// A closed or half-open range for one verified filter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScreenerRange {
    pub filter: ScreenerFilter,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

impl ScreenerRange {
    pub fn new(filter: ScreenerFilter) -> Self {
        Self {
            filter,
            min: None,
            max: None,
        }
    }

    pub fn between(filter: ScreenerFilter, min: f64, max: f64) -> Self {
        Self {
            filter,
            min: Some(min),
            max: Some(max),
        }
    }

    pub fn at_least(filter: ScreenerFilter, min: f64) -> Self {
        Self {
            filter,
            min: Some(min),
            max: None,
        }
    }

    /// The rule value the guest route expects, or `None` when the range is
    /// empty and must not be sent at all.
    pub fn rule_value(&self) -> Option<String> {
        let mut parts = Vec::new();
        if let Some(min) = self.min.filter(|value| value.is_finite()) {
            parts.push(format!("gte={}", number(min)));
        }
        if let Some(max) = self.max.filter(|value| value.is_finite()) {
            parts.push(format!("lte={}", number(max)));
        }
        (!parts.is_empty()).then(|| parts.join("&"))
    }
}

/// One screened listing. Figures are the values the filtered query returned,
/// in US dollars and shares.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScreenerRow {
    pub symbol: String,
    pub name: String,
    pub exchange: String,
    pub ticker_id: u64,
    #[serde(default)]
    pub price: Option<f64>,
    #[serde(default)]
    pub change_ratio: Option<f64>,
    #[serde(default)]
    pub market_value: Option<f64>,
    #[serde(default)]
    pub volume: Option<f64>,
}

/// One page of rows plus the provider-reported match count for the filters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScreenerPage {
    /// Every listing that matches the filters, not just the rows returned.
    pub total: u64,
    pub rows: Vec<ScreenerRow>,
    /// When the served body was fetched; a cached body keeps its own time.
    pub fetched_at: DateTime<Utc>,
}

/// One distribution bucket: the lower bound and how many matches fall in it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScreenerBucket {
    pub from: f64,
    pub count: u64,
}

/// The rule map for a set of ranges. The region is always present, and a
/// filter being distributed is left out so the buckets cover all matches.
pub(crate) fn rule_map(
    ranges: &[ScreenerRange],
    skip: Option<ScreenerFilter>,
) -> Map<String, Value> {
    let mut rules = Map::new();
    rules.insert(
        REGION_RULE.to_string(),
        Value::String(REGION_US.to_string()),
    );
    for range in ranges {
        if Some(range.filter) == skip {
            continue;
        }
        if let Some(value) = range.rule_value() {
            rules.insert(range.filter.id().to_string(), Value::String(value));
        }
    }
    rules
}

/// A dollar or share amount written without an exponent, which is what the
/// guest rule parser accepts.
fn number(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        format!("{value:.0}")
    } else {
        format!("{value}")
    }
}

fn numeric(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str().and_then(|text| text.trim().parse().ok()))
        .filter(|value| value.is_finite())
}

pub(crate) fn parse_page(body: &[u8]) -> Result<(u64, Vec<ScreenerRow>)> {
    let value: Value = serde_json::from_slice(body)?;
    let total = value
        .get("total")
        .and_then(numeric)
        .filter(|total| *total >= 0.0)
        .map(|total| total as u64)
        .ok_or_else(|| Error::Data("screener response has no total".to_string()))?;
    let items = value
        .get("items")
        .and_then(Value::as_array)
        .ok_or_else(|| Error::Data("screener response has no items".to_string()))?;
    let mut rows = Vec::with_capacity(items.len());
    for item in items {
        let Some(ticker) = item.get("ticker") else {
            continue;
        };
        let Some(symbol) = ticker.get("symbol").and_then(Value::as_str) else {
            continue;
        };
        let Some(ticker_id) = ticker.get("tickerId").and_then(numeric) else {
            continue;
        };
        rows.push(ScreenerRow {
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
            // The price rule's own value, when the response repeats it in
            // `values`, is what the filter selected on; `close` is the
            // fallback for responses that only carry the ticker snapshot.
            price: item
                .get("values")
                .and_then(|values| values.get(ScreenerFilter::Price.id()))
                .and_then(numeric)
                .or_else(|| ticker.get("close").and_then(numeric)),
            change_ratio: ticker.get("changeRatio").and_then(numeric),
            market_value: ticker.get("marketValue").and_then(numeric),
            volume: ticker.get("volume").and_then(numeric),
        });
    }
    Ok((total, rows))
}

pub(crate) fn parse_count(body: &[u8]) -> Result<u64> {
    let value: Value = serde_json::from_slice(body)?;
    value
        .get("total")
        .and_then(numeric)
        .filter(|total| *total >= 0.0)
        .map(|total| total as u64)
        .ok_or_else(|| Error::Data("screener count response has no total".to_string()))
}

pub(crate) fn parse_buckets(body: &[u8]) -> Result<Vec<ScreenerBucket>> {
    let value: Value = serde_json::from_slice(body)?;
    let rows = value
        .as_array()
        .ok_or_else(|| Error::Data("screener distribution is not a list".to_string()))?;
    let mut buckets = rows
        .iter()
        .filter_map(|row| {
            let from = row.get("value").and_then(numeric)?;
            let count = row.get("count").and_then(numeric)?;
            (from.is_finite() && count.is_finite() && count >= 0.0).then_some(ScreenerBucket {
                from,
                count: count.round() as u64,
            })
        })
        .collect::<Vec<_>>();
    buckets.sort_by(|left, right| left.from.total_cmp(&right.from));
    Ok(buckets)
}

use crate::client::{base, digest, WebullClient};
use serde_json::json;
use std::time::Duration;

const SCREEN_QUERY: &str = "/api/wlas/screener/ng/query";
const SCREEN_COUNT: &str = "/api/wlas/screener/ng/count";
const SCREEN_DISTR: &str = "/api/wlas/screener/ng/intervalDistrQuery";
/// Broker id the public screener sends with every filtered request.
const BROKER_ID: u64 = 8;
/// Screener rows and counts move with the session, so they are cached briefly.
const SCREENER_TTL: Duration = Duration::from_secs(60);

impl WebullClient {
    /// A filtered page of the anonymous screener.
    ///
    /// `limit` is capped at [`MAX_SCREEN_ROWS`], the most one guest query
    /// returns. The page reports the provider's total match count, so a caller
    /// can say whether it is showing everything or only the loaded rows.
    pub async fn screen(&self, ranges: &[ScreenerRange], limit: usize) -> Result<ScreenerPage> {
        let base = base();
        let limit = limit.clamp(1, MAX_SCREEN_ROWS);
        let payload = json!({
            "fetch": limit,
            "rules": crate::screener::rule_map(ranges, None),
            "sort": {"rule": "wlas.screener.rule.marketvalue", "desc": true},
            "attach": {"brokerId": BROKER_ID, "hkexPrivilege": false},
        });
        let name = format!("screen-{:x}.json", digest(&payload.to_string()));
        let ((total, rows), fetched_at) = self
            .cached_parsed(
                &name,
                SCREENER_TTL,
                &format!("{base}{SCREEN_QUERY}"),
                Some(&payload),
                crate::screener::parse_page,
            )
            .await?;
        Ok(ScreenerPage {
            total,
            rows,
            fetched_at,
        })
    }

    /// The provider-reported number of listings matching the filters.
    pub async fn screen_count(&self, ranges: &[ScreenerRange]) -> Result<u64> {
        let base = base();
        let payload = json!({
            "rules": crate::screener::rule_map(ranges, None),
            "attach": {"brokerId": BROKER_ID, "hkexPrivilege": false},
        });
        let name = format!("screen-count-{:x}.json", digest(&payload.to_string()));
        let (count, _) = self
            .cached_parsed(
                &name,
                SCREENER_TTL,
                &format!("{base}{SCREEN_COUNT}"),
                Some(&payload),
                crate::screener::parse_count,
            )
            .await?;
        Ok(count)
    }

    /// How the matches are spread across one filter. The filter's own range is
    /// left out so the buckets cover the whole filtered universe.
    pub async fn screen_distribution(
        &self,
        filter: ScreenerFilter,
        ranges: &[ScreenerRange],
    ) -> Result<Vec<ScreenerBucket>> {
        let base = base();
        let payload = json!({
            "intervalDistributeRule": filter.id(),
            "rules": crate::screener::rule_map(ranges, Some(filter)),
        });
        let name = format!("screen-distr-{:x}.json", digest(&payload.to_string()));
        let (buckets, _) = self
            .cached_parsed(
                &name,
                SCREENER_TTL,
                &format!("{base}{SCREEN_DISTR}"),
                Some(&payload),
                crate::screener::parse_buckets,
            )
            .await?;
        Ok(buckets)
    }
}

#[cfg(test)]
mod tests;
