use super::MAX_VISIBLE;
use crate::gui::AppState;
use alpa_domain::{Bar, Market, Timeframe};
use chrono::{DateTime, Datelike, Duration, Months, Utc};

/// Timeframe and market needed to turn blank chart slots into times.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SeriesClock {
    pub timeframe: Timeframe,
    pub crypto: bool,
    pub replay: bool,
}

impl SeriesClock {
    pub(crate) fn for_state(state: &AppState) -> Self {
        Self {
            timeframe: state.selection.timeframe,
            crypto: Market::from_symbol(&state.selection.symbol).is_crypto(),
            replay: state.replay.session.is_some(),
        }
    }
}

/// Time for a slot relative to the loaded bars.
///
/// Slots inside the bars return the real timestamp. Slots in the blank
/// padding before the first bar or after the last one are extrapolated from
/// the nearest bar, so hover and drawings still have a time in empty space.
pub(crate) fn slot_time(bars: &[Bar], clock: SeriesClock, index: isize) -> Option<DateTime<Utc>> {
    let first = bars.first()?.time;
    let last = bars.last()?.time;
    if let Ok(index) = usize::try_from(index) {
        if let Some(bar) = bars.get(index) {
            return Some(bar.time);
        }
        let index = isize::try_from(index).ok()?;
        let len = isize::try_from(bars.len()).ok()?;
        if clock.replay && index >= len {
            return None;
        }
        let steps = index.checked_sub(len)?.checked_add(1)?;
        return step_time(last, clock, steps);
    }
    step_time(first, clock, index)
}

/// Slot index for a time, relative to the loaded bars.
///
/// Real timestamps map to their bar. Other times are extrapolated, so a point
/// placed in blank space keeps its slot as new bars arrive.
pub(crate) fn slot_of_time(bars: &[Bar], clock: SeriesClock, time: DateTime<Utc>) -> Option<isize> {
    let first = bars.first()?.time;
    let last = bars.last()?.time;
    if clock.replay && time > last {
        return None;
    }
    if let Some(index) = bars.iter().position(|bar| bar.time == time) {
        return Some(index as isize);
    }
    if time >= last {
        let last_index = isize::try_from(bars.len()).ok()?.checked_sub(1)?;
        last_index.checked_add(steps_between(last, time, clock))
    } else {
        steps_between(time, first, clock).checked_neg()
    }
}

fn step_time(from: DateTime<Utc>, clock: SeriesClock, steps: isize) -> Option<DateTime<Utc>> {
    let steps_i64 = i64::try_from(steps).ok()?;
    match clock.timeframe {
        Timeframe::Month1 => {
            let date = from.date_naive().with_day(1).unwrap_or(from.date_naive());
            let months = Months::new(u32::try_from(steps.unsigned_abs()).ok()?);
            let date = if steps >= 0 {
                date.checked_add_months(months)
            } else {
                date.checked_sub_months(months)
            };
            date.map(|date| date.and_time(chrono::NaiveTime::MIN).and_utc())
        }
        Timeframe::Week1 => from.checked_add_signed(Duration::try_weeks(steps_i64)?),
        Timeframe::Day1 if clock.crypto => from.checked_add_signed(Duration::try_days(steps_i64)?),
        Timeframe::Day1 => step_weekdays(from, steps),
        _ => {
            let seconds = clock.timeframe.seconds().unwrap_or(86_400);
            let delta = steps_i64.checked_mul(seconds)?;
            from.checked_add_signed(Duration::try_seconds(delta)?)
        }
    }
}

