//! Chart geometry, hit testing, and visible-window helpers.

use super::extended_live_price;
use super::{
    draw_fibonacci, draw_horizontal, draw_rectangle, draw_trend, drawing_handles, hit_test,
    view_slice, AxisDrag, DragHandle, Drawing, DrawingGeometry, DrawingKind, DrawingPoint,
    DrawingStyle, DRAW_TOLERANCE, MAX_VISIBLE, MIN_VISIBLE,
};
use crate::gui::drawings;
use crate::gui::AppState;
use alpa_chart::{ChartLayout, MeasurePoint, Rect};
use alpa_client::ResolveOptions;
use alpa_domain::Bar;

use crate::gui::chart_series::{presentation, series};
pub(crate) use alpa_chart::zoom_price_range;
use alpa_domain::Market;
use chrono::{DateTime, Utc};

use super::slots::blank_time_ticks;
pub(crate) use super::slots::{slot_of_time, slot_time, SeriesClock};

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
    /// Integer index of the left edge in the full series, including blank space.
    pub first: i64,
    /// Total slots, including padding.
    pub visible: usize,
}

pub(crate) fn current_price_range(state: &AppState) -> Option<(f64, f64)> {
    let all = series(
        state,
        &(state.selection.symbol.clone(), state.selection.timeframe),
    )?;
    chart_view(state, all, 800.0, 600.0).map(|(_, layout)| (layout.lo, layout.hi))
}

/// Capture an exact manual range after a reset or when a new series arrives.
/// The target window is measured without the sampled animation, then the
/// animation is restored with that same exact range on both ends.
pub(crate) fn ensure_manual_range(state: &mut AppState) {
    if state.chart_prefs.auto_scale || state.viewport.price_range.is_some() {
        return;
    }
    let anim = state.viewport.view_anim.take();
    let range = current_price_range(state);
    state.viewport.price_range = range;
    if let Some(range) = range {
        state.chart_prefs.range_blend = None;
        if let Some(mut anim) = anim {
            anim.range = Some(range);
            anim.target_range = Some(range);
            anim.range_zoom = None;
            state.viewport.view_anim = Some(anim);
        }
    } else {
        state.viewport.view_anim = anim;
    }
}

/// Vertical price-canvas hit testing, including the overlaid volume strip.
/// Volume is painted over the same price canvas, so it must not create a dead
/// zone for crosshair, measure, drag, or wheel interactions.
pub(crate) fn price_y_contains(layout: &ChartLayout, y: f64) -> bool {
    y >= layout.plot.y && y <= layout.plot.bottom()
}

pub(crate) fn price_point_contains(layout: &ChartLayout, x: f64, y: f64) -> bool {
    layout.plot.contains(x, y) && price_y_contains(layout, y)
}

pub(crate) fn price_axis_contains(layout: &ChartLayout, x: f64, y: f64) -> bool {
    x >= layout.plot.right()
        && x <= layout.plot.right() + alpa_chart::PRICE_AXIS_WIDTH
        && price_y_contains(layout, y)
}

/// Viewport the renderer and hit-testing should use.
///
/// While a zoom or fit animation is running this is the sampled window; the
/// target lives in the application state so gestures and history paging see
/// where the chart is heading.
pub(crate) fn viewport(state: &AppState, len: usize) -> (usize, i64) {
    match state.viewport.view_anim {
        Some(anim) => super::viewport::sample_window(len, anim.visible, anim.offset),
        None => (state.viewport.visible, state.viewport.offset),
    }
}

/// Lay out the current view, including any blank padding.
pub(crate) fn chart_view(
    state: &AppState,
    all: &[Bar],
    width: f64,
    height: f64,
) -> Option<(View, ChartLayout)> {
    let presentation = presentation(state.chart_prefs.style.candle, all);
    chart_view_with_presentation(state, all, presentation.as_ref(), width, height)
}

