//! Heatmap tiles and squarified treemap geometry.
//!
//! The model is provider-neutral: the TradingView scanner fills index and
//! custom maps, and Alpaca positions fill the portfolio map. Layout math is
//! pure so the window can keep the last layout while data refreshes.

use serde::{Deserialize, Serialize};

mod scale;

pub use scale::HeatmapScale;

/// One symbol on a heatmap.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HeatmapTile {
    /// Exchange-qualified symbol, for example `NASDAQ:AAPL` or `XETR:SAP`.
    pub symbol: String,
    /// Bare ticker, used for chart selection on US listings.
    pub ticker: String,
    pub name: String,
    pub exchange: String,
    pub price: Option<f64>,
    /// Percent change over the last session: `-2.4` means down 2.4%.
    pub change: Option<f64>,
    /// Percent change over the last hour.
    pub change_hour: Option<f64>,
    /// Percent change over the last four hours.
    pub change_4h: Option<f64>,
    /// Percent change over the last week.
    pub change_week: Option<f64>,
    /// Percent change over the last month.
    pub change_month: Option<f64>,
    /// Percent change over the last three months.
    pub change_3m: Option<f64>,
    /// Percent change over the last six months.
    pub change_6m: Option<f64>,
    /// Percent change year to date.
    pub change_ytd: Option<f64>,
    /// Percent change over the last year.
    pub change_year: Option<f64>,
    /// Percent change in the pre-market session.
    pub premarket_change: Option<f64>,
    /// Percent change in the post-market session.
    pub postmarket_change: Option<f64>,
    /// Volume relative to its 10-day average, as a plain ratio.
    pub relative_volume: Option<f64>,
    /// Daily volatility in percent.
    pub volatility_day: Option<f64>,
    /// Opening gap in percent.
    pub gap: Option<f64>,
    pub market_cap: Option<f64>,
    pub sector: String,
    /// Relative area. Market cap for scans, absolute market value for
    /// positions.
    pub size: f64,
    /// Unrealized P&L percent for a portfolio position.
    pub pnl_pct: Option<f64>,
}

impl HeatmapTile {
    /// Percent change for a metric, if the tile carries it.
    pub fn value(&self, metric: HeatmapMetric) -> Option<f64> {
        metric.value(self)
    }
}

/// A complete heatmap response.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HeatmapData {
    pub tiles: Vec<HeatmapTile>,
    /// Members reported by the provider before any row cap.
    pub total: usize,
    /// Requested symbols the provider could not resolve.
    pub missing: Vec<String>,
}

impl HeatmapData {
    pub fn is_empty(&self) -> bool {
        self.tiles.is_empty()
    }

    /// Whether the provider returned fewer rows than it reported.
    pub fn truncated(&self) -> bool {
        self.total > self.tiles.len()
    }

    /// Layout weights. Missing or invalid sizes fall back to equal weight so a
    /// map with no market caps still renders; when only some sizes are known,
    /// the rest get a small share of the mean so every tile stays visible.
    pub fn weights(&self, equal: bool) -> Vec<f64> {
        if equal {
            return vec![1.0; self.tiles.len()];
        }
        let weights: Vec<f64> = self
            .tiles
            .iter()
            .map(|tile| {
                if tile.size.is_finite() && tile.size > 0.0 {
                    tile.size
                } else {
                    0.0
                }
            })
            .collect();
        let known = weights.iter().filter(|weight| **weight > 0.0).count();
        if known == 0 {
            return vec![1.0; self.tiles.len()];
        }
        if known == weights.len() {
            return weights;
        }
        let mean = weights.iter().filter(|weight| **weight > 0.0).sum::<f64>() / known as f64;
        let floor = mean * 0.05;
        weights
            .into_iter()
            .map(|weight| if weight > 0.0 { weight } else { floor })
            .collect()
    }
}

/// The value a heatmap colours its tiles by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeatmapMetric {
    /// One-hour change.
    Hour,
    /// Four-hour change.
    FourHours,
    #[default]
    Day,
    Week,
    Month,
    ThreeMonths,
    SixMonths,
    YearToDate,
    Year,
    PreMarket,
    PostMarket,
    /// Volume relative to its 10-day average.
    RelativeVolume,
    /// Daily volatility.
    Volatility,
    /// Opening gap.
    Gap,
    /// Unrealized P&L percent; only portfolio tiles carry it.
    OpenPnl,
}

