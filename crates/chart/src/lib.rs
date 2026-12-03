//! Pure chart geometry: scales, candle layout, ticks, and hit-testing.
//!
//! No GTK, no cairo. The desktop shell turns these shapes into pixels, which
//! keeps the tricky parts (index-based x axis, price padding, hover mapping)
//! unit-testable without a display.

pub mod bars;
pub mod equity;
pub mod measure;
pub mod panes;
pub mod session;

pub use bars::{bucket_start, merge_live_bar, merge_trade};
pub use equity::{
    axis_money, detailed_time_label as equity_detailed_time_label, layout as equity_layout, money,
    percent, signed_money, EquityLayout,
};
pub use measure::{
    format_duration as format_measure_duration, summarize as summarize_measure, MeasurePoint,
    MeasureSummary,
};
pub use panes::{pane_stack, PaneStack};
pub use session::{
    bands_for, is_intraday, session_at, sessions_for, MarketSession, SessionBand, SessionMarker,
};

use alpa_domain::{Bar, Timeframe};
use chrono::{DateTime, Timelike, Utc};
use chrono_tz::America::New_York;

const LEFT: f64 = 10.0;
const RIGHT: f64 = 76.0;
pub const PRICE_AXIS_WIDTH: f64 = RIGHT;
const TOP: f64 = 26.0;
const BOTTOM: f64 = 26.0;
/// Vertical padding subtracted inside the price/volume layout.
pub const VERTICAL_PADDING: f64 = TOP + BOTTOM;
const VOLUME_GAP: f64 = 10.0;
/// Blank space kept after the newest bar so it does not touch the price axis.
pub const RIGHT_GUTTER: f64 = 48.0;
const VOLUME_FRACTION: f64 = 0.18;
const VOLUME_MIN: f64 = 36.0;
const VOLUME_MAX: f64 = 110.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn right(&self) -> f64 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }

    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x <= self.right() && y >= self.y && y <= self.bottom()
    }
}

#[derive(Debug, Clone)]
pub struct Candle {
    pub index: usize,
    pub center_x: f64,
    pub body: Rect,
    pub wick_top: f64,
    pub wick_bottom: f64,
    pub up: bool,
}

#[derive(Debug, Clone)]
pub struct VolumeBar {
    pub index: usize,
    pub rect: Rect,
    pub up: bool,
}

#[derive(Debug, Clone)]
pub struct PriceTick {
    pub y: f64,
    pub price: f64,
}

#[derive(Debug, Clone)]
pub struct TimeTick {
    pub x: f64,
    pub label: String,
}

#[derive(Debug, Clone)]
pub struct ChartLayout {
    pub plot: Rect,
    pub volume: Rect,
    pub candles: Vec<Candle>,
    pub volume_bars: Vec<VolumeBar>,
    pub price_ticks: Vec<PriceTick>,
    pub time_ticks: Vec<TimeTick>,
    pub sessions: Vec<MarketSession>,
    pub session_bands: Vec<SessionBand>,
    pub session_markers: Vec<SessionMarker>,
    pub lo: f64,
    pub hi: f64,
    pub slot: f64,
    pub candle_width: f64,
    pub bar_count: usize,
}

impl ChartLayout {
    pub fn price_to_y(&self, price: f64) -> f64 {
        if self.hi <= self.lo {
            return self.plot.y + self.plot.h / 2.0;
        }
        self.plot.y + (self.hi - price) / (self.hi - self.lo) * self.plot.h
    }

    pub fn y_to_price(&self, y: f64) -> f64 {
        if self.plot.h <= 0.0 {
            return self.lo;
        }
        let ratio = ((y - self.plot.y) / self.plot.h).clamp(0.0, 1.0);
        self.hi - ratio * (self.hi - self.lo)
    }

    /// Index of the candle under the pointer, relative to the rendered slice.
    pub fn index_at(&self, x: f64, y: f64) -> Option<usize> {
        if !self.plot.contains(x, y) && !self.volume.contains(x, y) {
            return None;
        }
        self.index_at_x(x)
    }