/// Lay out raw analytical bars and their presentation-only price geometry.
pub(crate) fn chart_view_with_presentation(
    state: &AppState,
    all: &[Bar],
    presentation: &[Bar],
    width: f64,
    height: f64,
) -> Option<(View, ChartLayout)> {
    if all.is_empty() || all.len() != presentation.len() {
        return None;
    }
    let (visible, offset) = viewport(state, all.len());
    let visible = visible.clamp(1, MAX_VISIBLE);
    let mut view = view_slice(all.len(), visible, offset);
    // Draw the continuous window: while a zoom eases the bars move by less
    // than a slot per frame, and the fractional padding carries the sub-bar
    // part of the position.
    let slice = super::viewport::window_slice(state, all.len());
    view.start = slice.start;
    view.data_len = slice.data_len;
    view.first = slice.first.round() as i64;
    let end = view.start + view.data_len;
    let bars = &presentation[view.start..end];
    let raw_bars = &all[view.start..end];
    let extra = super::indicator_cache::overlay_bounds(state, all, view.start, view.data_len);
    let mut layout = layout_for(
        state,
        bars,
        raw_bars,
        extra,
        slice.pad_start,
        slice.pad_end,
        width,
        height,
        slice.first,
    );
    if slice.data_len == 0 {
        layout.time_ticks = blank_time_ticks(
            state,
            all,
            slice.first,
            slice.pad_start + slice.pad_end,
            &layout,
        );
    }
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
        .settings
        .indicators
        .iter()
        .filter(|config| config.visible && config.pane() == alpa_indicators::Pane::Separate)
        .count()
        .min(alpa_chart::panes::MAX_PANES)
}

