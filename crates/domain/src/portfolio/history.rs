//! Account portfolio-history payloads and derived performance.

use super::range::{EquityRange, IntradayReporting, EXTERNAL_CASHFLOW_TYPES};
use crate::decimal;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use chrono_tz::America::New_York;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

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
