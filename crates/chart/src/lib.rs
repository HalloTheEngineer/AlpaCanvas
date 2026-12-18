//! Pure chart geometry: scales, candle layout, ticks, and hit-testing.
//!
//! No GTK, no cairo. The desktop shell turns these shapes into pixels, which
//! keeps the tricky parts (index-based x axis, price padding, hover mapping)
//! unit-testable without a display.

pub mod bars;
mod calendar;
pub mod equity;
pub mod measure;
pub mod panes;
mod scale;
pub mod session;

pub use scale::{zoom_price_range, PriceScale};

pub use bars::{
    bucket_end, bucket_start, bucket_start_for, merge_live_bar, merge_trade, replace_live_bar,
    time_until_bucket_end,
};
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
/// Share of the full price canvas covered by the bottom volume overlay.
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
    /// Full price canvas, including the area behind the volume overlay.
    pub plot: Rect,
    /// Bottom-aligned volume overlay inside the price canvas.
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
    pub scale: PriceScale,
    pub slot: f64,
    pub candle_width: f64,
    /// Total slots in the view, including blank space before and after the
    /// loaded bars.
    pub bar_count: usize,
    /// Blank slots before the first loaded bar.
    ///
    /// Fractional while a zoom animation eases: the window slides by less
    /// than a whole bar, and the bars keep their continuous positions instead
    /// of jumping one slot at a time.
    pub pad_start: f64,
    /// Blank slots after the last loaded bar. Negative when the rightmost bar
    /// is only partly visible.
    pub pad_end: f64,
}

impl ChartLayout {
    pub fn price_to_y(&self, price: f64) -> f64 {
        scale::price_to_y(price, self.lo, self.hi, &self.plot, self.scale)
    }

    pub fn y_to_price(&self, y: f64) -> f64 {
        scale::y_to_price(y, self.lo, self.hi, &self.plot, self.scale, true)
    }

    /// Price at a y coordinate without clamping to the visible range.
    ///
    /// Drawing hit-testing shares the full canvas, including the volume
    /// overlay. The unclamped mapping keeps direct manipulation stable at the
    /// canvas edges and for prices outside the visible lo..hi window.
    pub fn y_to_price_extended(&self, y: f64) -> f64 {
        scale::y_to_price(y, self.lo, self.hi, &self.plot, self.scale, false)
    }

    /// Index of the candle under the pointer, relative to the rendered slice.
    pub fn index_at(&self, x: f64, y: f64) -> Option<usize> {
        if !self.plot.contains(x, y) && !self.volume.contains(x, y) {
            return None;
        }
        self.index_at_x(x)
    }

    /// Index under an x coordinate, regardless of which pane the pointer is in.
    ///
    /// The index is relative to the loaded bars: blank padding slots return
    /// `None`, so candle hit-testing ignores the empty area.
    pub fn index_at_x(&self, x: f64) -> Option<usize> {
        let index = self.bar_index_at(x)?;
        let index = usize::try_from(index).ok()?;
        (index < self.candles.len()).then_some(index)
    }

    /// Slot under an x coordinate, including the blank padding.
    pub fn slot_at_x(&self, x: f64) -> Option<usize> {
        if self.bar_count == 0 || self.slot <= 0.0 {
            return None;
        }
        let slot = ((x - self.plot.x) / self.slot).floor();
        if slot < 0.0 || slot >= self.bar_count as f64 {
            return None;
        }
        Some(slot as usize)
    }

    /// Bar index under an x coordinate, allowing blank slots.
    ///
    /// The value is relative to the loaded bars: negative indexes fall in the
    /// blank space before the first bar, and indexes at or past
    /// `candles.len()` fall after the last one.
    pub fn bar_index_at(&self, x: f64) -> Option<isize> {
        let slot = self.slot_at_x(x)?;
        Some((slot as f64 - self.pad_start).round() as isize)
    }