fn steps_between(from: DateTime<Utc>, to: DateTime<Utc>, clock: SeriesClock) -> isize {
    match clock.timeframe {
        Timeframe::Month1 => {
            let from = from.date_naive();
            let to = to.date_naive();
            (i64::from(to.year()) * 12 + i64::from(to.month0())
                - (i64::from(from.year()) * 12 + i64::from(from.month0()))) as isize
        }
        Timeframe::Week1 => ((to - from).num_seconds() as f64 / 604_800.0).round() as isize,
        Timeframe::Day1 if clock.crypto => ((to - from).num_days() as f64).round() as isize,
        Timeframe::Day1 => weekdays_between(from, to),
        _ => {
            let seconds = clock.timeframe.seconds().unwrap_or(86_400);
            ((to - from).num_seconds() as f64 / seconds as f64).round() as isize
        }
    }
}

fn shift_days(from: DateTime<Utc>, days: i64) -> Option<DateTime<Utc>> {
    from.checked_add_signed(Duration::try_days(days)?)
}

fn step_weekdays(from: DateTime<Utc>, steps: isize) -> Option<DateTime<Utc>> {
    if steps == 0 {
        return Some(from);
    }
    let direction = if steps > 0 { 1_i64 } else { -1_i64 };
    let mut time = from;
    let mut left = steps.unsigned_abs();
    // Normalize a weekend starting point first. After that, each five
    // weekdays is exactly one calendar week, so even enormous offsets take
    // constant time rather than iterating once per slot.
    while left > 0 && matches!(time.weekday(), chrono::Weekday::Sat | chrono::Weekday::Sun) {
        time = shift_days(time, direction)?;
        if !matches!(time.weekday(), chrono::Weekday::Sat | chrono::Weekday::Sun) {
            left -= 1;
        }
    }
    if left == 0 {
        return Some(time);
    }
    let weeks = left / 5;
    if weeks > 0 {
        let days = i64::try_from(weeks.checked_mul(7)?)
            .ok()?
            .checked_mul(direction)?;
        time = shift_days(time, days)?;
        left %= 5;
    }
    while left > 0 {
        time = shift_days(time, direction)?;
        if !matches!(time.weekday(), chrono::Weekday::Sat | chrono::Weekday::Sun) {
            left -= 1;
        }
    }
    Some(time)
}

fn weekdays_between(from: DateTime<Utc>, to: DateTime<Utc>) -> isize {
    if to == from {
        return 0;
    }
    let direction: i64 = if to > from { 1 } else { -1 };
    let mut time = from;
    let mut count = 0_isize;
    while time != to {
        time += Duration::days(direction);
        if !matches!(time.weekday(), chrono::Weekday::Sat | chrono::Weekday::Sun) {
            count += direction as isize;
        }
        if direction > 0 && time >= to || direction < 0 && time <= to {
            break;
        }
    }
    count
}

/// Time labels for a viewport that contains no loaded candles.
///
/// Only timestamps are extrapolated; no candles or other market data are
/// fabricated for the blank view.
pub(crate) fn blank_time_ticks(
    state: &AppState,
    all: &[Bar],
    first: f64,
    visible: f64,
    layout: &alpa_chart::ChartLayout,
) -> Vec<alpa_chart::TimeTick> {
    if all.is_empty() || !first.is_finite() || !visible.is_finite() || visible <= 0.0 {
        return Vec::new();
    }
    let start = first.floor() as isize;
    let end = (first + visible).ceil() as isize;
    let count = (end as i128 - start as i128).clamp(0, MAX_VISIBLE as i128 + 2) as usize;
    if count == 0 {
        return Vec::new();
    }
    let clock = SeriesClock::for_state(state);
    let mut times = Vec::with_capacity(count);
    for offset in 0..count {
        let index =
            (start as i128 + offset as i128).clamp(isize::MIN as i128, isize::MAX as i128) as isize;
        let Some(time) = slot_time(all, clock, index) else {
            return Vec::new();
        };
        times.push(time);
    }
    let shift = (start as f64 - first) * layout.slot;
    let mut ticks = alpa_chart::time_ticks_for_times(
        &times,
        layout.plot.w,
        layout.slot,
        &layout.plot,
        state.selection.timeframe,
    );
    for tick in &mut ticks {
        tick.x += shift;
    }
    ticks
}
