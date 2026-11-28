//! Account portfolio-history payloads, range presets, and adjustments.

use crate::decimal;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use chrono_tz::America::New_York;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::{fmt, str::FromStr};

/// Activity types treated as external cash transfers.
pub const EXTERNAL_CASHFLOW_TYPES: [&str; 3] = ["JNLC", "CSD", "CSW"];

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

/// A preset range or an explicit start/end date pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EquityRange {
    Preset { range: PortfolioRange },
    Custom { start: NaiveDate, end: NaiveDate },
}

impl Default for EquityRange {
    fn default() -> Self {
        Self::Preset {
            range: PortfolioRange::Month,
        }
    }
}

impl EquityRange {
    pub const fn preset(range: PortfolioRange) -> Self {
        Self::Preset { range }
    }

    pub const fn is_custom(self) -> bool {
        matches!(self, Self::Custom { .. })
    }

    pub const fn preset_range(self) -> Option<PortfolioRange> {
        match self {
            Self::Preset { range } => Some(range),
            Self::Custom { .. } => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Preset { range } => range.as_str(),
            Self::Custom { .. } => "custom",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Preset { range } => range.label(),
            Self::Custom { .. } => "CUSTOM",
        }
    }

    pub fn description(self) -> String {
        match self {
            Self::Preset { range } => range.label().to_string(),
            Self::Custom { start, end } => {
                format!("{} – {}", start.format("%b %-d"), end.format("%b %-d"))
            }
        }
    }

    pub fn timeframe(self) -> &'static str {
        match self {
            Self::Preset { range } => range.timeframe(),
            Self::Custom { start, end } => {
                let days = (end - start).num_days() + 1;
                if days <= 2 {
                    "1Min"
                } else if days <= 7 {
                    "5Min"
                } else if days <= 30 {
                    "1H"
                } else {
                    "1D"
                }
            }
        }
    }

    pub fn cache_key(self) -> String {
        match self {
            Self::Preset { range } => range.as_str().to_string(),
            Self::Custom { start, end } => {
                format!("custom-{}-{}", start.format("%Y%m%d"), end.format("%Y%m%d"))
            }
        }
    }

    pub fn start(self) -> Option<NaiveDate> {
        match self {
            Self::Preset { .. } => None,
            Self::Custom { start, .. } => Some(start),
        }
    }

    pub fn end(self) -> Option<NaiveDate> {
        match self {
            Self::Preset { .. } => None,
            Self::Custom { end, .. } => Some(end),
        }
    }

    pub fn is_valid(self) -> bool {
        match self {
            Self::Preset { .. } => true,
            Self::Custom { start, end } => start <= end,
        }
    }
}

impl fmt::Display for EquityRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.description())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum IntradayReporting {
    #[default]
    MarketHours,
    ExtendedHours,
}