    /// Center x of a fractional slot, including the blank padding.
    pub fn slot_center_x_f(&self, slot: f64) -> f64 {
        self.plot.x + slot * self.slot + self.slot / 2.0
    }

    /// Center x of any slot, including the blank padding.
    pub fn slot_center_x(&self, slot: usize) -> f64 {
        self.slot_center_x_f(slot as f64)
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
    layout_with_range_sessions_and_mark(
        bars,
        width,
        height,
        timeframe,
        price_range,
        session_aware,
        None,
    )
}

/// Like [`layout_with_range_sessions`], but keeps `mark_price` inside the
/// automatic price range. Manual ranges are left untouched.
pub fn layout_with_range_sessions_and_mark(
    bars: &[Bar],
    width: f64,
    height: f64,
    timeframe: Timeframe,
    price_range: Option<(f64, f64)>,
    session_aware: bool,
    mark_price: Option<f64>,
) -> ChartLayout {
    layout_with_pads(
        bars,
        width,
        height,
        timeframe,
        price_range,
        session_aware,
        mark_price,
        0,
        0,
    )
}

/// Like [`layout_with_range_sessions_and_mark`], but reserves blank slots
/// before and after the loaded bars so the chart can pan past the data.
#[allow(clippy::too_many_arguments)]
pub fn layout_with_pads(
    bars: &[Bar],
    width: f64,
    height: f64,
    timeframe: Timeframe,
    price_range: Option<(f64, f64)>,
    session_aware: bool,
    mark_price: Option<f64>,
    pad_start: usize,
    pad_end: usize,
) -> ChartLayout {
    layout_with_pads_volume(
        bars,
        width,
        height,
        timeframe,
        price_range,
        session_aware,
        mark_price,
        pad_start,
        pad_end,
        true,
    )
}

/// Like layout_with_pads, but can hide the volume overlay without changing
/// the full-height price canvas.
#[allow(clippy::too_many_arguments)]
pub fn layout_with_pads_volume(
    bars: &[Bar],
    width: f64,
    height: f64,
    timeframe: Timeframe,
    price_range: Option<(f64, f64)>,
    session_aware: bool,
    mark_price: Option<f64>,
    pad_start: usize,
    pad_end: usize,
    show_volume: bool,
) -> ChartLayout {
    layout_with_pads_volume_scale(
        bars,
        width,
        height,
        timeframe,
        price_range,
        session_aware,
        mark_price,
        None,
        pad_start as f64,
        pad_end as f64,
        show_volume,
        PriceScale::Linear,
        true,
    )
}

/// Like layout_with_pads_volume, with an explicit price-axis mapping.
///
/// The padding may be fractional. A zoom animation passes the sub-bar part of
/// its window here, which keeps every bar at its continuous x position instead
/// of snapping to whole slots. `expand_to_data` widens a manual range so the
/// plotted series stays inside; a direct price drag passes `false` to keep the
/// range exactly as the user moved it.
#[allow(clippy::too_many_arguments)]
pub fn layout_with_pads_volume_scale(
    bars: &[Bar],
    width: f64,
    height: f64,
    timeframe: Timeframe,
    price_range: Option<(f64, f64)>,
    session_aware: bool,
    mark_price: Option<f64>,
    extra: Option<(f64, f64)>,
    pad_start: f64,
    pad_end: f64,
    show_volume: bool,
    scale: PriceScale,
    expand_to_data: bool,
) -> ChartLayout {
    let plot_width = (width - LEFT - RIGHT).max(10.0);
    let plot_height = (height - TOP - BOTTOM).max(10.0);
    let volume_height = if show_volume {
        (plot_height * VOLUME_FRACTION).clamp(VOLUME_MIN, VOLUME_MAX)
    } else {
        0.0
    };
    let plot = Rect {
        x: LEFT,
        y: TOP,
        w: plot_width,
        h: plot_height,
    };
    // Keep the volume strip at the bottom of the same canvas. Price candles
    // and overlays use the full height behind it instead of stopping above a
    // separate volume pane.
    let volume = Rect {
        x: LEFT,
        y: plot.bottom() - volume_height,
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
            scale: PriceScale::Linear,
            slot: 0.0,
            candle_width: 0.0,
            bar_count: 0,
            pad_start: 0.0,
            pad_end: 0.0,
        };
    }

