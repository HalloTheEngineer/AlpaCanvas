//! Pure geometry and labels for the account equity chart.
//!
//! Like the candlestick layout, the x axis is index-based so overnight and
//! weekend gaps stay compressed. Daily portfolio-history timestamps are
//! formatted in UTC; intraday timestamps use New York time.

use crate::{nice_step, Rect};
use alpa_domain::{EquityPoint, EquityRange, PortfolioRange};
use chrono::{DateTime, Utc};
use chrono_tz::America::New_York;

const LEFT: f64 = 10.0;
const RIGHT: f64 = 90.0;
const TOP: f64 = 54.0;
const BOTTOM: f64 = 30.0;
const TICK_TARGET: usize = 5;

#[derive(Debug, Clone)]
pub struct EquityPlotPoint {
    pub time: DateTime<Utc>,
    pub equity: f64,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone)]
pub struct EquityYTick {
    pub value: f64,
    pub y: f64,
}

#[derive(Debug, Clone)]
pub struct EquityXTick {
    pub label: String,
    pub x: f64,
}

#[derive(Debug, Clone)]
pub struct EquityLayout {
    pub plot: Rect,
    pub points: Vec<EquityPlotPoint>,
    pub y_ticks: Vec<EquityYTick>,
    pub x_ticks: Vec<EquityXTick>,
    pub lo: f64,
    pub hi: f64,
    pub base_y: Option<f64>,
    pub slot: f64,
}

impl EquityLayout {
    pub fn value_to_y(&self, value: f64) -> f64 {
        if self.hi <= self.lo {
            return self.plot.y + self.plot.h / 2.0;
        }
        self.plot.y + (self.hi - value) / (self.hi - self.lo) * self.plot.h
    }

    pub fn y_to_value(&self, y: f64) -> f64 {
        if self.plot.h <= 0.0 {
            return self.lo;
        }
        let ratio = ((y - self.plot.y) / self.plot.h).clamp(0.0, 1.0);
        self.hi - ratio * (self.hi - self.lo)
    }

    /// Nearest point under the pointer. Only the plot area is interactive.
    pub fn index_at(&self, x: f64, y: f64) -> Option<usize> {
        if self.points.is_empty() || !self.plot.contains(x, y) || self.slot <= 0.0 {
            return None;
        }
        let index = ((x - self.plot.x) / self.slot - 0.5).round();
        if index < 0.0 || index >= self.points.len() as f64 {
            return None;
        }
        Some(index as usize)
    }
}

pub fn layout(
    points: &[EquityPoint],
    base_value: Option<f64>,
    extra_values: &[f64],
    width: f64,
    height: f64,
    range: EquityRange,
    daily: bool,
) -> EquityLayout {
    let plot_width = (width - LEFT - RIGHT).max(10.0);
    let plot_height = (height - TOP - BOTTOM).max(10.0);
    let plot = Rect {
        x: LEFT,
        y: TOP,
        w: plot_width,
        h: plot_height,
    };

    if points.is_empty() || width < 160.0 || height < 140.0 {
        return EquityLayout {
            plot,
            points: Vec::new(),
            y_ticks: Vec::new(),
            x_ticks: Vec::new(),
            lo: 0.0,
            hi: 1.0,
            base_y: None,
            slot: 0.0,
        };
    }

    let mut lo = points
        .iter()
        .map(|point| crate::to_f64(point.equity))
        .chain(
            extra_values
                .iter()
                .copied()
                .filter(|value| value.is_finite()),
        )
        .fold(f64::INFINITY, f64::min);
    let mut hi = points
        .iter()
        .map(|point| crate::to_f64(point.equity))
        .chain(
            extra_values
                .iter()
                .copied()
                .filter(|value| value.is_finite()),
        )
        .fold(f64::NEG_INFINITY, f64::max);
    if let Some(base) = base_value.filter(|value| value.is_finite()) {
        let span = (hi - lo).max(1.0);
        if base >= lo - span * 0.25 && base <= hi + span * 0.25 {
            lo = lo.min(base);
            hi = hi.max(base);
        }
    }
    if !lo.is_finite() || !hi.is_finite() {
        lo = 0.0;
        hi = 1.0;
    }
    if (hi - lo).abs() < 1.0 {
        let mid = (hi + lo) / 2.0;
        lo = mid - 0.5;
        hi = mid + 0.5;
    }
    let pad = (hi - lo) * 0.08;
    lo -= pad;
    hi += pad;

    let slot = plot.w / points.len() as f64;
    let plot_points = points
        .iter()
        .enumerate()
        .map(|(index, point)| {
            let equity = crate::to_f64(point.equity);
            EquityPlotPoint {
                time: point.time,
                equity,
                x: plot.x + (index as f64 + 0.5) * slot,
                y: plot.y + (hi - equity) / (hi - lo) * plot.h,
            }
        })
        .collect::<Vec<_>>();

    let step = nice_step((hi - lo) / 4.0);
    let mut y_ticks = Vec::new();
    let mut value = (lo / step).ceil() * step;
    while value <= hi + step * 0.01 {
        y_ticks.push(EquityYTick {
            value,
            y: plot.y + (hi - value) / (hi - lo) * plot.h,
        });
        value += step;
    }

    let tick_count = points.len().min(TICK_TARGET);
    let mut x_ticks = Vec::new();
    let mut previous = None;
    for tick in 0..tick_count {
        let index = if tick_count <= 1 {
            0
        } else {
            tick * (points.len() - 1) / (tick_count - 1)
        };
        if previous == Some(index) {
            continue;
        }
        previous = Some(index);
        let point = &plot_points[index];
        x_ticks.push(EquityXTick {
            label: axis_time_label(point.time, range, daily),
            x: point.x,
        });
    }

    EquityLayout {
        plot,
        points: plot_points,
        y_ticks,
        x_ticks,
        lo,
        hi,
        base_y: base_value
            .filter(|value| value.is_finite())
            .map(|value| plot.y + (hi - value) / (hi - lo) * plot.h)
            .filter(|y| *y >= plot.y && *y <= plot.bottom()),
        slot,
    }
}

