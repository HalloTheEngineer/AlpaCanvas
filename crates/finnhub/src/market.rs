//! Typed Finnhub market data for the stock overview.
//!
//! Every field is optional or defaulted: the free plan returns partial rows,
//! funds and unknown symbols return empty lists, and a newer or older API may
//! add keys. Parsing never fails because one row is incomplete.

use chrono::{DateTime, TimeZone, Utc};
use serde::{Deserialize, Serialize};

fn number(value: &serde_json::Value, key: &str) -> Option<f64> {
    value.get(key).and_then(serde_json::Value::as_f64)
}

/// Analyst recommendation counts for one month.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Recommendation {
    pub symbol: String,
    pub period: String,
    pub strong_buy: i64,
    pub buy: i64,
    pub hold: i64,
    pub sell: i64,
    pub strong_sell: i64,
}

impl Recommendation {
    pub fn total(&self) -> i64 {
        self.strong_buy + self.buy + self.hold + self.sell + self.strong_sell
    }

    /// Weighted score in [-1, 1]: strong buys at +1, strong sells at -1.
    pub fn score(&self) -> Option<f64> {
        let total = self.total();
        if total <= 0 {
            return None;
        }
        let weighted = self.strong_buy - self.strong_sell + (self.buy - self.sell) / 2;
        Some(weighted as f64 / total as f64)
    }
}

/// Analyst price-target consensus from `/stock/price-target`.
///
/// The endpoint is premium-only on many Finnhub plans; callers treat an auth
/// error as "not available" rather than a failed research run.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PriceTargetConsensus {
    pub symbol: String,
    pub target_high: Option<f64>,
    pub target_low: Option<f64>,
    pub target_mean: Option<f64>,
    pub target_median: Option<f64>,
    pub number_of_analysts: Option<u32>,
    pub last_updated: Option<String>,
}

impl PriceTargetConsensus {
    pub fn from_value(value: &serde_json::Value) -> Self {
        Self {
            symbol: value
                .get("symbol")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_string(),
            target_high: number(value, "targetHigh"),
            target_low: number(value, "targetLow"),
            target_mean: number(value, "targetMean"),
            target_median: number(value, "targetMedian"),
            number_of_analysts: value
                .get("numberOfAnalysts")
                .and_then(serde_json::Value::as_u64)
                .and_then(|value| u32::try_from(value).ok()),
            last_updated: value
                .get("lastUpdated")
                .and_then(serde_json::Value::as_str)
                .map(str::to_string),
        }
    }

    pub fn is_usable(&self) -> bool {
        self.target_low.is_some() && self.target_high.is_some() && self.target_mean.is_some()
    }
}

/// One reported quarter, with the analyst estimate and the surprise.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct EarningsSurprise {
    pub symbol: String,
    pub period: String,
    pub year: Option<i64>,
    pub quarter: Option<i64>,
    pub estimate: Option<f64>,
    pub actual: Option<f64>,
    pub surprise: Option<f64>,
    pub surprise_percent: Option<f64>,
}

/// An earnings date from the calendar endpoint.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct EarningsCalendar {
    pub symbol: String,
    pub date: String,
    pub hour: String,
    pub quarter: Option<i64>,
    pub year: Option<i64>,
    pub eps_estimate: Option<f64>,
    pub eps_actual: Option<f64>,
    pub revenue_estimate: Option<f64>,
    pub revenue_actual: Option<f64>,
}

/// One analyst rating action.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Upgrade {
    pub symbol: String,
    /// Unix seconds when the action was published.
    pub grade_time: i64,
    pub company: String,
    pub action: String,
    pub from_grade: String,
    pub to_grade: String,
}

impl Upgrade {
    /// The day the action was published, in UTC.
    pub fn date(&self) -> Option<chrono::NaiveDate> {
        (self.grade_time > 0)
            .then(|| chrono::DateTime::from_timestamp(self.grade_time, 0).map(|at| at.date_naive()))
            .flatten()
    }
}

/// One company news headline.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct NewsItem {
    pub category: String,
    pub datetime: i64,
    pub headline: String,
    pub id: i64,
    pub image: String,
    pub related: String,
    pub source: String,
    pub summary: String,
    pub url: String,
}