impl HeatmapMetric {
    /// Metrics offered for index and custom maps. The order is the order the
    /// colour menu shows, grouped from the shortest to the longest horizon.
    pub const SCAN: [Self; 14] = [
        Self::Hour,
        Self::FourHours,
        Self::Day,
        Self::Week,
        Self::Month,
        Self::ThreeMonths,
        Self::SixMonths,
        Self::YearToDate,
        Self::Year,
        Self::PreMarket,
        Self::PostMarket,
        Self::RelativeVolume,
        Self::Volatility,
        Self::Gap,
    ];
    /// Metrics offered for the portfolio map.
    pub const PORTFOLIO: [Self; 2] = [Self::Day, Self::OpenPnl];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Hour => "Change 1h, %",
            Self::FourHours => "Change 4h, %",
            Self::Day => "Change 1D, %",
            Self::Week => "Performance 1W, %",
            Self::Month => "Performance 1M, %",
            Self::ThreeMonths => "Performance 3M, %",
            Self::SixMonths => "Performance 6M, %",
            Self::YearToDate => "Performance YTD, %",
            Self::Year => "Performance 1Y, %",
            Self::PreMarket => "Pre-market Change, %",
            Self::PostMarket => "Post-market Change, %",
            Self::RelativeVolume => "Relative Volume",
            Self::Volatility => "Volatility 1D, %",
            Self::Gap => "Gap, %",
            Self::OpenPnl => "Open P&L",
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Hour => "hour",
            Self::FourHours => "4h",
            Self::Day => "day",
            Self::Week => "week",
            Self::Month => "month",
            Self::ThreeMonths => "3m",
            Self::SixMonths => "6m",
            Self::YearToDate => "ytd",
            Self::Year => "year",
            Self::PreMarket => "premarket",
            Self::PostMarket => "postmarket",
            Self::RelativeVolume => "relative_volume",
            Self::Volatility => "volatility",
            Self::Gap => "gap",
            Self::OpenPnl => "open_pnl",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "hour" | "1h" | "change_1h" => Some(Self::Hour),
            "four_hours" | "4h" | "change_4h" => Some(Self::FourHours),
            "day" | "daily" | "1d" => Some(Self::Day),
            "week" | "weekly" | "1w" => Some(Self::Week),
            "month" | "monthly" | "1m" => Some(Self::Month),
            "three_months" | "3m" => Some(Self::ThreeMonths),
            "six_months" | "6m" => Some(Self::SixMonths),
            "ytd" | "year_to_date" | "year-to-date" => Some(Self::YearToDate),
            "year" | "yearly" | "1y" => Some(Self::Year),
            "premarket" | "pre-market" | "pre_market" => Some(Self::PreMarket),
            "postmarket" | "post-market" | "post_market" => Some(Self::PostMarket),
            "relative_volume" | "relative-volume" | "rvol" => Some(Self::RelativeVolume),
            "volatility" | "volatility_1d" | "volatility.d" => Some(Self::Volatility),
            "gap" => Some(Self::Gap),
            "open_pnl" | "open-pnl" | "pnl" | "unrealized" => Some(Self::OpenPnl),
            _ => None,
        }
    }

    pub fn value(self, tile: &HeatmapTile) -> Option<f64> {
        match self {
            Self::Hour => tile.change_hour,
            Self::FourHours => tile.change_4h,
            Self::Day => tile.change,
            Self::Week => tile.change_week,
            Self::Month => tile.change_month,
            Self::ThreeMonths => tile.change_3m,
            Self::SixMonths => tile.change_6m,
            Self::YearToDate => tile.change_ytd,
            Self::Year => tile.change_year,
            Self::PreMarket => tile.premarket_change,
            Self::PostMarket => tile.postmarket_change,
            Self::RelativeVolume => tile.relative_volume,
            Self::Volatility => tile.volatility_day,
            Self::Gap => tile.gap,
            Self::OpenPnl => tile.pnl_pct,
        }
    }

    /// Whether the metric makes sense for a scan (index or custom list).
    pub const fn is_scan(self) -> bool {
        !matches!(self, Self::OpenPnl)
    }

    /// Relative volume is a plain ratio, every other metric is a percent.
    pub const fn is_ratio(self) -> bool {
        matches!(self, Self::RelativeVolume)
    }

    /// A tile or detail label for one of this metric's values.
    pub fn format_value(self, value: f64) -> String {
        if self.is_ratio() {
            format!("{value:.2}x")
        } else {
            format!("{value:+.2}%")
        }
    }
}