pub fn axis_time_label(time: DateTime<Utc>, range: EquityRange, daily: bool) -> String {
    if daily {
        let long = match range {
            EquityRange::Preset {
                range: PortfolioRange::Year | PortfolioRange::All,
            } => true,
            EquityRange::Custom { start, end } => (end - start).num_days() > 365,
            _ => false,
        };
        return if long {
            time.format("%b %y").to_string()
        } else {
            time.format("%b %d").to_string()
        };
    }
    let et = time.with_timezone(&New_York);
    let intraday_time = match range {
        EquityRange::Preset {
            range: PortfolioRange::Day,
        } => true,
        EquityRange::Custom { start, end } => (end - start).num_days() <= 2,
        _ => false,
    };
    if intraday_time {
        et.format("%H:%M").to_string()
    } else {
        et.format("%b %d").to_string()
    }
}

pub fn detailed_time_label(time: DateTime<Utc>, daily: bool) -> String {
    if daily {
        return time.format("%b %d %Y").to_string();
    }
    time.with_timezone(&New_York)
        .format("%b %d %H:%M")
        .to_string()
}

/// Format a dollar value for the y axis with grouped thousands and no cents.
pub fn axis_money(value: f64) -> String {
    if !value.is_finite() {
        return "-".to_string();
    }
    let rounded = value.round() as i64;
    let prefix = if rounded < 0 { "-$" } else { "$" };
    format!("{prefix}{}", grouped(rounded.abs()))
}

/// Format a dollar value with grouped thousands and two decimals.
pub fn money(value: f64) -> String {
    if !value.is_finite() {
        return "-".to_string();
    }
    let cents = (value.abs() * 100.0).round() as i64;
    let prefix = if value < 0.0 { "-$" } else { "$" };
    format!("{prefix}{}.{:02}", grouped(cents / 100), cents % 100)
}

pub fn signed_money(value: f64) -> String {
    if !value.is_finite() {
        return "-".to_string();
    }
    let sign = if value >= 0.0 { "+" } else { "-" };
    format!("{sign}{}", money(value.abs()))
}

pub fn percent(fraction: f64) -> String {
    if !fraction.is_finite() {
        return "-".to_string();
    }
    format!("{:+0.2}%", fraction * 100.0)
}