impl NewsItem {
    /// Publication time, or None when the timestamp is missing.
    pub fn published(&self) -> Option<DateTime<Utc>> {
        Utc.timestamp_opt(self.datetime, 0).single()
    }
}

/// One insider filing.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct InsiderTransaction {
    pub name: String,
    pub share: Option<f64>,
    pub change: Option<f64>,
    pub filing_date: String,
    pub transaction_date: String,
    pub transaction_code: String,
    pub transaction_price: Option<f64>,
    pub symbol: String,
    pub source: String,
    pub is_derivative: bool,
}

impl InsiderTransaction {
    /// Whether the filing reports a sale.
    pub fn is_sale(&self) -> bool {
        self.transaction_code.eq_ignore_ascii_case("S")
    }
}

/// Parse the recommendation array, tolerating missing keys.
pub fn parse_recommendations(value: &serde_json::Value) -> Vec<Recommendation> {
    value
        .as_array()
        .map(|rows| {
            rows.iter()
                .map(|row| Recommendation {
                    symbol: text(row, "symbol"),
                    period: text(row, "period"),
                    strong_buy: integer(row, "strongBuy"),
                    buy: integer(row, "buy"),
                    hold: integer(row, "hold"),
                    sell: integer(row, "sell"),
                    strong_sell: integer(row, "strongSell"),
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_earnings(value: &serde_json::Value) -> Vec<EarningsSurprise> {
    value
        .as_array()
        .map(|rows| {
            rows.iter()
                .map(|row| EarningsSurprise {
                    symbol: text(row, "symbol"),
                    period: text(row, "period"),
                    year: integer(row, "year").into(),
                    quarter: integer(row, "quarter").into(),
                    estimate: number(row, "estimate"),
                    actual: number(row, "actual"),
                    surprise: number(row, "surprise"),
                    surprise_percent: number(row, "surprisePercent"),
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_calendar(value: &serde_json::Value) -> Vec<EarningsCalendar> {
    let rows = value
        .get("earningsCalendar")
        .and_then(serde_json::Value::as_array)
        .cloned()
        .unwrap_or_default();
    rows.iter()
        .map(|row| EarningsCalendar {
            symbol: text(row, "symbol"),
            date: text(row, "date"),
            hour: text(row, "hour"),
            quarter: integer(row, "quarter").into(),
            year: integer(row, "year").into(),
            eps_estimate: number(row, "epsEstimate"),
            eps_actual: number(row, "epsActual"),
            revenue_estimate: number(row, "revenueEstimate"),
            revenue_actual: number(row, "revenueActual"),
        })
        .collect()
}

pub fn parse_upgrades(value: &serde_json::Value) -> Vec<Upgrade> {
    value
        .as_array()
        .map(|rows| {
            rows.iter()
                .map(|row| Upgrade {
                    symbol: text(row, "symbol"),
                    grade_time: integer(row, "gradeTime"),
                    company: text(row, "company"),
                    action: text(row, "action"),
                    from_grade: text(row, "fromGrade"),
                    to_grade: text(row, "toGrade"),
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_news(value: &serde_json::Value) -> Vec<NewsItem> {
    value
        .as_array()
        .map(|rows| {
            rows.iter()
                .map(|row| NewsItem {
                    category: text(row, "category"),
                    datetime: integer(row, "datetime"),
                    headline: text(row, "headline"),
                    id: integer(row, "id"),
                    image: text(row, "image"),
                    related: text(row, "related"),
                    source: text(row, "source"),
                    summary: text(row, "summary"),
                    url: text(row, "url"),
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_insiders(value: &serde_json::Value) -> Vec<InsiderTransaction> {
    let rows = value
        .get("data")
        .and_then(serde_json::Value::as_array)
        .cloned()
        .unwrap_or_default();
    rows.iter()
        .map(|row| InsiderTransaction {
            name: text(row, "name"),
            share: number(row, "share"),
            change: number(row, "change"),
            filing_date: text(row, "filingDate"),
            transaction_date: text(row, "transactionDate"),
            transaction_code: text(row, "transactionCode"),
            transaction_price: number(row, "transactionPrice"),
            symbol: text(row, "symbol"),
            source: text(row, "source"),
            is_derivative: row
                .get("isDerivative")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false),
        })
        .collect()
}

pub fn parse_peers(value: &serde_json::Value) -> Vec<String> {
    value
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(serde_json::Value::as_str)
                .map(|symbol| symbol.trim().to_ascii_uppercase())
                .filter(|symbol| !symbol.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn text(value: &serde_json::Value, key: &str) -> String {
    value
        .get(key)
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn integer(value: &serde_json::Value, key: &str) -> i64 {
    match value.get(key) {
        Some(serde_json::Value::Number(number)) => number.as_i64().unwrap_or(0),
        Some(serde_json::Value::String(text)) => text.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_recommendation_counts_and_score() {
        let rows = parse_recommendations(&serde_json::json!([
            {"symbol":"AAPL","period":"2026-12-01","strongBuy":12,"buy":21,"hold":13,"sell":3,"strongSell":2}
        ]));
        assert_eq!(rows.len(), 1);
        let row = &rows[0];
        assert_eq!(row.total(), 51);
        assert!(row.score().unwrap() > 0.0);
        assert_eq!(parse_recommendations(&serde_json::json!({})).len(), 0);
    }

    #[test]
    fn parses_earnings_with_nulls() {
        let rows = parse_earnings(&serde_json::json!([
            {"symbol":"AAPL","estimate":2.02,"actual":2.1,"period":"2026-09-30","surprise":0.07,"surprisePercent":3.63,"year":2026,"quarter":4},
            {"symbol":"X","estimate":null,"actual":null}
        ]));
        assert_eq!(rows[0].surprise_percent, Some(3.63));
        assert_eq!(rows[1].actual, None);
    }

    #[test]
    fn parses_calendar_wrapper_and_empty_object() {
        let rows = parse_calendar(&serde_json::json!({
            "earningsCalendar":[{"symbol":"AAPL","date":"2027-01-27","hour":"","quarter":1,"year":2027,"epsEstimate":2.96,"epsActual":null}]
        }));
        assert_eq!(rows[0].date, "2027-01-27");
        assert_eq!(rows[0].eps_estimate, Some(2.96));
        assert!(parse_calendar(&serde_json::json!({})).is_empty());
    }

    #[test]
    fn parses_news_and_insiders() {
        let news = parse_news(&serde_json::json!([
            {"category":"company","datetime":1797349326,"headline":"Headline","id":1,"image":"","related":"AAPL","source":"Yahoo","summary":"Summary","url":"https://example.test"}
        ]));
        assert_eq!(news[0].headline, "Headline");
        assert_eq!(news[0].published().unwrap().timestamp(), 1797349326);

        let insiders = parse_insiders(&serde_json::json!({
            "data":[{"name":"Newstead Jennifer","share":18006,"change":-2398,"filingDate":"2026-12-10","transactionDate":"2026-12-08","transactionCode":"S","transactionPrice":350.37,"symbol":"AAPL","isDerivative":false}]
        }));
        assert!(insiders[0].is_sale());
        assert_eq!(insiders[0].change, Some(-2398.0));
    }

    #[test]
    fn parses_price_target_consensus() {
        let consensus = PriceTargetConsensus::from_value(&serde_json::json!({
            "symbol": "AAPL",
            "targetHigh": 125.0,
            "targetLow": 88.0,
            "targetMean": 112.0,
            "targetMedian": 111.0,
            "numberOfAnalysts": 22,
            "lastUpdated": "2026-12-20"
        }));
        assert!(consensus.is_usable());
        assert_eq!(consensus.target_high, Some(125.0));
        assert_eq!(consensus.target_low, Some(88.0));
        assert_eq!(consensus.target_mean, Some(112.0));
        assert_eq!(consensus.number_of_analysts, Some(22));
        assert!(!PriceTargetConsensus::default().is_usable());
    }

    #[test]
    fn parses_peers_case_insensitively() {
        assert_eq!(
            parse_peers(&serde_json::json!(["aapl", " msft ", ""])),
            vec!["AAPL".to_string(), "MSFT".to_string()]
        );
        assert!(parse_peers(&serde_json::json!({})).is_empty());
    }
}