    /// Index under an x coordinate, regardless of which pane the pointer is in.
    pub fn index_at_x(&self, x: f64) -> Option<usize> {
        if self.bar_count == 0 || self.slot <= 0.0 {
            return None;
        }
        let index = ((x - self.plot.x) / self.slot).floor();
        if index < 0.0 || index >= self.bar_count as f64 {
            return None;
        }
        Some(index as usize)
    }
}

/// Lay out a slice of bars into pixel space. The x axis is bar-index based, so
/// overnight and weekend gaps do not stretch the chart.
pub fn layout(bars: &[Bar], width: f64, height: f64, timeframe: Timeframe) -> ChartLayout {
    layout_with_range(bars, width, height, timeframe, None)
}

/// Lay out bars using an explicit price range when the chart is not auto-scaled.
///
/// `price_range` is ignored when it is malformed or inverted, so callers cannot
/// accidentally collapse the price axis.
pub fn layout_with_range(
    bars: &[Bar],
    width: f64,
    height: f64,
    timeframe: Timeframe,
    price_range: Option<(f64, f64)>,
) -> ChartLayout {
    layout_with_range_sessions(bars, width, height, timeframe, price_range, true)
}

/// Lay out bars and optionally annotate US equity sessions (crypto passes
/// `false` to keep intraday charts free of pre-market and after-hours bands).
pub fn layout_with_range_sessions(
    bars: &[Bar],
    width: f64,
    height: f64,
    timeframe: Timeframe,
    price_range: Option<(f64, f64)>,
    session_aware: bool,
) -> ChartLayout {
    let plot_width = (width - LEFT - RIGHT).max(10.0);
    let plot_height = (height - TOP - BOTTOM).max(10.0);
    let volume_height = (plot_height * VOLUME_FRACTION).clamp(VOLUME_MIN, VOLUME_MAX);
    let price_height = (plot_height - volume_height - VOLUME_GAP).max(10.0);

    let plot = Rect {
        x: LEFT,
        y: TOP,
        w: plot_width,
        h: price_height,
    };
    let volume = Rect {
        x: LEFT,
        y: plot.y + price_height + VOLUME_GAP,
        w: plot_width,
        h: volume_height,
    };

    if bars.is_empty() || width < 160.0 || height < 140.0 {
        return ChartLayout {
            plot,
            volume,
            candles: Vec::new(),
            volume_bars: Vec::new(),
            price_ticks: Vec::new(),
            time_ticks: Vec::new(),
            sessions: Vec::new(),
            session_bands: Vec::new(),
            session_markers: Vec::new(),
            lo: 0.0,
            hi: 1.0,
            slot: 0.0,
            candle_width: 0.0,
            bar_count: 0,
        };
    }

    let (lo, hi) = match price_range {
        Some((lo, hi)) if lo.is_finite() && hi.is_finite() && hi > lo => (lo, hi),
        _ => {
            let mut lo_raw = f64::INFINITY;
            let mut hi_raw = f64::NEG_INFINITY;
            for bar in bars {
                let low = to_f64(bar.low);
                let high = to_f64(bar.high);
                lo_raw = lo_raw.min(low);
                hi_raw = hi_raw.max(high);
            }
            if !lo_raw.is_finite() || !hi_raw.is_finite() {
                lo_raw = 0.0;
                hi_raw = 1.0;
            }

            let span = (hi_raw - lo_raw).abs();
            let pad = (span * 0.04).max(hi_raw.abs() * 0.002).max(0.01);
            (lo_raw - pad, hi_raw + pad)
        }
    };
    let bar_count = bars.len();
    let slot = (plot_width - RIGHT_GUTTER).max(1.0) / bar_count as f64;
    let candle_width = (slot * 0.62).clamp(1.0, 26.0);

    let mut candles = Vec::with_capacity(bar_count);
    let mut volume_bars = Vec::with_capacity(bar_count);
    let max_volume = bars.iter().map(|bar| bar.volume).max().unwrap_or(1).max(1);

    for (index, bar) in bars.iter().enumerate() {
        let center_x = plot.x + (index as f64 + 0.5) * slot;
        let open = to_f64(bar.open);
        let close = to_f64(bar.close);
        let high = to_f64(bar.high);
        let low = to_f64(bar.low);

        let open_y = price_to_y(open, lo, hi, &plot);
        let close_y = price_to_y(close, lo, hi, &plot);
        let body_top = open_y.min(close_y);
        let body_height = (open_y - close_y).abs().max(1.0);

        candles.push(Candle {
            index,
            center_x,
            body: Rect {
                x: center_x - candle_width / 2.0,
                y: body_top,
                w: candle_width,
                h: body_height,
            },
            wick_top: price_to_y(high, lo, hi, &plot),
            wick_bottom: price_to_y(low, lo, hi, &plot),
            up: close >= open,
        });

        let volume_height = (bar.volume as f64 / max_volume as f64) * volume.h;
        volume_bars.push(VolumeBar {
            index,
            rect: Rect {
                x: center_x - candle_width / 2.0,
                y: volume.y + volume.h - volume_height,
                w: candle_width,
                h: volume_height.max(1.0),
            },
            up: close >= open,
        });
    }

    let (sessions, session_bands, session_markers) =
        if session_aware && session::is_intraday(timeframe) {
            let sessions = session::sessions_for(bars);
            let (bands, markers) = session::bands_for(bars, plot.x, slot, plot.y, volume.bottom());
            (sessions, bands, markers)
        } else {
            (Vec::new(), Vec::new(), Vec::new())
        };

    ChartLayout {
        plot,
        volume,
        candles,
        volume_bars,
        price_ticks: price_ticks(lo, hi, &plot),
        time_ticks: time_ticks(bars, plot_width, slot, &plot, timeframe),
        sessions,
        session_bands,
        session_markers,
        lo,
        hi,
        slot,
        candle_width,
        bar_count,
    }
}