pub(crate) fn pane_stack_for(state: &AppState, width: f64, height: f64) -> alpa_chart::PaneStack {
    alpa_chart::pane_stack(width, height, visible_pane_count(state))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn layout_for(
    state: &AppState,
    bars: &[Bar],
    raw_bars: &[Bar],
    extra: Option<(f64, f64)>,
    pad_start: f64,
    pad_end: f64,
    width: f64,
    height: f64,
    first_slot: f64,
) -> ChartLayout {
    let mut base = build_layout(
        state,
        bars,
        raw_bars,
        extra,
        pad_start,
        pad_end,
        width,
        height,
        if state.chart_prefs.auto_scale {
            None
        } else {
            state
                .viewport
                .view_anim
                .and_then(|anim| anim.range)
                .or(state.viewport.price_range)
        },
    );
    base.first_slot = first_slot;
    if !state.chart_prefs.auto_scale {
        state
            .chart_prefs
            .last_auto_range
            .set(Some((base.lo, base.hi)));
        return base;
    }
    let mut final_layout = match state.chart_prefs.range_blend {
        Some(blend) => {
            let now = std::time::Instant::now();
            let mixed = if state.chart_prefs.log_scale {
                blend.mix_log((base.lo, base.hi), now)
            } else {
                blend.mix((base.lo, base.hi), now)
            };
            mixed
                .map(|range| {
                    build_layout(
                        state,
                        bars,
                        raw_bars,
                        extra,
                        pad_start,
                        pad_end,
                        width,
                        height,
                        Some(range),
                    )
                })
                .unwrap_or(base)
        }
        None => base,
    };
    final_layout.first_slot = first_slot;
    state
        .chart_prefs
        .last_auto_range
        .set(Some((final_layout.lo, final_layout.hi)));
    final_layout
}

/// Price-range target used to decide whether a blend is worthwhile.
pub(crate) fn price_range_target(state: &AppState) -> Option<(f64, f64)> {
    if !state.chart_prefs.auto_scale {
        return None;
    }
    let key = (state.selection.symbol.clone(), state.selection.timeframe);
    let all = series(state, &key)?;
    if all.is_empty() {
        return None;
    }
    let slice = super::viewport::window_slice(state, all.len());
    let presentation = presentation(state.chart_prefs.style.candle, all);
    let end = slice.start + slice.data_len;
    let bars = &presentation.as_ref()[slice.start..end];
    let raw_bars = &all[slice.start..end];
    let extra = super::indicator_cache::overlay_bounds(state, all, slice.start, slice.data_len);
    let layout = build_layout(
        state,
        bars,
        raw_bars,
        extra,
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
    raw_bars: &[Bar],
    extra: Option<(f64, f64)>,
    pad_start: f64,
    pad_end: f64,
    width: f64,
    height: f64,
    range: Option<(f64, f64)>,
) -> ChartLayout {
    let stack = pane_stack_for(state, width, height);
    let mark = if state.chart_prefs.auto_scale {
        raw_bars
            .last()
            .and_then(|bar| extended_live_price(state, bar))
    } else {
        None
    };
    let range = if bars.is_empty() && range.is_none() {
        state.chart_prefs.last_auto_range.get()
    } else {
        range
    };
    let mut layout = alpa_chart::layout_with_pads_volume_scale(
        bars,
        width,
        stack.layout_height,
        state.selection.timeframe,
        range,
        !Market::from_symbol(&state.selection.symbol).is_crypto(),
        mark,
        extra,
        pad_start,
        pad_end,
        state.chart_prefs.style.volume,
        if state.chart_prefs.log_scale {
            alpa_chart::PriceScale::Log
        } else {
            alpa_chart::PriceScale::Linear
        },
    );
    for (volume, raw) in layout.volume_bars.iter_mut().zip(raw_bars) {
        volume.up = raw.close >= raw.open;
    }
    layout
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
    let max = MAX_VISIBLE;
    let min = MIN_VISIBLE.min(len).max(1);
    ((current.min(max) as f64 * factor).round() as usize).clamp(min, max)
}

/// Fractional window for accumulating rapid wheel events without rounding
/// on every step. The loaded count sets the short-series floor, not the
/// ceiling: zooming out may reveal blank padding while history loads.
pub(crate) fn zoom_window_f64(current: f64, factor: f64, len: usize) -> f64 {
    if len == 0 {
        return current;
    }
    let max = MAX_VISIBLE as f64;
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
    let current = current.min(MAX_VISIBLE);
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
    let current = current.min(MAX_VISIBLE);
    let next = next.clamp(1, MAX_VISIBLE);
    if next == current {
        return (current, offset);
    }
    let cursor = cursor_local.clamp(0.0, current as f64);
    let anchor = len as f64 - offset as f64 - current as f64 + cursor;
    let next_cursor = cursor * next as f64 / current as f64;
    let start = (anchor - next_cursor).round();
    let next_offset = (len as f64 - next as f64 - start).round() as i64;
    (next, next_offset)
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
    let key = (state.selection.symbol.clone(), state.selection.timeframe);
    let all = series(state, &key)?;
    if all.is_empty() {
        return None;
    }
    let (_, layout) = chart_view(state, all, width, height)?;
    if !drawing_bounds(&layout).contains(x, y) {
        return None;
    }
    let index = layout.global_bar_index_at(x)?;
    let time = slot_time(all, SeriesClock::for_state(state), index)?;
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
    let key = (state.selection.symbol.clone(), state.selection.timeframe);
    let all = series(state, &key)?;
    if all.is_empty() {
        return None;
    }
    let (_, layout) = chart_view(state, all, width, height)?;
    if !price_point_contains(&layout, x, y) {
        return None;
    }
    let index = layout.global_bar_index_at(x)?;
    let time = slot_time(all, SeriesClock::for_state(state), index)?;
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
        let key = (state.selection.symbol.clone(), state.selection.timeframe);
        series(state, &key)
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
        .store
        .get(&state.selection.symbol, state.selection.timeframe)
        .to_vec();
    drawings::remember(&mut state.drawings.undo, &mut state.drawings.redo, before);
    let len = {
        let list = state
            .drawings
            .store
            .get_mut(&state.selection.symbol, state.selection.timeframe);
        list.push(drawing);
        if list.len() > drawings::MAX_DRAWINGS_PER_CHART {
            list.remove(0);
        }
        list.len()
    };
    state.drawings.selected = Some(len.saturating_sub(1));
    state.drawings.draft = None;
    if let Err(error) = drawings::save(options, &state.drawings.store) {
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

/// Region drawings may occupy: the full price canvas, including its volume overlay.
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
    view: &View,
    all: &[alpa_domain::Bar],
) -> Option<HoverSlot> {
    let (x, y) = state.viewport.hover?;
    let over = layout.plot.contains(x, y)
        || layout.volume.contains(x, y)
        || stack.panes.iter().any(|pane| pane.contains(x, y));
    if !over {
        return None;
    }
    let slot = layout.slot_at_x(x)?;
    let index = layout.global_bar_index_at(x)?;
    let start = isize::try_from(view.start).ok()?;
    let local = index.checked_sub(start)?;
    Some(HoverSlot {
        x: layout.slot_center_x(slot),
        time: slot_time(all, SeriesClock::for_state(state), index)?,
        bar: usize::try_from(local)
            .ok()
            .filter(|index| *index < view.data_len),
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
    let slot = index as f64 - layout.first_slot;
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
    let key = (state.selection.symbol.clone(), state.selection.timeframe);
    let all = series(state, &key)?;
    if all.is_empty() {
        return None;
    }
    let (_, layout) = chart_view(state, all, width, height)?;
    if !drawing_bounds(&layout).contains(x, y) {
        return None;
    }
    state
        .drawings
        .store
        .get(&state.selection.symbol, state.selection.timeframe)
        .iter()
        .enumerate()
        .rev()
        .find_map(|(index, drawing)| {
            let geometry = drawing_geometry(drawing, all, &layout, SeriesClock::for_state(state))?;
            let selected = state.drawings.selected == Some(index);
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
