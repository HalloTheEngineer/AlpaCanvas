//! Profiles and metrics returned by Finnhub, plus the screener projection.

use crate::sector;
use alpa_domain::Fundamentals;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// A company profile from `/stock/profile2`.
///
/// Market cap and share counts arrive in millions and are stored in dollars
/// and shares. Every field is optional: ETFs and unknown symbols return an
/// empty profile.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub name: Option<String>,
    pub ticker: Option<String>,
    pub exchange: Option<String>,
    pub country: Option<String>,
    pub currency: Option<String>,
    pub ipo: Option<String>,
    pub industry: Option<String>,
    pub weburl: Option<String>,
    pub phone: Option<String>,
    pub logo: Option<String>,
    pub market_cap: Option<f64>,
    pub shares_outstanding: Option<f64>,
    pub float_shares: Option<f64>,
}

impl Profile {
    pub fn from_value(value: &Value) -> Self {
        let text = |key: &str| {
            value
                .get(key)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(str::to_string)
        };
        let number = |key: &str| {
            value
                .get(key)
                .and_then(Value::as_f64)
                .filter(|value| value.is_finite())
        };
        Self {
            name: text("name"),
            ticker: text("ticker"),
            exchange: text("exchange"),
            country: text("country"),
            currency: text("currency"),
            ipo: text("ipo"),
            industry: text("finnhubIndustry"),
            weburl: text("weburl"),
            phone: text("phone"),
            logo: text("logo"),
            market_cap: number("marketCapitalization").map(|value| value * 1_000_000.0),
            shares_outstanding: number("shareOutstanding").map(|value| value * 1_000_000.0),
            float_shares: number("floatingShare").map(|value| value * 1_000_000.0),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.name.is_none()
            && self.ticker.is_none()
            && self.exchange.is_none()
            && self.country.is_none()
            && self.currency.is_none()
            && self.ipo.is_none()
            && self.industry.is_none()
            && self.weburl.is_none()
            && self.phone.is_none()
            && self.logo.is_none()
            && self.market_cap.is_none()
            && self.shares_outstanding.is_none()
            && self.float_shares.is_none()
    }
}

/// A cached profile and metric map for one symbol.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Snapshot {
    pub symbol: String,
    pub profile: Profile,
    pub metrics: BTreeMap<String, Value>,
}

impl Snapshot {
    /// Read a numeric metric. Finnhub returns null for items it cannot compute.
    pub fn metric(&self, key: &str) -> Option<f64> {
        self.metrics
            .get(key)
            .and_then(|value| match value {
                Value::Number(number) => number.as_f64(),
                Value::String(text) => text.trim().parse::<f64>().ok(),
                _ => None,
            })
            .filter(|value| value.is_finite())
    }

    /// Project the snapshot onto the five fields the local screener fills.
    pub fn fundamentals(&self) -> Fundamentals {
        let market_cap = self.profile.market_cap.or_else(|| {
            self.metric("marketCapitalization")
                .map(|value| value * 1_000_000.0)
        });
        let pe = self.metric("peTTM").filter(|value| *value > 0.0);
        let dividend_yield = self.metric("dividendYieldIndicatedAnnual");
        Fundamentals {
            name: self.profile.name.clone(),
            market_cap,
            pe,
            dividend_yield,
            sector: sector::canonical(self.profile.industry.as_deref()),
        }
        .clean()
    }

    pub fn is_empty(&self) -> bool {
        self.profile.is_empty() && self.metrics.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apple() -> Value {
        serde_json::json!({
            "ticker": "AAPL",
            "name": "Apple Inc.",
            "country": "US",
            "currency": "USD",
            "exchange": "NASDAQ NMS - GLOBAL MARKET",
            "ipo": "1980-12-12",
            "marketCapitalization": 4_834_420.76,
            "logo": "https://example.test/aapl.png",
            "shareOutstanding": 14_594.18,
            "finnhubIndustry": "Technology",
            "phone": "14089961010",
            "weburl": "https://www.apple.com/",
            "floatingShare": 14_352.36
        })
    }

    #[test]
    fn profile_converts_millions_to_units() {
        let profile = Profile::from_value(&apple());
        assert_eq!(profile.name.as_deref(), Some("Apple Inc."));
        assert_eq!(profile.industry.as_deref(), Some("Technology"));
        assert_eq!(profile.market_cap, Some(4_834_420.76e6));
        assert_eq!(profile.shares_outstanding, Some(14_594.18e6));
        assert_eq!(profile.float_shares, Some(14_352.36e6));
        assert!(!profile.is_empty());
    }

    #[test]
    fn empty_profiles_are_reported_as_empty() {
        let profile = Profile::from_value(&serde_json::json!({
            "name": null,
            "finnhubIndustry": null,
            "exchange": null
        }));
        assert!(profile.is_empty());
    }

    #[test]
    fn fundamentals_use_profile_market_cap_and_ttm_metrics() {
        let snapshot = Snapshot {
            symbol: "AAPL".to_string(),
            profile: Profile::from_value(&apple()),
            metrics: BTreeMap::from([
                ("peTTM".to_string(), serde_json::json!(36.65)),
                (
                    "dividendYieldIndicatedAnnual".to_string(),
                    serde_json::json!(0.505),
                ),
            ]),
        };
        let fundamentals = snapshot.fundamentals();
        assert_eq!(fundamentals.name.as_deref(), Some("Apple Inc."));
        assert_eq!(fundamentals.market_cap, Some(4_834_420.76e6));
        assert_eq!(fundamentals.pe, Some(36.65));
        assert_eq!(fundamentals.dividend_yield, Some(0.505));
        assert_eq!(fundamentals.sector.as_deref(), Some("Technology Services"));
    }

    #[test]
    fn loss_makers_have_no_pe_and_funds_keep_partial_metrics() {
        let snapshot = Snapshot {
            symbol: "LCID".to_string(),
            profile: Profile::default(),
            metrics: BTreeMap::from([
                ("peTTM".to_string(), Value::Null),
                ("epsTTM".to_string(), serde_json::json!(-10.46)),
                (
                    "marketCapitalization".to_string(),
                    serde_json::json!(1_093.65),
                ),
            ]),
        };
        let fundamentals = snapshot.fundamentals();
        assert_eq!(fundamentals.pe, None);
        assert_eq!(fundamentals.market_cap, Some(1_093.65e6));
        assert_eq!(fundamentals.sector, None);
    }

    #[test]
    fn metric_reads_numbers_and_numeric_strings() {
        let snapshot = Snapshot {
            metrics: BTreeMap::from([
                ("a".to_string(), serde_json::json!(1.5)),
                ("b".to_string(), serde_json::json!("2.5")),
                ("c".to_string(), Value::Null),
            ]),
            ..Snapshot::default()
        };
        assert_eq!(snapshot.metric("a"), Some(1.5));
        assert_eq!(snapshot.metric("b"), Some(2.5));
        assert_eq!(snapshot.metric("c"), None);
    }
}