fn price_to_y(price: f64, lo: f64, hi: f64, plot: &Rect) -> f64 {
    if hi <= lo {
        return plot.y + plot.h / 2.0;
    }
    plot.y + (hi - price) / (hi - lo) * plot.h
}

fn price_ticks(lo: f64, hi: f64, plot: &Rect) -> Vec<PriceTick> {
    let span = hi - lo;
    if !span.is_finite() || span <= 0.0 {
        return Vec::new();
    }
    let step = nice_step(span / 5.0);
    let mut ticks = Vec::new();
    let mut price = (lo / step).ceil() * step;
    while price < hi && ticks.len() < 9 {
        ticks.push(PriceTick {
            y: price_to_y(price, lo, hi, plot),
            price,
        });
        price += step;
    }
    ticks
}

fn time_ticks(
    bars: &[Bar],
    plot_width: f64,
    slot: f64,
    plot: &Rect,
    timeframe: Timeframe,
) -> Vec<TimeTick> {
    let Some(step) = intraday_tick_step(timeframe, slot) else {
        return stride_time_ticks(bars, plot_width, slot, plot, timeframe);
    };
    let mut ticks = Vec::new();
    if step >= 86_400 {
        let days = step / 86_400;
        let mut last: Option<chrono::NaiveDate> = None;
        for (index, bar) in bars.iter().enumerate() {
            let date = bar.time.with_timezone(&New_York).date_naive();
            let due =
                last.is_none_or(|previous| date.signed_duration_since(previous).num_days() >= days);
            if due {
                ticks.push(TimeTick {
                    x: plot.x + (index as f64 + 0.5) * slot,
                    label: date.format("%b %d").to_string(),
                });
                last = Some(date);
            }
        }
    } else {
        ticks = clock_ticks(bars, step, slot, plot, timeframe, 0);
        if ticks.is_empty() {
            // Hourly bars often open at 09:30 and never land on a midnight
            // multiple. Anchor the step to the first visible bar in that case.
            let offset = bars
                .first()
                .map(|bar| {
                    let et = bar.time.with_timezone(&New_York);
                    i64::from(et.hour()) * 3_600
                        + i64::from(et.minute()) * 60
                        + i64::from(et.second())
                })
                .unwrap_or(0);
            ticks = clock_ticks(bars, step, slot, plot, timeframe, offset);
        }
    }
    if ticks.is_empty() {
        stride_time_ticks(bars, plot_width, slot, plot, timeframe)
    } else {
        ticks
    }
}

