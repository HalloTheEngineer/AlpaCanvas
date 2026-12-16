//! Heatmap tiles and squarified treemap geometry.
//!
//! The model is provider-neutral: the TradingView scanner fills index and
//! custom maps, and Alpaca positions fill the portfolio map. Layout math is
//! pure so the window can keep the last layout while data refreshes.

use serde::{Deserialize, Serialize};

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
    /// Percent change over the last week.
    pub change_week: Option<f64>,
    /// Percent change over the last month.
    pub change_month: Option<f64>,
    /// Percent change year to date.
    pub change_ytd: Option<f64>,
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
    #[default]
    Day,
    Week,
    Month,
    YearToDate,
    /// Unrealized P&L percent; only portfolio tiles carry it.
    OpenPnl,
}

impl HeatmapMetric {
    /// Metrics offered for index and custom maps.
    pub const SCAN: [Self; 4] = [Self::Day, Self::Week, Self::Month, Self::YearToDate];
    /// Metrics offered for the portfolio map.
    pub const PORTFOLIO: [Self; 2] = [Self::Day, Self::OpenPnl];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Day => "Day",
            Self::Week => "1 week",
            Self::Month => "1 month",
            Self::YearToDate => "Year to date",
            Self::OpenPnl => "Open P&L",
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Week => "week",
            Self::Month => "month",
            Self::YearToDate => "ytd",
            Self::OpenPnl => "open_pnl",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "day" | "daily" | "1d" => Some(Self::Day),
            "week" | "weekly" | "1w" => Some(Self::Week),
            "month" | "monthly" | "1m" => Some(Self::Month),
            "ytd" | "year_to_date" | "year-to-date" => Some(Self::YearToDate),
            "open_pnl" | "open-pnl" | "pnl" | "unrealized" => Some(Self::OpenPnl),
            _ => None,
        }
    }

    pub fn value(self, tile: &HeatmapTile) -> Option<f64> {
        match self {
            Self::Day => tile.change,
            Self::Week => tile.change_week,
            Self::Month => tile.change_month,
            Self::YearToDate => tile.change_ytd,
            Self::OpenPnl => tile.pnl_pct,
        }
    }

    /// Whether the metric makes sense for a scan (index or custom list).
    pub const fn is_scan(self) -> bool {
        matches!(
            self,
            Self::Day | Self::Week | Self::Month | Self::YearToDate
        )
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

/// Map a percent change onto `-1..=1` for colour interpolation. Missing or
/// non-finite values, and a non-positive limit, return `None`.
pub fn color_intensity(value: Option<f64>, limit: f64) -> Option<f64> {
    let value = value.filter(|value| value.is_finite())?;
    if !limit.is_finite() || limit <= 0.0 {
        return None;
    }
    Some((value / limit).clamp(-1.0, 1.0))
}

#[cfg(test)]
mod tests;
