//! Instrument and earnings types parsed from Webull's guest endpoints.

use alpa_domain::Bar;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A symbol resolved through Webull's guest search.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Instrument {
    pub ticker_id: u64,
    pub symbol: String,
    pub name: String,
    pub exchange: String,
    pub region: String,
    pub currency: String,
    pub security_type: Option<String>,
}

/// One realtime snapshot for a Webull listing. Fields the guest endpoint omits
/// stay None rather than being inferred.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Quote {
    pub ticker_id: u64,
    pub symbol: String,
    pub name: String,
    pub exchange: String,
    pub currency: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub security_type: Option<String>,
    /// Last traded price ("close" in the guest payload).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_close: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change: Option<f64>,
    /// Fraction, not percent: 0.0095 is +0.95%.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_ratio: Option<f64>,
    /// Pre-market or after-hours price, kept separate from the regular close.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extended_price: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extended_change_ratio: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub market_value: Option<f64>,
    /// Provider timestamp of the last trade; not when the request ran.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote_at: Option<DateTime<Utc>>,
    /// Provider trade status code; the session itself is not stated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trade_status: Option<String>,
}

/// Verified guest history intervals. Intraday types return a single bar from
/// the guest route, so they are not offered here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryInterval {
    Daily,
    Weekly,
}

impl HistoryInterval {
    pub const fn type_code(self) -> &'static str {
        match self {
            Self::Daily => "d1",
            Self::Weekly => "w1",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Daily => "1Day",
            Self::Weekly => "1Week",
        }
    }

    pub const fn source(self) -> &'static str {
        match self {
            Self::Daily => "Webull guest daily bars",
            Self::Weekly => "Webull guest weekly bars",
        }
    }
}

/// One history page. Bars are ascending and carry UTC timestamps; the timezone
/// is the exchange's, because a daily bar opens at local midnight.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HistoryBatch {
    pub source: String,
    pub fetched_at: DateTime<Utc>,
    pub interval: HistoryInterval,
    pub timezone: String,
    pub has_more: bool,
    pub bars: Vec<Bar>,
}

/// Snapshots from one request. The fetch time is shared; every listing keeps
/// its own quote time, which is frequently older, especially outside a session.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QuoteBatch {
    pub source: String,
    pub fetched_at: DateTime<Utc>,
    pub quotes: Vec<Quote>,
    /// Requested ticker ids the provider did not answer for.
    #[serde(default)]
    pub missing: Vec<u64>,
}

/// Dividend or split, as announced by the guest corporate-action calendar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    Dividend,
    Split,
}

/// One announced corporate action. Ex-dates are exchange-local dates, and the
/// split ratio is stated as `ratio_new` shares for every `ratio_old`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CorporateAction {
    pub kind: ActionKind,
    /// Webull listing the action belongs to.
    pub ticker_id: u64,
    /// Provider identity: the dividend id, or the split's ex-date and ratio.
    pub id: String,
    pub symbol: String,
    pub ex_date: NaiveDate,
    pub pay_date: Option<NaiveDate>,
    pub publish_date: Option<NaiveDate>,
    /// Dividend per share, when the action is a cash dividend.
    pub amount: Option<f64>,
    pub ratio_new: Option<f64>,
    pub ratio_old: Option<f64>,
    pub currency: Option<String>,
    pub plan: Option<String>,
    /// Provider status code; 1 is announced/effective in every sample seen.
    pub status: Option<i64>,
}

impl CorporateAction {
    /// `10:1` for a 10-for-1 split, `2:3` for a reverse split.
    pub fn ratio_label(&self) -> Option<String> {
        let (new, old) = (self.ratio_new?, self.ratio_old?);
        (new > 0.0 && old > 0.0).then(|| format!("{}:{}", compact(new), compact(old)))
    }
}

fn compact(value: f64) -> String {
    if (value.fract()).abs() < 1e-9 {
        format!("{value:.0}")
    } else {
        format!("{value:.4}")
    }
}

/// One reported or scheduled earnings event.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EarningsEvent {
    pub symbol: String,
    pub fiscal_year: i32,
    pub fiscal_quarter: i32,
    pub release_date: NaiveDate,
    pub release_at: Option<DateTime<Utc>>,
    pub actual_eps: Option<f64>,
    pub estimated_eps: Option<f64>,
    pub actual_revenue: Option<f64>,
    pub estimated_revenue: Option<f64>,
    pub estimate_date: Option<NaiveDate>,
    pub upcoming: bool,
    pub time_period: Option<u8>,
}

impl EarningsEvent {
    pub fn surprise_eps(&self) -> Option<f64> {
        surprise(self.actual_eps, self.estimated_eps)
    }

    pub fn surprise_revenue(&self) -> Option<f64> {
        surprise(self.actual_revenue, self.estimated_revenue)
    }

    pub fn period_label(&self) -> String {
        format!("FY{} Q{}", self.fiscal_year, self.fiscal_quarter)
    }
}

fn surprise(actual: Option<f64>, estimate: Option<f64>) -> Option<f64> {
    let (actual, estimate) = (actual?, estimate?);
    (estimate.abs() > 1e-9 && actual.is_finite() && estimate.is_finite())
        .then(|| (actual - estimate) / estimate.abs())
}

pub(crate) fn number(value: Option<&Value>) -> Option<f64> {
    match value? {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
    .filter(|value| value.is_finite())
}

pub(crate) fn integer(value: Option<&Value>) -> Option<i64> {
    match value? {
        Value::Number(number) => number.as_i64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

pub(crate) fn text(value: Option<&Value>) -> Option<String> {
    value?
        .as_str()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

pub(crate) fn date(value: Option<&Value>) -> Option<NaiveDate> {
    let text = text(value)?;
    NaiveDate::parse_from_str(&text, "%Y-%m-%d").ok()
}

pub(crate) fn timestamp(value: Option<&Value>) -> Option<DateTime<Utc>> {
    let text = text(value)?;
    DateTime::parse_from_str(&text, "%Y-%m-%dT%H:%M:%S%.3f%z")
        .ok()
        .map(|value| value.with_timezone(&Utc))
        .or_else(|| {
            DateTime::parse_from_rfc3339(&text)
                .ok()
                .map(|value| value.with_timezone(&Utc))
        })
}