fn clock_ticks(
    bars: &[Bar],
    step: i64,
    slot: f64,
    plot: &Rect,
    timeframe: Timeframe,
    offset: i64,
) -> Vec<TimeTick> {
    let mut ticks = Vec::new();
    for (index, bar) in bars.iter().enumerate() {
        let et = bar.time.with_timezone(&New_York);
        let seconds =
            i64::from(et.hour()) * 3_600 + i64::from(et.minute()) * 60 + i64::from(et.second());
        if (seconds - offset).rem_euclid(step) == 0 {
            ticks.push(TimeTick {
                x: plot.x + (index as f64 + 0.5) * slot,
                label: time_label(bar.time, timeframe),
            });
        }
    }
    ticks
}

fn stride_time_ticks(
    bars: &[Bar],
    plot_width: f64,
    slot: f64,
    plot: &Rect,
    timeframe: Timeframe,
) -> Vec<TimeTick> {
    let target = ((plot_width / 110.0).floor() as usize).clamp(2, 8);
    let stride = (bars.len() / target).max(1);
    let mut ticks = Vec::new();
    for (index, bar) in bars.iter().enumerate() {
        if index % stride != 0 {
            continue;
        }
        ticks.push(TimeTick {
            x: plot.x + (index as f64 + 0.5) * slot,
            label: time_label(bar.time, timeframe),
        });
    }
    ticks
}

/// Pick a clock-aligned step for intraday charts. Keeping every tick on a
/// round multiple of the step avoids arbitrary labels such as 10:25.
fn intraday_tick_step(timeframe: Timeframe, slot: f64) -> Option<i64> {
    let timeframe_seconds = timeframe.seconds()?;
    if !matches!(
        timeframe,
        Timeframe::Min1
            | Timeframe::Min5
            | Timeframe::Min15
            | Timeframe::Min30
            | Timeframe::Hour1
            | Timeframe::Hour4
    ) {
        return None;
    }
    const STEPS: [i64; 19] = [
        60, 120, 300, 600, 900, 1_800, 3_600, 5_400, 7_200, 10_800, 14_400, 21_600, 28_800, 43_200,
        86_400, 172_800, 259_200, 604_800, 1_209_600,
    ];
    const MIN_SPACING: f64 = 80.0;
    let mut fallback = None;
    for step in STEPS {
        if step < timeframe_seconds || step % timeframe_seconds != 0 {
            continue;
        }
        fallback = Some(step);
        let spacing = (step / timeframe_seconds) as f64 * slot;
        if spacing >= MIN_SPACING {
            return Some(step);
        }
    }
    fallback
}

/// Round a raw step up to a human-friendly 1/2/2.5/5 multiple.
pub fn nice_step(raw: f64) -> f64 {
    if !raw.is_finite() || raw <= 0.0 {
        return 1.0;
    }
    let exponent = raw.log10().floor();
    let base = 10f64.powf(exponent);
    let fraction = raw / base;
    let nice = if fraction <= 1.0 {
        1.0
    } else if fraction <= 2.0 {
        2.0
    } else if fraction <= 2.5 {
        2.5
    } else if fraction <= 5.0 {
        5.0
    } else {
        10.0
    };
    nice * base
}

