//! Time-axis tick selection for real bars and extrapolated blank slots.

use super::{time_label, Rect, TimeTick};
use alpa_domain::{Bar, Timeframe};
use chrono::{DateTime, Timelike, Utc};
use chrono_tz::America::New_York;

/// Select time-axis ticks for loaded bars.
pub fn time_ticks(
    bars: &[Bar],
    plot_width: f64,
    slot: f64,
    plot: &Rect,
    timeframe: Timeframe,
) -> Vec<TimeTick> {
    time_ticks_by(bars, |bar| bar.time, plot_width, slot, plot, timeframe)
}

/// Select time-axis ticks for arbitrary slots without creating market data.
pub fn time_ticks_for_times(
    times: &[DateTime<Utc>],
    plot_width: f64,
    slot: f64,
    plot: &Rect,
    timeframe: Timeframe,
) -> Vec<TimeTick> {
    time_ticks_by(times, |time| *time, plot_width, slot, plot, timeframe)
}

fn time_ticks_by<T>(
    items: &[T],
    at: fn(&T) -> DateTime<Utc>,
    plot_width: f64,
    slot: f64,
    plot: &Rect,
    timeframe: Timeframe,
) -> Vec<TimeTick> {
    let Some(step) = intraday_tick_step(timeframe, slot) else {
        return stride_time_ticks(items, at, plot_width, slot, plot, timeframe);
    };
    let mut ticks = Vec::new();
    if step >= 86_400 {
        let days = step / 86_400;
        let mut last: Option<chrono::NaiveDate> = None;
        for (index, bar) in items.iter().enumerate() {
            let date = at(bar).with_timezone(&New_York).date_naive();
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
            session_anchor(items, at)
        } else {
            0
        };
        ticks = clock_ticks(items, at, step, slot, plot, timeframe, offset);
        if ticks.is_empty() {
            ticks = clock_ticks(
                items,
                at,
                step,
                slot,
                plot,
                timeframe,
                session_anchor(items, at),
            );
        }
    }
    if ticks.is_empty() {
        stride_time_ticks(items, at, plot_width, slot, plot, timeframe)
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
pub(crate) fn session_anchor<T>(items: &[T], at: fn(&T) -> DateTime<Utc>) -> i64 {
    let mut previous_date = items
        .first()
        .map(|bar| at(bar).with_timezone(&New_York).date_naive());
    let mut anchor: Option<i64> = None;
    for bar in items.iter().skip(1) {
        let date = at(bar).with_timezone(&New_York).date_naive();
        if Some(date) != previous_date {
            let seconds = et_seconds_of_day(at(bar));
            anchor = Some(anchor.map_or(seconds, |earliest| earliest.min(seconds)));
        }
        previous_date = Some(date);
    }
    anchor.unwrap_or_else(|| {
        items
            .first()
            .map(|bar| et_seconds_of_day(at(bar)))
            .unwrap_or(0)
    })
}

fn clock_ticks<T>(
    items: &[T],
    at: fn(&T) -> DateTime<Utc>,
    step: i64,
    slot: f64,
    plot: &Rect,
    timeframe: Timeframe,
    offset: i64,
) -> Vec<TimeTick> {
    let mut ticks = Vec::new();
    for (index, bar) in items.iter().enumerate() {
        let seconds = et_seconds_of_day(at(bar));
        if (seconds - offset).rem_euclid(step) == 0 {
            // Ticks sit on the boundary where the bar starts, the same
            // position as session and day-break markers. A bar labelled
            // 10:00 covers 10:00 to 10:15, so its grid line belongs at the
            // left edge rather than the candle centre.
            ticks.push(TimeTick {
                x: plot.x + index as f64 * slot,
                label: time_label(at(bar), timeframe),
            });
        }
    }
    ticks
}

fn stride_time_ticks<T>(
    items: &[T],
    at: fn(&T) -> DateTime<Utc>,
    plot_width: f64,
    slot: f64,
    plot: &Rect,
    timeframe: Timeframe,
) -> Vec<TimeTick> {
    let target = ((plot_width / 110.0).floor() as usize).clamp(2, 8);
    let stride = (items.len() / target).max(1);
    let mut ticks = Vec::new();
    for (index, bar) in items.iter().enumerate() {
        if index % stride != 0 {
            continue;
        }
        ticks.push(TimeTick {
            x: plot.x + index as f64 * slot,
            label: time_label(at(bar), timeframe),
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