/// A normalized rectangle. Coordinates are in the caller's units, typically
/// pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TreemapRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl TreemapRect {
    pub fn area(self) -> f64 {
        self.width * self.height
    }

    pub fn right(self) -> f64 {
        self.x + self.width
    }

    pub fn bottom(self) -> f64 {
        self.y + self.height
    }

    pub fn contains(self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
}

/// Squarified treemap layout. The returned vector follows the input order;
/// zero, negative, and non-finite weights get `None`.
pub fn squarify(weights: &[f64], width: f64, height: f64) -> Vec<Option<TreemapRect>> {
    let mut output = vec![None; weights.len()];
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return output;
    }
    let mut items: Vec<(usize, f64)> = weights
        .iter()
        .enumerate()
        .filter_map(|(index, weight)| {
            (weight.is_finite() && *weight > 0.0).then_some((index, *weight))
        })
        .collect();
    if items.is_empty() {
        return output;
    }
    items.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });
    let total: f64 = items.iter().map(|(_, weight)| *weight).sum();
    if !total.is_finite() || total <= 0.0 {
        return output;
    }
    let scale = (width * height) / total;
    let mut rect = TreemapRect {
        x: 0.0,
        y: 0.0,
        width,
        height,
    };
    let mut row: Vec<(usize, f64)> = Vec::new();
    let mut index = 0;
    while index < items.len() {
        let side = rect.width.min(rect.height);
        if !side.is_finite() || side <= 0.0 {
            break;
        }
        let candidate = items[index];
        let current = worst_ratio(&row, side, scale);
        let mut next = row.clone();
        next.push(candidate);
        let next_ratio = worst_ratio(&next, side, scale);
        if row.is_empty() || next_ratio <= current {
            row = next;
            index += 1;
        } else {
            layout_row(&row, scale, &mut rect, &mut output, false);
            row.clear();
        }
    }
    if !row.is_empty() {
        layout_row(&row, scale, &mut rect, &mut output, true);
    }
    output
}

/// How close a row's longest side is to a square. Lower is better.
fn worst_ratio(row: &[(usize, f64)], side: f64, scale: f64) -> f64 {
    if row.is_empty() {
        return f64::INFINITY;
    }
    let mut sum = 0.0;
    let mut max = 0.0_f64;
    let mut min = f64::INFINITY;
    for (_, weight) in row {
        let area = weight * scale;
        sum += area;
        max = max.max(area);
        min = min.min(area);
    }
    if !sum.is_finite() || sum <= 0.0 || !min.is_finite() || min <= 0.0 || side <= 0.0 {
        return f64::INFINITY;
    }
    let side2 = side * side;
    let sum2 = sum * sum;
    (side2 * max / sum2).max(sum2 / (side2 * min))
}

/// Place one row along the short side of the remaining rectangle.
fn layout_row(
    row: &[(usize, f64)],
    scale: f64,
    rect: &mut TreemapRect,
    output: &mut [Option<TreemapRect>],
    fill: bool,
) {
    let area: f64 = row.iter().map(|(_, weight)| weight * scale).sum();
    if !area.is_finite() || area <= 0.0 {
        return;
    }
    if rect.width >= rect.height {
        let strip = if fill {
            rect.width
        } else {
            (area / rect.height).min(rect.width)
        };
        if strip <= 0.0 {
            return;
        }
        let mut y = rect.y;
        for (position, (index, weight)) in row.iter().enumerate() {
            let height = if position + 1 == row.len() {
                (rect.bottom() - y).max(0.0)
            } else {
                (weight * scale / strip).min((rect.bottom() - y).max(0.0))
            };
            output[*index] = Some(TreemapRect {
                x: rect.x,
                y,
                width: strip,
                height,
            });
            y += height;
        }
        rect.x += strip;
        rect.width = (rect.width - strip).max(0.0);
    } else {
        let strip = if fill {
            rect.height
        } else {
            (area / rect.width).min(rect.height)
        };
        if strip <= 0.0 {
            return;
        }
        let mut x = rect.x;
        for (position, (index, weight)) in row.iter().enumerate() {
            let width = if position + 1 == row.len() {
                (rect.right() - x).max(0.0)
            } else {
                (weight * scale / strip).min((rect.right() - x).max(0.0))
            };
            output[*index] = Some(TreemapRect {
                x,
                y: rect.y,
                width,
                height: strip,
            });
            x += width;
        }
        rect.y += strip;
        rect.height = (rect.height - strip).max(0.0);
    }
}

#[cfg(test)]
mod tests;
