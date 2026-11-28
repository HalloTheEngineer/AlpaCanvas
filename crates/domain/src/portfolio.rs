//! Account portfolio-history payloads and range presets.

use crate::decimal;
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum PortfolioRange {
    #[serde(rename = "1D")]
    Day,
    #[serde(rename = "1W")]
    Week,
    #[default]
    #[serde(rename = "1M")]
    Month,
    #[serde(rename = "3M")]
    Quarter,
    #[serde(rename = "1Y")]
    Year,
    #[serde(rename = "all")]
    All,
}

impl PortfolioRange {
    pub const fn all() -> &'static [PortfolioRange] {
        &[
            Self::Day,
            Self::Week,
            Self::Month,
            Self::Quarter,
            Self::Year,
            Self::All,
        ]
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "ALL",
            _ => self.as_str(),
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Day => "1D",
            Self::Week => "1W",
            Self::Month => "1M",
            Self::Quarter => "3M",
            Self::Year => "1Y",
            Self::All => "all",
        }
    }

    /// Value for the API period query parameter.
    pub const fn period(self) -> &'static str {
        match self {
            Self::Day => "1D",
            Self::Week => "1W",
            Self::Month => "1M",
            Self::Quarter => "3M",
            Self::Year => "1A",
            Self::All => "all",
        }
    }

    /// Preferred API resolution for this range.
    pub const fn timeframe(self) -> &'static str {
        match self {
            Self::Day => "1Min",
            Self::Week => "5Min",
            Self::Month => "1H",
            Self::Quarter | Self::Year | Self::All => "1D",
        }
    }

    pub const fn from_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(Self::Day),
            1 => Some(Self::Week),
            2 => Some(Self::Month),
            3 => Some(Self::Quarter),
            4 => Some(Self::Year),
            5 => Some(Self::All),
            _ => None,
        }
    }

    pub const fn index(self) -> usize {
        match self {
            Self::Day => 0,
            Self::Week => 1,
            Self::Month => 2,
            Self::Quarter => 3,
            Self::Year => 4,
            Self::All => 5,
        }
    }
}

impl fmt::Display for PortfolioRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for PortfolioRange {
    type Err = String;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        let key: String = raw
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '_' && *c != '-')
            .collect::<String>()
            .to_ascii_lowercase();
        match key.as_str() {
            "1d" | "day" => Ok(Self::Day),
            "1w" | "week" => Ok(Self::Week),
            "1m" | "month" => Ok(Self::Month),
            "3m" | "quarter" | "3months" => Ok(Self::Quarter),
            "1y" | "1a" | "year" => Ok(Self::Year),
            "all" => Ok(Self::All),
            _ => Err(format!(
                "unknown portfolio range {raw:?} (use 1D, 1W, 1M, 3M, 1Y, or all)"
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EquityPoint {
    pub time: DateTime<Utc>,
    pub equity: Decimal,
}

/// The raw portfolio-history response before timestamps and equity are zipped.
#[derive(Debug, Clone, Deserialize)]
pub struct PortfolioHistoryResponse {
    #[serde(default, deserialize_with = "decimal::opt")]
    pub base_value: Option<Decimal>,
    #[serde(default)]
    pub base_value_asof: Option<NaiveDate>,
    #[serde(default, deserialize_with = "decimal::opt_vec")]
    pub equity: Vec<Option<Decimal>>,
    #[serde(default)]
    pub timestamp: Vec<i64>,
    #[serde(default)]
    pub timeframe: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PortfolioHistory {
    pub range: PortfolioRange,
    pub timeframe: String,
    pub base_value: Option<Decimal>,
    pub base_value_asof: Option<NaiveDate>,
    pub points: Vec<EquityPoint>,
}

impl PortfolioHistory {
    pub fn from_response(response: PortfolioHistoryResponse, range: PortfolioRange) -> Self {
        let mut points = response
            .timestamp
            .iter()
            .zip(response.equity.iter())
            .filter_map(|(timestamp, equity)| {
                let equity = (*equity)?;
                let time = DateTime::from_timestamp(*timestamp, 0)?;
                Some(EquityPoint { time, equity })
            })
            .collect::<Vec<_>>();
        points.sort_by_key(|point| point.time);
        points.dedup_by_key(|point| point.time);

        Self {
            range,
            timeframe: response
                .timeframe
                .unwrap_or_else(|| range.timeframe().to_string()),
            base_value: response.base_value,
            base_value_asof: response.base_value_asof,
            points,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    pub fn latest(&self) -> Option<&EquityPoint> {
        self.points.last()
    }

    pub fn base(&self) -> Option<Decimal> {
        self.base_value
            .filter(|value| !value.is_zero())
            .or_else(|| self.points.first().map(|point| point.equity))
            .filter(|value| !value.is_zero())
    }

    pub fn change(&self) -> Option<Decimal> {
        Some(self.latest()?.equity - self.base()?)
    }

    /// Fractional change from the base value, e.g. 0.012 for +1.2%.
    pub fn change_pct(&self) -> Option<Decimal> {
        let base = self.base()?;
        if base.is_zero() {
            return None;
        }
        Some((self.latest()?.equity - base) / base)
    }

    pub fn high(&self) -> Option<Decimal> {
        self.points.iter().map(|point| point.equity).max()
    }

    pub fn low(&self) -> Option<Decimal> {
        self.points.iter().map(|point| point.equity).min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn history(
        equity: &[Option<Decimal>],
        timestamps: &[i64],
        base: Option<Decimal>,
    ) -> PortfolioHistory {
        let response = PortfolioHistoryResponse {
            base_value: base,
            base_value_asof: None,
            equity: equity.to_vec(),
            timestamp: timestamps.to_vec(),
            timeframe: Some("1D".to_string()),
        };
        PortfolioHistory::from_response(response, PortfolioRange::Month)
    }

    #[test]
    fn ranges_map_to_api_periods_and_timeframes() {
        assert_eq!(PortfolioRange::Day.period(), "1D");
        assert_eq!(PortfolioRange::Day.timeframe(), "1Min");
        assert_eq!(PortfolioRange::Year.period(), "1A");
        assert_eq!(PortfolioRange::Year.timeframe(), "1D");
        assert_eq!(PortfolioRange::All.to_string(), "all");
        assert_eq!(PortfolioRange::All.label(), "ALL");
        assert_eq!(
            "3m".parse::<PortfolioRange>().unwrap(),
            PortfolioRange::Quarter
        );
    }

    #[test]
    fn response_skips_nulls_and_sorts_by_time() {
        let history = history(
            &[
                Some(Decimal::from(3)),
                None,
                Some(Decimal::from(2)),
                Some(Decimal::from(5)),
            ],
            &[300, 400, 100, 200],
            Some(Decimal::from(2)),
        );
        assert_eq!(history.points.len(), 3);
        assert_eq!(history.points[0].equity, Decimal::from(2));
        assert_eq!(history.points[1].equity, Decimal::from(5));
        assert_eq!(history.points[2].equity, Decimal::from(3));
        assert_eq!(history.change(), Some(Decimal::from(1)));
        assert_eq!(history.change_pct(), Some(Decimal::new(5, 1)));
        assert_eq!(history.high(), Some(Decimal::from(5)));
        assert_eq!(history.low(), Some(Decimal::from(2)));
    }

    #[test]
    fn missing_base_falls_back_to_first_point() {
        let history = history(
            &[Some(Decimal::from(10)), Some(Decimal::from(12))],
            &[1, 2],
            None,
        );
        assert_eq!(history.base(), Some(Decimal::from(10)));
        assert_eq!(history.change(), Some(Decimal::from(2)));
    }
}