pub fn time_label(time: DateTime<Utc>, timeframe: Timeframe) -> String {
    let et = time.with_timezone(&New_York);
    match timeframe {
        Timeframe::Min1
        | Timeframe::Min5
        | Timeframe::Min15
        | Timeframe::Min30
        | Timeframe::Hour1
        | Timeframe::Hour4 => et.format("%H:%M").to_string(),
        Timeframe::Day1 | Timeframe::Week1 => et.format("%b %d").to_string(),
        Timeframe::Month1 => et.format("%b %y").to_string(),
    }
}

pub fn detailed_time_label(time: DateTime<Utc>, timeframe: Timeframe) -> String {
    let et = time.with_timezone(&New_York);
    match timeframe {
        Timeframe::Min1
        | Timeframe::Min5
        | Timeframe::Min15
        | Timeframe::Min30
        | Timeframe::Hour1
        | Timeframe::Hour4 => et.format("%b %d %H:%M").to_string(),
        Timeframe::Day1 | Timeframe::Week1 => et.format("%b %d %Y").to_string(),
        Timeframe::Month1 => et.format("%b %Y").to_string(),
    }
}

pub fn et_datetime(time: DateTime<Utc>) -> String {
    time.with_timezone(&New_York)
        .format("%b %d %H:%M")
        .to_string()
}

pub fn et_now_hms() -> String {
    Utc::now()
        .with_timezone(&New_York)
        .format("%H:%M:%S")
        .to_string()
}

pub fn et_hms(time: DateTime<Utc>) -> String {
    time.with_timezone(&New_York).format("%H:%M:%S").to_string()
}

pub fn format_price(price: f64) -> String {
    if !price.is_finite() {
        return "-".to_string();
    }
    format!("{price:.2}")
}

pub fn format_volume(volume: u64) -> String {
    if volume >= 1_000_000_000 {
        format!("{:.1}B", volume as f64 / 1_000_000_000.0)
    } else if volume >= 1_000_000 {
        format!("{:.1}M", volume as f64 / 1_000_000.0)
    } else if volume >= 1_000 {
        format!("{:.1}K", volume as f64 / 1_000.0)
    } else {
        volume.to_string()
    }
}

