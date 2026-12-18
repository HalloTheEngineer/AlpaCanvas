//! Chart geometry, hit testing, and visible-window helpers.

use super::*;
use crate::gui::chart_series::series;
use alpa_domain::Market;
use chrono::{DateTime, Datelike, Duration, Months, Utc};

/// Timeframe and market needed to turn blank chart slots into times.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SeriesClock {
    pub timeframe: Timeframe,
    pub crypto: bool,
}

impl SeriesClock {
    pub(crate) fn for_state(state: &AppState) -> Self {
        Self {
            timeframe: state.timeframe,
            crypto: Market::from_symbol(&state.selected).is_crypto(),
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
        return Some(step_time(
            last,
            clock,
            index as isize - bars.len() as isize + 1,
        ));
    }
    Some(step_time(first, clock, index))
}

/// Slot index for a time, relative to the loaded bars.
///
/// Real timestamps map to their bar. Other times are extrapolated, so a point
/// placed in blank space keeps its slot as new bars arrive.
pub(crate) fn slot_of_time(bars: &[Bar], clock: SeriesClock, time: DateTime<Utc>) -> Option<isize> {
    let first = bars.first()?.time;
    let last = bars.last()?.time;
    if let Some(index) = bars.iter().position(|bar| bar.time == time) {
        return Some(index as isize);
    }
    if time >= last {
        Some(bars.len() as isize - 1 + steps_between(last, time, clock))
    } else {
        Some(-steps_between(time, first, clock))
    }
}

fn step_time(from: DateTime<Utc>, clock: SeriesClock, steps: isize) -> DateTime<Utc> {
    match clock.timeframe {
        Timeframe::Month1 => {
            let date = from.date_naive().with_day(1).unwrap_or(from.date_naive());
            let months = Months::new(steps.unsigned_abs() as u32);
            let date = if steps >= 0 {
                date.checked_add_months(months)
            } else {
                date.checked_sub_months(months)
            };
            date.map_or(from, |date| date.and_time(chrono::NaiveTime::MIN).and_utc())
        }
        Timeframe::Week1 => from + Duration::weeks(steps as i64),
        Timeframe::Day1 if clock.crypto => from + Duration::days(steps as i64),
        Timeframe::Day1 => step_weekdays(from, steps),
        _ => from + Duration::seconds(clock.timeframe.seconds().unwrap_or(86_400) * steps as i64),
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

fn step_weekdays(from: DateTime<Utc>, steps: isize) -> DateTime<Utc> {
    let direction = steps.signum();
    let mut time = from;
    let mut left = steps.unsigned_abs();
    while left > 0 {
        time += Duration::days(direction as i64);
        if !matches!(time.weekday(), chrono::Weekday::Sat | chrono::Weekday::Sun) {
            left -= 1;
        }
    }
    time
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

/// The loaded bars and blank pad slots that make up the current view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct View {
    /// Index of the first loaded bar inside the full series.
    pub start: usize,
    /// Number of loaded bars in the view.
    pub data_len: usize,
    /// Blank slots before the first loaded bar.
    pub pad_start: usize,
    /// Blank slots after the last loaded bar.
    pub pad_end: usize,
    /// Total slots, including padding.
    pub visible: usize,
}

pub(crate) fn current_price_range(state: &AppState) -> Option<(f64, f64)> {
    let all = series(state, &(state.selected.clone(), state.timeframe))?;
    chart_view(state, all, 800.0, 600.0).map(|(_, layout)| (layout.lo, layout.hi))
}

/// Resolve the visible window, including blank padding around the data.
///
/// `offset` counts back from the newest bar. A negative value shows blank
/// space after the newest bar; a value past `len - visible` shows blank space
/// before the oldest. Each side is capped at one screen of padding.
pub(crate) fn view_slice(len: usize, visible: usize, offset: i64) -> View {
    let visible = visible.max(1);
    let max_back = len.saturating_sub(1) as i64;
    let max_forward = -(visible as i64 - 1);
    let offset = offset.clamp(max_forward, max_back.max(0));
    let start = len as i64 - offset - visible as i64;
    let data_start = start.clamp(0, len as i64) as usize;
    let data_end = (start + visible as i64).clamp(0, len as i64) as usize;
    View {
        start: data_start,
        data_len: data_end.saturating_sub(data_start),
        pad_start: (0 - start).max(0) as usize,
        pad_end: (start + visible as i64 - len as i64).max(0) as usize,
        visible,
    }
}

/// Clamp a stored offset after a resize or symbol change.
pub(crate) fn clamp_offset(offset: i64, len: usize, visible: usize) -> i64 {
    let visible = visible.max(1);
    offset.clamp(-(visible as i64 - 1), len.saturating_sub(1) as i64)
}

/// Viewport the renderer and hit-testing should use.
///
/// While a zoom or fit animation is running this is the sampled window; the
/// target lives in the application state so gestures and history paging see
/// where the chart is heading.
pub(crate) fn viewport(state: &AppState, len: usize) -> (usize, i64) {
    match state.view_anim {
        Some(anim) => super::viewport::sample_window(len, anim.visible, anim.offset),
        None => (state.visible, state.offset),
    }
}

/// Lay out the current view, including any blank padding.
pub(crate) fn chart_view(
    state: &AppState,
    all: &[Bar],
    width: f64,
    height: f64,
) -> Option<(View, ChartLayout)> {
    if all.is_empty() {
        return None;
    }
    let (visible, offset) = viewport(state, all.len());
    let visible = visible.max(10).min(all.len());
    let mut view = view_slice(all.len(), visible, offset);
    // Draw the continuous window: while a zoom eases the bars move by less
    // than a slot per frame, and the fractional padding carries the sub-bar
    // part of the position.
    let slice = super::viewport::window_slice(state, all.len());
    view.start = slice.start;
    view.data_len = slice.data_len;
    let bars = &all[view.start..view.start + view.data_len];
    let layout = layout_for(state, bars, slice.pad_start, slice.pad_end, width, height);
    Some((view, layout))
}

pub(crate) fn axis_scale_range(
    active: AxisDrag,
    dy: f64,
    plot_height: f64,
    log: bool,
) -> Option<(f64, f64)> {
    let factor = (dy / plot_height.max(1.0) * 2.5).exp().clamp(0.05, 20.0);
    if log && active.lo > 0.0 && active.anchor > 0.0 {
        let lo = active.lo.ln();
        let hi = active.hi.ln();
        let anchor = active.anchor.ln();
        let next_lo = (anchor - (anchor - lo) * factor).exp();
        let next_hi = (anchor + (hi - anchor) * factor).exp();
        return (next_lo.is_finite() && next_hi.is_finite() && next_hi > next_lo)
            .then_some((next_lo, next_hi));
    }
    let lo = active.anchor - (active.anchor - active.lo) * factor;
    let hi = active.anchor + (active.hi - active.anchor) * factor;
    (lo.is_finite() && hi.is_finite() && hi > lo).then_some((lo, hi))
}

/// Shift a manual price range vertically with the pointer.
pub(crate) fn pan_price_range(
    range: (f64, f64),
    dy: f64,
    plot_height: f64,
    log: bool,
) -> Option<(f64, f64)> {
    let (lo, hi) = range;
    if !(lo.is_finite()
        && hi.is_finite()
        && hi > lo
        && dy.is_finite()
        && plot_height.is_finite()
        && plot_height > 0.0)
    {
        return None;
    }
    if log && lo > 0.0 {
        let shift = dy / plot_height * (hi / lo).ln();
        let next_lo = lo * shift.exp();
        let next_hi = hi * shift.exp();
        return (next_lo.is_finite() && next_hi.is_finite() && next_hi > next_lo)
            .then_some((next_lo, next_hi));
    }
    let shift = dy / plot_height * (hi - lo);
    Some((lo + shift, hi + shift))
}

pub(crate) fn visible_pane_count(state: &AppState) -> usize {
    state
        .indicators
        .iter()
        .filter(|config| config.visible && config.pane() == alpa_indicators::Pane::Separate)
        .count()
        .min(alpa_chart::panes::MAX_PANES)
}

pub(crate) fn pane_stack_for(state: &AppState, width: f64, height: f64) -> alpa_chart::PaneStack {
    alpa_chart::pane_stack(width, height, visible_pane_count(state))
}

pub(crate) fn layout_for(
    state: &AppState,
    bars: &[Bar],
    pad_start: f64,
    pad_end: f64,
    width: f64,
    height: f64,
) -> ChartLayout {
    let base = build_layout(
        state,
        bars,
        pad_start,
        pad_end,
        width,
        height,
        if state.auto_scale {
            None
        } else {
            state
                .view_anim
                .and_then(|anim| anim.range)
                .or(state.price_range)
        },
    );
    if !state.auto_scale {
        state.last_auto_range.set(Some((base.lo, base.hi)));
        return base;
    }
    let final_layout = match state.range_blend {
        Some(blend) => {
            let now = std::time::Instant::now();
            let mixed = if state.log_scale {
                blend.mix_log((base.lo, base.hi), now)
            } else {
                blend.mix((base.lo, base.hi), now)
            };
            mixed
                .map(|range| {
                    build_layout(state, bars, pad_start, pad_end, width, height, Some(range))
                })
                .unwrap_or(base)
        }
        None => base,
    };
    state
        .last_auto_range
        .set(Some((final_layout.lo, final_layout.hi)));
    final_layout
}

/// Automatic range target used to decide whether a blend is worthwhile.
pub(crate) fn auto_range_target(state: &AppState) -> Option<(f64, f64)> {
    if !state.auto_scale {
        return None;
    }
    let key = (state.selected.clone(), state.timeframe);
    let all = series(state, &key)?;
    if all.is_empty() {
        return None;
    }
    let slice = super::viewport::window_slice(state, all.len());
    let bars = &all[slice.start..slice.start + slice.data_len];
    let layout = build_layout(
        state,
        bars,
        slice.pad_start,
        slice.pad_end,
        800.0,
        600.0,
        None,
    );
    Some((layout.lo, layout.hi))
}

#[allow(clippy::too_many_arguments)]
fn build_layout(
    state: &AppState,
    bars: &[Bar],
    pad_start: f64,
    pad_end: f64,
    width: f64,
    height: f64,
    range: Option<(f64, f64)>,
) -> ChartLayout {
    let stack = pane_stack_for(state, width, height);
    let mark = if state.auto_scale {
        extended_live_price(state, bars)
    } else {
        None
    };
    alpa_chart::layout_with_pads_volume_scale(
        bars,
        width,
        stack.layout_height,
        state.timeframe,
        range,
        !Market::from_symbol(&state.selected).is_crypto(),
        mark,
        pad_start,
        pad_end,
        state.chart_style.volume,
        if state.log_scale {
            alpa_chart::PriceScale::Log
        } else {
            alpa_chart::PriceScale::Linear
        },
    )
}

/// Wheel delta for zooming. Shift+wheel may arrive as horizontal scrolling
/// on some backends, so the gesture uses whichever axis moved the most.
pub(crate) fn scroll_delta(dx: f64, dy: f64, shift: bool) -> f64 {
    if shift && dx.abs() > dy.abs() {
        dx
    } else {
        dy
    }
}

/// Wheel direction: scrolling up zooms in, down zooms out.
pub(crate) fn scroll_zoom_factor(dy: f64) -> f64 {
    // Per-event 15% steps matched a mouse wheel but made trackpads feel
    // steppy. Scale with the actual delta and clamp pathological events.
    (dy.clamp(-3.0, 3.0) * 0.14).exp()
}

#[cfg(test)]
pub(crate) fn zoom_window(current: usize, factor: f64, len: usize) -> usize {
    if len == 0 {
        return current;
    }
    let max = len.min(MAX_VISIBLE);
    let min = MIN_VISIBLE.min(max).max(1);
    ((current.min(max) as f64 * factor).round() as usize).clamp(min, max)
}

/// Fractional window for accumulating rapid wheel events without rounding
/// on every step.
pub(crate) fn zoom_window_f64(current: f64, factor: f64, len: usize) -> f64 {
    if len == 0 {
        return current;
    }
    let max = len.min(MAX_VISIBLE) as f64;
    let min = MIN_VISIBLE.min(len).max(1) as f64;
    (current * factor).clamp(min, max)
}

/// Zoom the visible window while keeping the bar under the cursor fixed.
///
/// `cursor_local` is the fractional bar index inside the visible window.
/// Returns the new visible count and the offset that preserves the anchor.
#[cfg(test)]
pub(crate) fn zoom_at(
    current: usize,
    offset: i64,
    len: usize,
    factor: f64,
    cursor_local: f64,
) -> (usize, i64) {
    if len == 0 || current == 0 {
        return (current, offset);
    }
    let current = current.min(len);
    let offset = clamp_offset(offset, len, current);
    let next = zoom_window(current, factor, len);
    zoom_to_anchor(current, offset, len, next, cursor_local)
}

/// Zoom to an already computed window while keeping the bar under the cursor
/// fixed.
///
/// Blank space after the newest bar is allowed: zooming out with the pointer
/// near the left edge reveals future padding instead of sliding the anchor.
#[cfg(test)]
pub(crate) fn zoom_to_anchor(
    current: usize,
    offset: i64,
    len: usize,
    next: usize,
    cursor_local: f64,
) -> (usize, i64) {
    if len == 0 || current == 0 {
        return (current, offset);
    }
    let current = current.min(len);
    let offset = clamp_offset(offset, len, current);
    let next = next.clamp(1, len.min(MAX_VISIBLE));
    if next == current {
        return (current, offset);
    }
    let cursor = cursor_local.clamp(0.0, current as f64);
    let anchor = (len as i64 - offset - current as i64) as f64 + cursor;
    let next_cursor = cursor * next as f64 / current as f64;
    let start = (anchor - next_cursor).round() as i64;
    let next_offset = len as i64 - next as i64 - start;
    (next, clamp_offset(next_offset, len, next))
}

/// Scale a manual price range around an anchor price.
///
/// `scale` multiplies the visible span: values below one zoom in and values
/// above one zoom out, matching the visible-bar factor used on the time axis.
pub(crate) fn zoom_price_range(
    range: (f64, f64),
    anchor: f64,
    scale: f64,
    log: bool,
) -> Option<(f64, f64)> {
    let (lo, hi) = range;
    if !(lo.is_finite()
        && hi.is_finite()
        && hi > lo
        && anchor.is_finite()
        && scale.is_finite()
        && scale > 0.0)
    {
        return None;
    }
    if log && lo > 0.0 && anchor > 0.0 {
        let lo = lo.ln();
        let hi = hi.ln();
        let anchor = anchor.ln().clamp(lo, hi);
        let next = (
            (anchor - (anchor - lo) * scale).exp(),
            (anchor + (hi - anchor) * scale).exp(),
        );
        return (next.0.is_finite() && next.1.is_finite() && next.1 > next.0).then_some(next);
    }
    let anchor = anchor.clamp(lo, hi);
    let next = (
        anchor - (anchor - lo) * scale,
        anchor + (hi - anchor) * scale,
    );
    (next.0.is_finite() && next.1.is_finite() && next.1 > next.0).then_some(next)
}

pub(crate) fn fit_window(len: usize) -> usize {
    len.clamp(MIN_VISIBLE, MAX_VISIBLE)
}

/// Pointer position resolved for a drawing tool, including the volume strip.
pub(crate) fn drawing_point_at(
    state: &AppState,
    width: f64,
    height: f64,
    x: f64,
    y: f64,
) -> Option<MeasurePoint> {
    let key = (state.selected.clone(), state.timeframe);
    let all = series(state, &key)?;
    if all.is_empty() {
        return None;
    }
    let (view, layout) = chart_view(state, all, width, height)?;
    if !drawing_bounds(&layout).contains(x, y) {
        return None;
    }
    let index = layout.bar_index_at(x)?;
    let bars = &all[view.start..view.start + view.data_len];
    let time = slot_time(bars, SeriesClock::for_state(state), index)?;
    Some(MeasurePoint {
        time,
        value: layout.y_to_price_extended(y),
    })
}

pub(crate) fn measure_point_at(
    state: &AppState,
    width: f64,
    height: f64,
    x: f64,
    y: f64,
) -> Option<MeasurePoint> {
    let key = (state.selected.clone(), state.timeframe);
    let all = series(state, &key)?;
    if all.is_empty() {
        return None;
    }
    let (view, layout) = chart_view(state, all, width, height)?;
    if !layout.plot.contains(x, y) {
        return None;
    }
    let index = layout.bar_index_at(x)?;
    let bars = &all[view.start..view.start + view.data_len];
    let time = slot_time(bars, SeriesClock::for_state(state), index)?;
    Some(MeasurePoint {
        time,
        value: layout.y_to_price(y),
    })
}

pub(crate) fn snap_drawing_point(
    state: &AppState,
    point: MeasurePoint,
    snap: bool,
) -> DrawingPoint {
    let price = if snap {
        let key = (state.selected.clone(), state.timeframe);
        state
            .bars
            .get(&key)
            .and_then(|all| all.iter().find(|bar| bar.time == point.time))
            .map(|bar| {
                [bar.open, bar.high, bar.low, bar.close]
                    .into_iter()
                    .map(alpa_chart::to_f64)
                    .min_by(|left, right| {
                        (*left - point.value)
                            .abs()
                            .total_cmp(&(*right - point.value).abs())
                    })
                    .unwrap_or(point.value)
            })
            .unwrap_or(point.value)
    } else {
        point.value
    };
    DrawingPoint {
        time: point.time,
        price,
    }
}

pub(crate) fn add_drawing(state: &mut AppState, options: &ResolveOptions, drawing: Drawing) {
    tracing::debug!(kind = ?drawing.kind, "drawing added");
    let before = state
        .drawings
        .get(&state.selected, state.timeframe)
        .to_vec();
    drawings::remember(&mut state.drawing_undo, &mut state.drawing_redo, before);
    let len = {
        let list = state.drawings.get_mut(&state.selected, state.timeframe);
        list.push(drawing);
        if list.len() > drawings::MAX_DRAWINGS_PER_CHART {
            list.remove(0);
        }
        list.len()
    };
    state.selected_drawing = Some(len.saturating_sub(1));
    state.drawing_draft = None;
    if let Err(error) = drawings::save(options, &state.drawings) {
        tracing::warn!(%error, "saving drawings failed");
    }
}

pub(crate) fn drawing_color(kind: DrawingKind, style: DrawingStyle) -> (f64, f64, f64) {
    style
        .color
        .and_then(|index| {
            let index = usize::from(index);
            (index < drawings::PALETTE_LEN).then(|| drawings::palette_rgb(index))
        })
        .unwrap_or(match kind {
            DrawingKind::Horizontal => draw_horizontal(),
            DrawingKind::Trend => draw_trend(),
            DrawingKind::Rectangle => draw_rectangle(),
            DrawingKind::Fibonacci => draw_fibonacci(),
        })
}

pub(crate) fn drawing_xy(
    point: DrawingPoint,
    bars: &[alpa_domain::Bar],
    layout: &ChartLayout,
    clock: SeriesClock,
) -> Option<(f64, f64)> {
    let x = x_at_time(bars, layout, clock, point.time)?;
    let y = layout.price_to_y(point.price);
    drawing_bounds(layout).contains(x, y).then_some((x, y))
}

/// Region drawings may occupy: the price pane plus the volume strip below.
pub(crate) fn drawing_bounds(layout: &ChartLayout) -> Rect {
    let bottom = layout.volume.bottom().max(layout.plot.bottom());
    Rect {
        x: layout.plot.x,
        y: layout.plot.y,
        w: layout.plot.w,
        h: (bottom - layout.plot.y).max(layout.plot.h),
    }
}

/// Pointer position resolved to a chart slot.
#[derive(Clone, Copy, Debug)]
pub(crate) struct HoverSlot {
    /// Snapped x of the slot under the pointer.
    pub x: f64,
    /// Time of the slot, extrapolated for blank padding.
    pub time: DateTime<Utc>,
    /// Index into the visible bars, or `None` in blank padding.
    pub bar: Option<usize>,
}

/// Slot under the pointer, including blank slots without candles.
pub(crate) fn hover_slot(
    state: &AppState,
    layout: &ChartLayout,
    stack: &alpa_chart::PaneStack,
    bars: &[alpa_domain::Bar],
) -> Option<HoverSlot> {
    let (x, y) = state.hover?;
    let over = layout.plot.contains(x, y)
        || layout.volume.contains(x, y)
        || stack.panes.iter().any(|pane| pane.contains(x, y));
    if !over {
        return None;
    }
    let slot = layout.slot_at_x(x)?;
    let index = (slot as f64 - layout.pad_start).round() as isize;
    Some(HoverSlot {
        x: layout.slot_center_x(slot),
        time: slot_time(bars, SeriesClock::for_state(state), index)?,
        bar: usize::try_from(index)
            .ok()
            .filter(|index| *index < bars.len()),
    })
}

/// Horizontal center of a time, including times in the blank padding.
pub(crate) fn x_at_time(
    bars: &[alpa_domain::Bar],
    layout: &ChartLayout,
    clock: SeriesClock,
    time: DateTime<Utc>,
) -> Option<f64> {
    let index = slot_of_time(bars, clock, time)?;
    let slot = layout.pad_start + index as f64;
    (slot >= 0.0 && slot < layout.bar_count as f64).then(|| layout.slot_center_x_f(slot))
}

pub(crate) fn drawing_geometry(
    drawing: &Drawing,
    bars: &[alpa_domain::Bar],
    layout: &ChartLayout,
    clock: SeriesClock,
) -> Option<DrawingGeometry> {
    if drawing.kind == DrawingKind::Horizontal {
        let y = layout.price_to_y(drawing.start.price);
        if !drawing_bounds(layout).contains(layout.plot.x, y) {
            return None;
        }
        return Some(DrawingGeometry {
            start_x: layout.plot.x,
            start_y: y,
            end_x: layout.plot.right(),
            end_y: y,
        });
    }
    let (start_x, start_y) = drawing_xy(drawing.start, bars, layout, clock)?;
    let (end_x, end_y) = drawing_xy(drawing.end, bars, layout, clock)?;
    Some(DrawingGeometry {
        start_x,
        start_y,
        end_x,
        end_y,
    })
}

pub(crate) fn drawing_hit_at(
    state: &AppState,
    width: f64,
    height: f64,
    x: f64,
    y: f64,
) -> Option<usize> {
    drawing_grab_at(state, width, height, x, y).map(|(index, _)| index)
}

pub(crate) fn drawing_grab_at(
    state: &AppState,
    width: f64,
    height: f64,
    x: f64,
    y: f64,
) -> Option<(usize, DragHandle)> {
    let key = (state.selected.clone(), state.timeframe);
    let all = series(state, &key)?;
    if all.is_empty() {
        return None;
    }
    let (view, layout) = chart_view(state, all, width, height)?;
    let bars = &all[view.start..view.start + view.data_len];
    if !drawing_bounds(&layout).contains(x, y) {
        return None;
    }
    state
        .drawings
        .get(&state.selected, state.timeframe)
        .iter()
        .enumerate()
        .rev()
        .find_map(|(index, drawing)| {
            let geometry = drawing_geometry(drawing, bars, &layout, SeriesClock::for_state(state))?;
            let selected = state.selected_drawing == Some(index);
            if selected || drawing.kind != DrawingKind::Rectangle {
                for (handle, handle_x, handle_y) in drawing_handles(drawing.kind, geometry) {
                    let distance = ((x - handle_x).powi(2) + (y - handle_y).powi(2)).sqrt();
                    if distance <= DRAW_TOLERANCE + 2.0 {
                        return Some((index, handle));
                    }
                }
            }
            hit_test(drawing.kind, geometry, x, y, DRAW_TOLERANCE)
                .then_some((index, DragHandle::Body))
        })
}