    let mut lo_raw = f64::INFINITY;
    let mut hi_raw = f64::NEG_INFINITY;
    for bar in bars {
        lo_raw = lo_raw.min(to_f64(bar.low));
        hi_raw = hi_raw.max(to_f64(bar.high));
    }
    // Overlay indicators (clouds, bands, levels) may reach past the candles;
    // they are part of the plotted series and must not be clipped at the pane
    // edge.
    if let Some((lo, hi)) = extra.filter(|(lo, hi)| lo.is_finite() && hi.is_finite()) {
        lo_raw = lo_raw.min(lo);
        hi_raw = hi_raw.max(hi);
    }
    if let Some(mark) = mark_price.filter(|price| price.is_finite()) {
        lo_raw = lo_raw.min(mark);
        hi_raw = hi_raw.max(mark);
    }
    if !lo_raw.is_finite() || !hi_raw.is_finite() {
        lo_raw = 0.0;
        hi_raw = 1.0;
    }
    let data = if scale == PriceScale::Log && lo_raw > 0.0 && hi_raw > lo_raw {
        let pad = ((hi_raw / lo_raw).ln() * 0.06).max(0.002);
        (lo_raw * (-pad).exp(), hi_raw * pad.exp())
    } else {
        let span = (hi_raw - lo_raw).abs();
        let pad = (span * 0.04).max(hi_raw.abs() * 0.002).max(0.01);
        (lo_raw - pad, hi_raw + pad)
    };
    // A manual range is a minimum window: it may be wider than the data, but
    // never so narrow that the plotted series leaves the pane. A direct price
    // drag suspends that rule so the user can move the series out of view.
    let (lo, hi) = match price_range {
        Some((lo, hi)) if lo.is_finite() && hi.is_finite() && hi > lo => {
            if expand_to_data {
                (lo.min(data.0), hi.max(data.1))
            } else {
                (lo, hi)
            }
        }
        _ => data,
    };
    let scale = scale.effective(lo, hi);
    let visible = (pad_start + bars.len() as f64 + pad_end).max(1.0);
    let bar_count = visible.round().max(1.0) as usize;
    let slot = plot_width.max(1.0) / visible;
    let candle_width = (slot * 0.62).clamp(1.0, 26.0);

    let mut candles = Vec::with_capacity(bars.len());
    let mut volume_bars = Vec::with_capacity(bars.len());
    let max_volume = bars.iter().map(|bar| bar.volume).max().unwrap_or(1).max(1);