impl IntradayReporting {
    pub const fn as_api(self) -> &'static str {
        match self {
            Self::MarketHours => "market_hours",
            Self::ExtendedHours => "extended_hours",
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
    #[serde(default, deserialize_with = "decimal::opt_vec_map")]
    pub cashflow: HashMap<String, Vec<Option<Decimal>>>,
    #[serde(default)]
    pub timestamp: Vec<i64>,
    #[serde(default)]
    pub timeframe: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BenchmarkSeries {
    pub symbol: String,
    pub points: Vec<EquityPoint>,
}

impl BenchmarkSeries {
    /// Align benchmark closes to the displayed equity window, forward-filling
    /// gaps. Bars before the first equity point are ignored so the comparison
    /// starts where the chart starts.
    pub fn aligned_closes(&self, equity: &[EquityPoint], daily: bool) -> Vec<Option<f64>> {
        let Some(first_equity) = equity.first() else {
            return Vec::new();
        };
        if self.points.is_empty() {
            return vec![None; equity.len()];
        }

        let mut points = self.points.clone();
        points.sort_by_key(|point| point.time);

        if daily {
            let start = first_equity.time.date_naive();
            let mut closes: Vec<(NaiveDate, f64)> = Vec::new();
            for point in &points {
                let date = point.time.date_naive();
                if date < start {
                    continue;
                }
                if let Some((last_date, last_value)) = closes.last_mut() {
                    if *last_date == date {
                        *last_value = as_f64(point.equity);
                        continue;
                    }
                }
                closes.push((date, as_f64(point.equity)));
            }
            if closes.is_empty() {
                return vec![None; equity.len()];
            }

            let mut result = Vec::with_capacity(equity.len());
            let mut cursor = 0usize;
            for point in equity {
                let date = point.time.date_naive();
                while cursor + 1 < closes.len() && closes[cursor + 1].0 <= date {
                    cursor += 1;
                }
                result.push((closes[cursor].0 <= date).then_some(closes[cursor].1));
            }
            return result;
        }

        points.retain(|point| point.time >= first_equity.time);
        if points.is_empty() {
            return vec![None; equity.len()];
        }

        let mut result = Vec::with_capacity(equity.len());
        let mut cursor = 0usize;
        for point in equity {
            while cursor + 1 < points.len() && points[cursor + 1].time <= point.time {
                cursor += 1;
            }
            result
                .push((points[cursor].time <= point.time).then_some(as_f64(points[cursor].equity)));
        }
        result
    }

    /// Normalize the benchmark to the first displayed equity value so both
    /// curves start from the same point.
    pub fn normalized_dollars(&self, equity: &[EquityPoint], daily: bool) -> Vec<Option<f64>> {
        let Some(first_equity) = equity.first() else {
            return Vec::new();
        };
        let anchor = as_f64(first_equity.equity);
        if anchor == 0.0 {
            return Vec::new();
        }
        let aligned = self.aligned_closes(equity, daily);
        let Some(first) = aligned.iter().flatten().next().copied() else {
            return Vec::new();
        };
        if first == 0.0 {
            return Vec::new();
        }
        aligned
            .into_iter()
            .map(|value| value.map(|value| anchor * value / first))
            .collect()
    }

    /// Benchmark return over the displayed equity window.
    pub fn period_return(&self, equity: &[EquityPoint], daily: bool) -> Option<f64> {
        let aligned = self.aligned_closes(equity, daily);
        let first = aligned.iter().flatten().next().copied()?;
        let last = aligned.iter().flatten().last().copied()?;
        if first == 0.0 {
            return None;
        }
        Some(last / first - 1.0)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PortfolioHistory {
    pub range: EquityRange,
    pub reporting: IntradayReporting,
    pub timeframe: String,
    pub base_value: Option<Decimal>,
    pub base_value_asof: Option<NaiveDate>,
    pub points: Vec<EquityPoint>,
    /// Net external cashflow per point, aligned with the points vector.
    #[serde(default)]
    pub cashflows: Vec<Decimal>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PortfolioSummary {
    pub latest: Option<Decimal>,
    pub latest_time: Option<DateTime<Utc>>,
    pub base: Option<Decimal>,
    pub change: Option<Decimal>,
    pub change_pct: Option<Decimal>,
    pub high: Option<Decimal>,
    pub low: Option<Decimal>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DailyReturn {
    pub date: NaiveDate,
    pub fraction: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MonthlyReturn {
    pub year: i32,
    pub month: u32,
    pub fraction: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drawdown {
    pub fraction: f64,
    pub peak_time: DateTime<Utc>,
    pub trough_time: DateTime<Utc>,
    pub recovery_time: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct PortfolioPerformance {
    pub period_return: Option<f64>,
    pub max_drawdown: Option<Drawdown>,
    pub best_day: Option<DailyReturn>,
    pub worst_day: Option<DailyReturn>,
    pub average_daily_return: Option<f64>,
    pub volatility: Option<f64>,
    pub positive_days: usize,
    pub total_days: usize,
    pub monthly_returns: Vec<MonthlyReturn>,
}

impl PortfolioHistory {
    pub fn from_response(
        response: PortfolioHistoryResponse,
        range: EquityRange,
        reporting: IntradayReporting,
    ) -> Self {
        let mut rows = Vec::new();
        for (index, timestamp) in response.timestamp.iter().enumerate() {
            let Some(equity) = response.equity.get(index).copied().flatten() else {
                continue;
            };
            let Some(time) = DateTime::from_timestamp(*timestamp, 0) else {
                continue;
            };
            let flow = response
                .cashflow
                .iter()
                .filter(|(kind, _)| EXTERNAL_CASHFLOW_TYPES.contains(&kind.as_str()))
                .map(|(_, values)| values.get(index).copied().flatten().unwrap_or_default())
                .sum::<Decimal>();
            rows.push((time, equity, flow));
        }
        rows.sort_by_key(|(time, _, _)| *time);
        rows.dedup_by_key(|(time, _, _)| *time);

        let points = rows
            .iter()
            .map(|(time, equity, _)| EquityPoint {
                time: *time,
                equity: *equity,
            })
            .collect::<Vec<_>>();
        let cashflows = rows.iter().map(|(_, _, flow)| *flow).collect();

        Self {
            range,
            reporting,
            timeframe: response
                .timeframe
                .unwrap_or_else(|| range.timeframe().to_string()),
            base_value: response.base_value,
            base_value_asof: response.base_value_asof,
            points,
            cashflows,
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

    /// Remove external cash transfers from the curve, relative to the first point.
    ///
    /// Flows are treated as the net amount during each time window, matching
    /// Alpaca's portfolio-history examples. If the data is absent or does not
    /// align, the raw points are returned unchanged.
    pub fn adjusted_points(&self) -> Vec<EquityPoint> {
        if self.cashflows.len() != self.points.len()
            || self.cashflows.iter().all(|flow| flow.is_zero())
        {
            return self.points.clone();
        }
        let first_cumulative = self.cashflows.first().copied().unwrap_or_default();
        let mut cumulative = Decimal::ZERO;
        self.points
            .iter()
            .zip(self.cashflows.iter())
            .map(|(point, flow)| {
                cumulative += *flow;
                EquityPoint {
                    time: point.time,
                    equity: point.equity - (cumulative - first_cumulative),
                }
            })
            .collect()
    }

    pub fn points_for(&self, adjust_cashflows: bool) -> Vec<EquityPoint> {
        if adjust_cashflows {
            self.adjusted_points()
        } else {
            self.points.clone()
        }
    }

    pub fn summary(&self, adjust_cashflows: bool) -> PortfolioSummary {
        let points = self.points_for(adjust_cashflows);
        let latest = points.last();
        let base = if adjust_cashflows {
            points
                .first()
                .map(|point| point.equity)
                .filter(|value| !value.is_zero())
        } else {
            self.base()
        };
        let change = latest.and_then(|point| base.map(|base| point.equity - base));
        let change_pct = base.and_then(|base| {
            if base.is_zero() {
                None
            } else {
                change.map(|change| change / base)
            }
        });
        PortfolioSummary {
            latest: latest.map(|point| point.equity),
            latest_time: latest.map(|point| point.time),
            base,
            change,
            change_pct,
            high: points.iter().map(|point| point.equity).max(),
            low: points.iter().map(|point| point.equity).min(),
        }
    }

    /// Fractional return from the first to the last displayed point.
    pub fn window_return(&self, adjust_cashflows: bool) -> Option<f64> {
        let points = self.points_for(adjust_cashflows);
        let first = as_f64(points.first()?.equity);
        let last = as_f64(points.last()?.equity);
        if first == 0.0 {
            return None;
        }
        Some(last / first - 1.0)
    }

    pub fn performance(&self, adjust_cashflows: bool) -> PortfolioPerformance {
        let points = self.points_for(adjust_cashflows);
        let summary = self.summary(adjust_cashflows);
        let daily = self.daily_returns(&points);
        let best_day = daily
            .iter()
            .copied()
            .max_by(|left, right| left.fraction.total_cmp(&right.fraction));
        let worst_day = daily
            .iter()
            .copied()
            .min_by(|left, right| left.fraction.total_cmp(&right.fraction));
        let total_days = daily.len();
        let positive_days = daily.iter().filter(|day| day.fraction > 0.0).count();
        let average_daily_return = if daily.is_empty() {
            None
        } else {
            Some(daily.iter().map(|day| day.fraction).sum::<f64>() / total_days as f64)
        };
        let volatility = average_daily_return.and_then(|mean| {
            if total_days < 2 {
                return None;
            }
            let variance = daily
                .iter()
                .map(|day| (day.fraction - mean).powi(2))
                .sum::<f64>()
                / (total_days as f64 - 1.0);
            Some(variance.sqrt())
        });

        PortfolioPerformance {
            period_return: summary.change_pct.map(as_f64),
            max_drawdown: self.max_drawdown(&points),
            best_day,
            worst_day,
            average_daily_return,
            volatility,
            positive_days,
            total_days,
            monthly_returns: self.monthly_returns(&points),
        }
    }

    fn daily_returns(&self, points: &[EquityPoint]) -> Vec<DailyReturn> {
        if points.len() < 2 {
            return Vec::new();
        }
        let daily = self.timeframe == "1D";
        let mut closes: Vec<(NaiveDate, Decimal)> = Vec::new();
        for point in points {
            let date = if daily {
                point.time.date_naive()
            } else {
                point.time.with_timezone(&New_York).date_naive()
            };
            if let Some((last_date, last_value)) = closes.last_mut() {
                if *last_date == date {
                    *last_value = point.equity;
                    continue;
                }
            }
            closes.push((date, point.equity));
        }
        let mut returns = Vec::new();
        for pair in closes.windows(2) {
            let previous = as_f64(pair[0].1);
            let current = as_f64(pair[1].1);
            if previous != 0.0 {
                returns.push(DailyReturn {
                    date: pair[1].0,
                    fraction: current / previous - 1.0,
                });
            }
        }
        returns
    }

    fn monthly_returns(&self, points: &[EquityPoint]) -> Vec<MonthlyReturn> {
        let Some(first) = points.first() else {
            return Vec::new();
        };
        let daily = self.timeframe == "1D";
        let mut months: Vec<(i32, u32, Decimal)> = Vec::new();
        for point in points {
            let date = if daily {
                point.time.date_naive()
            } else {
                point.time.with_timezone(&New_York).date_naive()
            };
            let year = date.year();
            let month = date.month();
            if let Some((last_year, last_month, last_value)) = months.last_mut() {
                if *last_year == year && *last_month == month {
                    *last_value = point.equity;
                    continue;
                }
            }
            months.push((year, month, point.equity));
        }

        let mut returns = Vec::new();
        let mut previous = first.equity;
        for (index, (year, month, last)) in months.iter().enumerate() {
            let base = if index == 0 { first.equity } else { previous };
            if !base.is_zero() {
                returns.push(MonthlyReturn {
                    year: *year,
                    month: *month,
                    fraction: as_f64(*last - base) / as_f64(base),
                });
            }
            previous = *last;
        }
        returns
    }

    fn max_drawdown(&self, points: &[EquityPoint]) -> Option<Drawdown> {
        let first = points.first()?;
        let mut peak = as_f64(first.equity);
        let mut peak_time = first.time;
        let mut max_fraction = 0.0;
        let mut peak_at_trough = peak_time;
        let mut trough_time = first.time;
        let mut peak_value_for_recovery = peak;
        for point in points.iter().skip(1) {
            let value = as_f64(point.equity);
            if value > peak {
                peak = value;
                peak_time = point.time;
            }
            if peak > 0.0 {
                let drawdown = (peak - value) / peak;
                if drawdown > max_fraction {
                    max_fraction = drawdown;
                    peak_at_trough = peak_time;
                    trough_time = point.time;
                    peak_value_for_recovery = peak;
                }
            }
        }
        if max_fraction <= 0.0 {
            return None;
        }
        let recovery_time = points
            .iter()
            .find(|point| {
                point.time > trough_time && as_f64(point.equity) >= peak_value_for_recovery
            })
            .map(|point| point.time);
        Some(Drawdown {
            fraction: max_fraction,
            peak_time: peak_at_trough,
            trough_time,
            recovery_time,
        })
    }

    pub fn has_cashflows(&self) -> bool {
        self.cashflows.iter().any(|flow| !flow.is_zero())
    }
}

fn as_f64(value: Decimal) -> f64 {
    f64::try_from(value).unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn history(
        equity: &[Option<Decimal>],
        timestamps: &[i64],
        base: Option<Decimal>,
        cashflow: HashMap<String, Vec<Option<Decimal>>>,
    ) -> PortfolioHistory {
        let response = PortfolioHistoryResponse {
            base_value: base,
            base_value_asof: None,
            equity: equity.to_vec(),
            cashflow,
            timestamp: timestamps.to_vec(),
            timeframe: Some("1D".to_string()),
        };
        PortfolioHistory::from_response(
            response,
            EquityRange::preset(PortfolioRange::Month),
            IntradayReporting::MarketHours,
        )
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
    fn custom_ranges_choose_resolution_and_cache_key() {
        let start = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        let end = NaiveDate::from_ymd_opt(2026, 1, 31).unwrap();
        let range = EquityRange::Custom { start, end };
        assert_eq!(range.timeframe(), "1D");
        assert_eq!(range.cache_key(), "custom-20260101-20260131");
        assert_eq!(range.description(), "Jan 1 – Jan 31");
        assert!(range.is_valid());
        assert!(!EquityRange::Custom {
            start: end,
            end: start
        }
        .is_valid());

        let two_days = EquityRange::Custom {
            start,
            end: NaiveDate::from_ymd_opt(2026, 1, 2).unwrap(),
        };
        assert_eq!(two_days.timeframe(), "1Min");
        let seven_days = EquityRange::Custom {
            start,
            end: NaiveDate::from_ymd_opt(2026, 1, 7).unwrap(),
        };
        assert_eq!(seven_days.timeframe(), "5Min");
        let thirty_days = EquityRange::Custom {
            start,
            end: NaiveDate::from_ymd_opt(2026, 1, 30).unwrap(),
        };
        assert_eq!(thirty_days.timeframe(), "1H");
        let thirty_one_days = EquityRange::Custom {
            start,
            end: NaiveDate::from_ymd_opt(2026, 1, 31).unwrap(),
        };
        assert_eq!(thirty_one_days.timeframe(), "1D");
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
            HashMap::new(),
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
            HashMap::new(),
        );
        assert_eq!(history.base(), Some(Decimal::from(10)));
        assert_eq!(history.change(), Some(Decimal::from(2)));
    }

    #[test]
    fn null_cashflow_is_accepted() {
        let response: PortfolioHistoryResponse = serde_json::from_str(
            r#"{"base_value":100,"equity":[100,101],"cashflow":null,"timestamp":[1,2],"timeframe":"1D"}"#,
        )
        .unwrap();
        let history = PortfolioHistory::from_response(
            response,
            EquityRange::preset(PortfolioRange::Month),
            IntradayReporting::MarketHours,
        );
        assert_eq!(history.points.len(), 2);
        assert!(history.cashflows.iter().all(|flow| flow.is_zero()));
    }

    fn point(timestamp: i64, value: i64) -> EquityPoint {
        EquityPoint {
            time: DateTime::from_timestamp(timestamp, 0).unwrap(),
            equity: Decimal::from(value),
        }
    }

    fn date_timestamp(year: i32, month: u32, day: u32) -> i64 {
        NaiveDate::from_ymd_opt(year, month, day)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap()
            .and_utc()
            .timestamp()
    }

    #[test]
    fn benchmark_ignores_bars_before_the_equity_window() {
        let equity = vec![
            point(date_timestamp(2026, 1, 3), 1000),
            point(date_timestamp(2026, 1, 4), 1100),
        ];
        let benchmark = BenchmarkSeries {
            symbol: "SPY".to_string(),
            points: vec![
                point(date_timestamp(2026, 1, 1), 50),
                point(date_timestamp(2026, 1, 3), 100),
                point(date_timestamp(2026, 1, 4), 110),
            ],
        };
        assert_eq!(
            benchmark.aligned_closes(&equity, true),
            vec![Some(100.0), Some(110.0)]
        );
        assert_eq!(
            benchmark.normalized_dollars(&equity, true),
            vec![Some(1000.0), Some(1100.0)]
        );
        assert!((benchmark.period_return(&equity, true).unwrap() - 0.1).abs() < 1e-9);
    }

    #[test]
    fn benchmark_forward_fills_intraday_gaps() {
        let start = date_timestamp(2026, 1, 2);
        let equity = vec![
            point(start + 14 * 3600 + 30 * 60, 1000),
            point(start + 14 * 3600 + 45 * 60, 1050),
            point(start + 15 * 3600, 1100),
        ];
        let benchmark = BenchmarkSeries {
            symbol: "SPY".to_string(),
            points: vec![
                point(start + 13 * 3600, 90),
                point(start + 14 * 3600 + 30 * 60, 100),
                point(start + 15 * 3600, 105),
            ],
        };
        assert_eq!(
            benchmark.aligned_closes(&equity, false),
            vec![Some(100.0), Some(100.0), Some(105.0)]
        );
        assert_eq!(
            benchmark.normalized_dollars(&equity, false),
            vec![Some(1000.0), Some(1000.0), Some(1050.0)]
        );
        assert!((benchmark.period_return(&equity, false).unwrap() - 0.05).abs() < 1e-9);
    }

    #[test]
    fn benchmark_handles_empty_unsorted_and_out_of_window_bars() {
        let equity = vec![
            point(date_timestamp(2026, 1, 3), 1000),
            point(date_timestamp(2026, 1, 4), 1100),
        ];
        let empty = BenchmarkSeries {
            symbol: "SPY".to_string(),
            points: Vec::new(),
        };
        assert_eq!(empty.aligned_closes(&equity, true), vec![None, None]);
        assert!(empty.normalized_dollars(&equity, true).is_empty());
        assert!(empty.period_return(&equity, true).is_none());

        let before = BenchmarkSeries {
            symbol: "SPY".to_string(),
            points: vec![point(date_timestamp(2026, 1, 1), 50)],
        };
        assert_eq!(before.aligned_closes(&equity, true), vec![None, None]);

        let unsorted = BenchmarkSeries {
            symbol: "SPY".to_string(),
            points: vec![
                point(date_timestamp(2026, 1, 4), 110),
                point(date_timestamp(2026, 1, 3), 100),
            ],
        };
        assert_eq!(
            unsorted.aligned_closes(&equity, true),
            vec![Some(100.0), Some(110.0)]
        );
    }

    #[test]
    fn window_return_uses_the_displayed_points() {
        let history = history(
            &[Some(Decimal::from(100)), Some(Decimal::from(120))],
            &[date_timestamp(2026, 1, 2), date_timestamp(2026, 1, 3)],
            Some(Decimal::from(90)),
            HashMap::new(),
        );
        assert!((history.window_return(false).unwrap() - 0.2).abs() < 1e-9);
        assert!(
            (history.performance(false).period_return.unwrap() - (120.0 / 90.0 - 1.0)).abs() < 1e-9
        );
    }

    #[test]
    fn cashflows_are_removed_relative_to_the_first_point() {
        let mut cashflow = HashMap::new();
        cashflow.insert(
            "CSD".to_string(),
            vec![
                Some(Decimal::ZERO),
                Some(Decimal::from(50)),
                Some(Decimal::ZERO),
            ],
        );
        cashflow.insert(
            "DIV".to_string(),
            vec![
                Some(Decimal::ZERO),
                Some(Decimal::from(25)),
                Some(Decimal::ZERO),
            ],
        );
        let history = history(
            &[
                Some(Decimal::from(100)),
                Some(Decimal::from(150)),
                Some(Decimal::from(160)),
            ],
            &[1, 2, 3],
            Some(Decimal::from(100)),
            cashflow,
        );
        let raw = history.summary(false);
        assert_eq!(raw.change, Some(Decimal::from(60)));
        let adjusted = history.summary(true);
        assert_eq!(adjusted.latest, Some(Decimal::from(110)));
        assert_eq!(adjusted.base, Some(Decimal::from(100)));
        assert_eq!(adjusted.change, Some(Decimal::from(10)));
        assert_eq!(adjusted.change_pct, Some(Decimal::new(1, 1)));
        assert!(history.has_cashflows());
    }

    #[test]
    fn performance_computes_returns_and_drawdown() {
        let history = history(
            &[
                Some(Decimal::from(100)),
                Some(Decimal::from(120)),
                Some(Decimal::from(90)),
                Some(Decimal::from(110)),
                Some(Decimal::from(130)),
            ],
            &[1, 86_401, 172_801, 259_201, 345_601],
            Some(Decimal::from(100)),
            HashMap::new(),
        );
        let performance = history.performance(false);
        assert!((performance.period_return.unwrap() - 0.3).abs() < 1e-9);
        let drawdown = performance.max_drawdown.unwrap();
        assert!((drawdown.fraction - 0.25).abs() < 1e-9);
        assert!((performance.best_day.unwrap().fraction - (110.0 / 90.0 - 1.0)).abs() < 1e-9);
        assert!((performance.worst_day.unwrap().fraction + 0.25).abs() < 1e-9);
        assert_eq!(performance.positive_days, 3);
        assert_eq!(performance.total_days, 4);
        assert!(performance.volatility.unwrap() > 0.0);
        assert_eq!(performance.monthly_returns.len(), 1);
    }

    #[test]
    fn adjusted_performance_removes_external_flows() {
        let mut cashflow = HashMap::new();
        cashflow.insert(
            "CSD".to_string(),
            vec![
                Some(Decimal::ZERO),
                Some(Decimal::from(50)),
                Some(Decimal::ZERO),
            ],
        );
        let history = history(
            &[
                Some(Decimal::from(100)),
                Some(Decimal::from(150)),
                Some(Decimal::from(160)),
            ],
            &[1, 2, 3],
            Some(Decimal::from(100)),
            cashflow,
        );
        let performance = history.performance(true);
        assert!((performance.period_return.unwrap() - 0.1).abs() < 1e-9);
        assert!(performance.max_drawdown.is_none());
    }

    #[test]
    fn monthly_returns_span_calendar_months() {
        fn timestamp(year: i32, month: u32, day: u32) -> i64 {
            NaiveDate::from_ymd_opt(year, month, day)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap()
                .and_utc()
                .timestamp()
        }
        let history = history(
            &[
                Some(Decimal::from(100)),
                Some(Decimal::from(110)),
                Some(Decimal::from(121)),
            ],
            &[
                timestamp(2026, 1, 1),
                timestamp(2026, 1, 31),
                timestamp(2026, 2, 28),
            ],
            Some(Decimal::from(100)),
            HashMap::new(),
        );
        let performance = history.performance(false);
        assert_eq!(performance.monthly_returns.len(), 2);
        assert!((performance.monthly_returns[0].fraction - 0.1).abs() < 1e-9);
        assert!((performance.monthly_returns[1].fraction - 0.1).abs() < 1e-9);
    }

    #[test]
    fn cashflows_without_aligned_data_fall_back_to_raw() {
        let mut cashflow = HashMap::new();
        cashflow.insert("CSD".to_string(), vec![Some(Decimal::from(50))]);
        let history = history(
            &[Some(Decimal::from(100)), Some(Decimal::from(150))],
            &[1, 2],
            Some(Decimal::from(100)),
            cashflow,
        );
        assert_eq!(history.adjusted_points(), history.points);
    }
}