fn grouped(value: i64) -> String {
    let raw = value.to_string();
    let mut output = String::with_capacity(raw.len() + raw.len() / 3);
    for (index, character) in raw.chars().enumerate() {
        if index > 0 && (raw.len() - index).is_multiple_of(3) {
            output.push(',');
        }
        output.push(character);
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::Decimal;

    fn points(values: &[i64]) -> Vec<EquityPoint> {
        values
            .iter()
            .enumerate()
            .map(|(index, value)| EquityPoint {
                time: DateTime::from_timestamp(1_763_700_000 + index as i64 * 3600, 0).unwrap(),
                equity: Decimal::from(*value),
            })
            .collect()
    }

    #[test]
    fn formats_money_and_percentages() {
        assert_eq!(money(102345.6), "$102,345.60");
        assert_eq!(signed_money(-12.5), "-$12.50");
        assert_eq!(axis_money(-1234567.0), "-$1,234,567");
        assert_eq!(percent(0.0123), "+1.23%");
        assert_eq!(percent(-0.05), "-5.00%");
    }

    #[test]
    fn layout_builds_points_and_ticks() {
        let points = points(&[100, 102, 101, 105, 104]);
        let layout = layout(
            &points,
            Some(100.5),
            &[],
            800.0,
            400.0,
            EquityRange::preset(PortfolioRange::Month),
            false,
        );
        assert_eq!(layout.points.len(), 5);
        assert!(layout.points[0].x < layout.points[4].x);
        assert!(layout.points[0].y > layout.points[3].y);
        assert!(!layout.y_ticks.is_empty());
        assert!(!layout.x_ticks.is_empty());
        assert!(layout.base_y.is_some());
    }

    #[test]
    fn extra_values_expand_the_value_range() {
        let points = points(&[100, 102, 101, 105, 104]);
        let plain = layout(
            &points,
            None,
            &[],
            800.0,
            400.0,
            EquityRange::preset(PortfolioRange::Month),
            false,
        );
        let expanded = layout(
            &points,
            None,
            &[200.0],
            800.0,
            400.0,
            EquityRange::preset(PortfolioRange::Month),
            false,
        );
        assert!(plain.hi < 200.0);
        assert!(expanded.hi > 200.0);
        assert!(expanded.value_to_y(200.0) > expanded.plot.y);
        assert!(expanded.value_to_y(200.0) < expanded.plot.y + expanded.plot.h);
    }

    #[test]
    fn hit_testing_finds_nearest_point() {
        let points = points(&[100, 101, 102]);
        let layout = layout(
            &points,
            None,
            &[],
            400.0,
            300.0,
            EquityRange::preset(PortfolioRange::Day),
            false,
        );
        let middle = &layout.points[1];
        assert_eq!(layout.index_at(middle.x, middle.y), Some(1));
        assert_eq!(layout.index_at(layout.plot.x - 1.0, middle.y), None);
    }

    #[test]
    fn intraday_day_labels_show_time() {
        let time = DateTime::from_timestamp(1_763_704_800, 0).unwrap();
        assert_eq!(
            axis_time_label(time, EquityRange::preset(PortfolioRange::Day), false),
            time.with_timezone(&New_York).format("%H:%M").to_string()
        );
    }

    #[test]
    fn custom_range_labels_follow_the_span() {
        let time = DateTime::from_timestamp(1_763_704_800, 0).unwrap();
        let start = chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        let two_days = EquityRange::Custom {
            start,
            end: chrono::NaiveDate::from_ymd_opt(2026, 1, 2).unwrap(),
        };
        let month = EquityRange::Custom {
            start,
            end: chrono::NaiveDate::from_ymd_opt(2026, 1, 30).unwrap(),
        };
        assert_eq!(
            axis_time_label(time, two_days, false),
            time.with_timezone(&New_York).format("%H:%M").to_string()
        );
        assert_eq!(
            axis_time_label(time, month, true),
            time.format("%b %d").to_string()
        );
    }

    #[test]
    fn daily_labels_are_not_shifted_to_the_previous_evening() {
        let time = DateTime::from_timestamp(1_698_796_800, 0).unwrap();
        assert_eq!(
            axis_time_label(time, EquityRange::preset(PortfolioRange::Quarter), true),
            time.format("%b %d").to_string()
        );
        assert_ne!(
            axis_time_label(time, EquityRange::preset(PortfolioRange::Quarter), true),
            time.with_timezone(&New_York).format("%b %d").to_string()
        );
        assert_eq!(
            axis_time_label(time, EquityRange::preset(PortfolioRange::Year), true),
            time.format("%b %y").to_string()
        );
    }
}