pub fn to_f64(value: rust_decimal::Decimal) -> f64 {
    f64::try_from(value).unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeDelta, TimeZone};
    use rust_decimal::Decimal;
    use std::str::FromStr;

    fn bar(time: &str, open: f64, high: f64, low: f64, close: f64, volume: u64) -> Bar {
        Bar {
            time: DateTime::parse_from_rfc3339(time)
                .unwrap()
                .with_timezone(&Utc),
            open: Decimal::from_str(&open.to_string()).unwrap(),
            high: Decimal::from_str(&high.to_string()).unwrap(),
            low: Decimal::from_str(&low.to_string()).unwrap(),
            close: Decimal::from_str(&close.to_string()).unwrap(),
            volume,
            trade_count: None,
            vwap: None,
        }
    }

    fn sample() -> Vec<Bar> {
        vec![
            bar("2025-05-01T13:30:00Z", 100.0, 102.0, 99.0, 101.0, 1000),
            bar("2025-05-01T13:31:00Z", 101.0, 103.0, 100.0, 102.5, 2000),
            bar("2025-05-01T13:32:00Z", 102.5, 104.0, 101.5, 102.0, 1500),
        ]
    }

    #[test]
    fn manual_price_range_overrides_auto_fit() {
        let layout = layout_with_range(
            &sample(),
            800.0,
            600.0,
            Timeframe::Min1,
            Some((50.0, 150.0)),
        );
        assert_eq!(layout.lo, 50.0);
        assert_eq!(layout.hi, 150.0);
        assert!(layout.candles.iter().all(|candle| {
            candle.body.y >= layout.plot.y && candle.body.y <= layout.plot.bottom()
        }));

        let fallback = layout_with_range(
            &sample(),
            800.0,
            600.0,
            Timeframe::Min1,
            Some((150.0, 50.0)),
        );
        assert!(fallback.hi > fallback.lo);
    }

    #[test]
    fn intraday_ticks_snap_to_round_clock_steps() {
        let start = New_York
            .with_ymd_and_hms(2026, 12, 1, 9, 30, 0)
            .single()
            .unwrap()
            .with_timezone(&Utc);
        let bars = (0..78)
            .map(|index| Bar {
                time: start + TimeDelta::minutes(index * 5),
                open: Decimal::from(100),
                high: Decimal::from(101),
                low: Decimal::from(99),
                close: Decimal::from(100),
                volume: 10,
                trade_count: None,
                vwap: None,
            })
            .collect::<Vec<_>>();
        let layout = layout(&bars, 1_000.0, 600.0, Timeframe::Min5);
        let labels = layout
            .time_ticks
            .iter()
            .map(|tick| tick.label.as_str())
            .collect::<Vec<_>>();
        assert!(labels.iter().all(|label| label.ends_with(":00")));
        assert!(labels.contains(&"10:00"));
        assert!(!labels.contains(&"10:25"));
    }

    #[test]
    fn hourly_ticks_anchor_to_half_past_bars() {
        let start = New_York
            .with_ymd_and_hms(2026, 12, 1, 9, 30, 0)
            .single()
            .unwrap()
            .with_timezone(&Utc);
        let bars = (0..20)
            .map(|index| Bar {
                time: start + TimeDelta::hours(index),
                open: Decimal::from(100),
                high: Decimal::from(101),
                low: Decimal::from(99),
                close: Decimal::from(100),
                volume: 10,
                trade_count: None,
                vwap: None,
            })
            .collect::<Vec<_>>();
        let layout = layout(&bars, 1_000.0, 600.0, Timeframe::Hour1);
        let labels = layout
            .time_ticks
            .iter()
            .map(|tick| tick.label.as_str())
            .collect::<Vec<_>>();
        assert!(labels.iter().all(|label| label.ends_with(":30")));
        assert!(labels.contains(&"10:30") || labels.contains(&"11:30"));
    }

    #[test]
    fn candle_centres_are_evenly_spaced() {
        let layout = layout(&sample(), 800.0, 600.0, Timeframe::Min1);
        let centres: Vec<f64> = layout
            .candles
            .iter()
            .map(|candle| candle.center_x)
            .collect();
        assert_eq!(centres.len(), 3);
        let gap = centres[1] - centres[0];
        assert!((centres[2] - centres[1] - gap).abs() < 1e-9);
        assert!(centres[0] > layout.plot.x);
        assert!(centres[2] < layout.plot.right());
    }

    #[test]
    fn price_range_contains_extremes_with_padding() {
        let layout = layout(&sample(), 800.0, 600.0, Timeframe::Min1);
        assert!(layout.lo < 99.0);
        assert!(layout.hi > 104.0);
        for tick in &layout.price_ticks {
            assert!(tick.price >= layout.lo && tick.price <= layout.hi);
            assert!(tick.y >= layout.plot.y - 0.001);
            assert!(tick.y <= layout.plot.bottom() + 0.001);
        }
    }

    #[test]
    fn volume_bars_fit_inside_the_volume_pane() {
        let layout = layout(&sample(), 800.0, 600.0, Timeframe::Min1);
        for volume in &layout.volume_bars {
            assert!(volume.rect.y >= layout.volume.y - 0.001);
            assert!(volume.rect.bottom() <= layout.volume.bottom() + 0.001);
            assert!(volume.rect.h >= 1.0);
        }
        assert!(layout.volume_bars[1].rect.h > layout.volume_bars[0].rect.h);
    }

    #[test]
    fn newest_bar_stops_before_the_right_gutter() {
        let layout = layout(&sample(), 800.0, 600.0, Timeframe::Min1);
        let last = layout.candles.last().expect("candles");
        assert!(last.body.right() < layout.plot.right() - RIGHT_GUTTER / 2.0);
        assert_eq!(layout.index_at(layout.plot.right() - 4.0, 100.0), None);
        assert_eq!(
            layout.index_at(last.center_x, last.body.y + last.body.h / 2.0),
            Some(last.index)
        );
    }

    #[test]
    fn hit_test_maps_x_to_index() {
        let layout = layout(&sample(), 800.0, 600.0, Timeframe::Min1);
        for candle in &layout.candles {
            let y = candle.body.y + candle.body.h / 2.0;
            assert_eq!(layout.index_at(candle.center_x, y), Some(candle.index));
        }
        assert_eq!(layout.index_at(0.0, 0.0), None);
        assert_eq!(layout.index_at(799.0, 10.0), None);
    }

    #[test]
    fn layouts_extended_hour_session_bands() {
        let bars = vec![
            bar("2025-05-01T12:00:00Z", 100.0, 101.0, 99.0, 100.5, 10),
            bar("2025-05-01T13:30:00Z", 100.5, 102.0, 100.0, 101.5, 20),
            bar("2025-05-01T21:00:00Z", 101.5, 103.0, 101.0, 102.5, 30),
        ];
        let layout = layout(&bars, 800.0, 600.0, Timeframe::Min5);
        assert_eq!(layout.sessions[0], MarketSession::PreMarket);
        assert_eq!(layout.sessions[1], MarketSession::Regular);
        assert_eq!(layout.sessions[2], MarketSession::AfterHours);
        assert_eq!(layout.session_bands.len(), 3);
        assert!(layout.session_markers.len() >= 2);
    }

    #[test]
    fn session_annotation_can_be_disabled_for_crypto() {
        let bars = vec![bar("2025-05-01T12:00:00Z", 100.0, 101.0, 99.0, 100.5, 10)];
        let layout = layout_with_range_sessions(&bars, 800.0, 600.0, Timeframe::Min5, None, false);
        assert!(layout.sessions.is_empty());
        assert!(layout.session_bands.is_empty());
        assert!(layout.session_markers.is_empty());
    }

    #[test]
    fn empty_bars_are_safe() {
        let layout = layout(&[], 800.0, 600.0, Timeframe::Day1);
        assert!(layout.candles.is_empty());
        assert!(layout.price_ticks.is_empty());
        assert_eq!(layout.index_at(100.0, 100.0), None);
    }

    #[test]
    fn nice_steps_are_round() {
        assert!((nice_step(0.83) - 1.0).abs() < 1e-9);
        assert!((nice_step(1.6) - 2.0).abs() < 1e-9);
        assert!((nice_step(2.3) - 2.5).abs() < 1e-9);
        assert!((nice_step(4.0) - 5.0).abs() < 1e-9);
        assert!((nice_step(7.0) - 10.0).abs() < 1e-9);
        assert!((nice_step(0.031) - 0.05).abs() < 1e-9);
    }

    #[test]
    fn y_axis_round_trips() {
        let layout = layout(&sample(), 800.0, 600.0, Timeframe::Min1);
        for price in [layout.lo, 100.0, 101.5, layout.hi] {
            let y = layout.price_to_y(price);
            let back = layout.y_to_price(y);
            assert!((back - price).abs() < 1e-6);
        }
    }

    #[test]
    fn labels_use_new_york_time() {
        // 13:30 UTC is 09:30 EDT.
        let time = DateTime::parse_from_rfc3339("2025-05-01T13:30:00Z")
            .unwrap()
            .with_timezone(&Utc);
        assert_eq!(time_label(time, Timeframe::Min1), "09:30");
        assert_eq!(time_label(time, Timeframe::Day1), "May 01");
    }

    #[test]
    fn volume_formatting() {
        assert_eq!(format_volume(999), "999");
        assert_eq!(format_volume(1500), "1.5K");
        assert_eq!(format_volume(2_400_000), "2.4M");
    }
}