    for (index, bar) in bars.iter().enumerate() {
        let center_x = plot.x + (pad_start + index as f64) * slot + slot / 2.0;
        let open = to_f64(bar.open);
        let close = to_f64(bar.close);
        let high = to_f64(bar.high);
        let low = to_f64(bar.low);

        let open_y = scale::price_to_y(open, lo, hi, &plot, scale);
        let close_y = scale::price_to_y(close, lo, hi, &plot, scale);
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
            wick_top: scale::price_to_y(high, lo, hi, &plot, scale),
            wick_bottom: scale::price_to_y(low, lo, hi, &plot, scale),
            up: close >= open,
        });

        if show_volume {
            let height = (bar.volume as f64 / max_volume as f64) * volume.h;
            volume_bars.push(VolumeBar {
                index,
                rect: Rect {
                    x: center_x - candle_width / 2.0,
                    y: volume.y + volume.h - height,
                    w: candle_width,
                    h: height.max(1.0),
                },
                up: close >= open,
            });
        }
    }

    let (sessions, session_bands, session_markers) =
        if session_aware && session::is_intraday(timeframe) {
            let sessions = session::sessions_for(bars);
            let (mut bands, mut markers) =
                session::bands_for(bars, plot.x, slot, plot.y, volume.bottom());
            let shift = pad_start * slot;
            for band in &mut bands {
                band.rect.x += shift;
            }
            for marker in &mut markers {
                marker.x += shift;
            }
            (sessions, bands, markers)
        } else {
            (Vec::new(), Vec::new(), Vec::new())
        };
    let mut time_ticks = time_ticks(bars, plot_width, slot, &plot, timeframe);
    let shift = pad_start * slot;
    for tick in &mut time_ticks {
        tick.x += shift;
    }

    ChartLayout {
        plot,
        volume,
        candles,
        volume_bars,
        price_ticks: scale::price_ticks(lo, hi, &plot, scale),
        time_ticks,
        sessions,
        session_bands,
        session_markers,
        lo,
        hi,
        scale,
        slot,
        candle_width,
        bar_count,
        pad_start,
        pad_end,
    }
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
                    x: plot.x + index as f64 * slot,
                    label: date.format("%b %d").to_string(),
                });
                last = Some(date);
            }
        }
    } else {
        // Hourly bars often start at 09:30 (or 04:00 with extended hours)
        // and not on a midnight multiple. Anchor their grid to a session
        // open, not the first visible bar: a view that starts mid-session
        // would otherwise shift the whole clock grid away from the breaks.
        let offset = if matches!(timeframe, Timeframe::Hour1 | Timeframe::Hour4) {
            session_anchor(bars)
        } else {
            0
        };
        ticks = clock_ticks(bars, step, slot, plot, timeframe, offset);
        if ticks.is_empty() {
            ticks = clock_ticks(bars, step, slot, plot, timeframe, session_anchor(bars));
        }
    }
    if ticks.is_empty() {
        stride_time_ticks(bars, plot_width, slot, plot, timeframe)
    } else {
        ticks
    }
}

/// Seconds since midnight in New York for the start of a bar.
fn et_seconds_of_day(time: DateTime<Utc>) -> i64 {
    let et = time.with_timezone(&New_York);
    i64::from(et.hour()) * 3_600 + i64::from(et.minute()) * 60 + i64::from(et.second())
}

/// Pick the clock phase from a trading-day open. The first bar of a day is the
/// session open (09:30 normally, 04:00 with extended hours), so the grid lines
/// up with every daily break even when the view starts mid-session. Use the
/// earliest open in view so a single day with a missing opening bar cannot
/// shift the phase for every other day.
fn session_anchor(bars: &[Bar]) -> i64 {
    let mut previous_date = bars
        .first()
        .map(|bar| bar.time.with_timezone(&New_York).date_naive());
    let mut anchor: Option<i64> = None;
    for bar in bars.iter().skip(1) {
        let date = bar.time.with_timezone(&New_York).date_naive();
        if Some(date) != previous_date {
            let seconds = et_seconds_of_day(bar.time);
            anchor = Some(anchor.map_or(seconds, |earliest| earliest.min(seconds)));
        }
        previous_date = Some(date);
    }
    anchor.unwrap_or_else(|| {
        bars.first()
            .map(|bar| et_seconds_of_day(bar.time))
            .unwrap_or(0)
    })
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
        let seconds = et_seconds_of_day(bar.time);
        if (seconds - offset).rem_euclid(step) == 0 {
            // Ticks sit on the boundary where the bar starts, the same
            // position as session and day-break markers. A bar labelled
            // 10:00 covers 10:00 to 10:15, so its grid line belongs at the
            // left edge rather than the candle centre.
            ticks.push(TimeTick {
                x: plot.x + index as f64 * slot,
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
            x: plot.x + index as f64 * slot,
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
mod tests;
