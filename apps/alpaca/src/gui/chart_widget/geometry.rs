//! Chart geometry, hit testing, and visible-window helpers.

use super::*;
use crate::gui::chart_series::series;
use alpa_domain::Market;

pub(crate) fn current_price_range(state: &AppState) -> Option<(f64, f64)> {
    let all = series(state, &(state.selected.clone(), state.timeframe))?;
    if all.is_empty() {
        return None;
    }
    let visible = state.visible.max(10).min(all.len());
    let offset = state.offset.min(max_offset(all.len(), visible));
    let end = all.len() - offset;
    let start = end - visible;
    let layout = layout_for(state, &all[start..end], 800.0, 600.0);
    Some((layout.lo, layout.hi))
}

pub(crate) fn axis_scale_range(active: AxisDrag, dy: f64, plot_height: f64) -> Option<(f64, f64)> {
    let factor = (dy / plot_height.max(1.0) * 2.5).exp().clamp(0.05, 20.0);
    let lo = active.anchor - (active.anchor - active.lo) * factor;
    let hi = active.anchor + (active.hi - active.anchor) * factor;
    (lo.is_finite() && hi.is_finite() && hi > lo).then_some((lo, hi))
}

/// Shift a manual price range vertically with the pointer.
pub(crate) fn pan_price_range(range: (f64, f64), dy: f64, plot_height: f64) -> Option<(f64, f64)> {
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

pub(crate) fn layout_for(state: &AppState, bars: &[Bar], width: f64, height: f64) -> ChartLayout {
    let range = if state.auto_scale {
        None
    } else {
        state.price_range
    };
    let stack = pane_stack_for(state, width, height);
    let mark = if state.auto_scale {
        extended_live_price(state, bars)
    } else {
        None
    };
    alpa_chart::layout_with_range_sessions_and_mark(
        bars,
        width,
        stack.layout_height,
        state.timeframe,
        range,
        !Market::from_symbol(&state.selected).is_crypto(),
        mark,
    )
}

/// Wheel direction: scrolling up zooms in, down zooms out.
pub(crate) fn scroll_zoom_factor(dy: f64) -> f64 {
    const STEP: f64 = 1.15;
    if dy < 0.0 {
        1.0 / STEP
    } else {
        STEP
    }
}

pub(crate) fn zoom_window(current: usize, factor: f64, len: usize) -> usize {
    if len == 0 {
        return current;
    }
    let max = len.min(MAX_VISIBLE);
    let min = MIN_VISIBLE.min(max).max(1);
    ((current.min(max) as f64 * factor).round() as usize).clamp(min, max)
}

/// Zoom the visible window while keeping the bar under the cursor fixed.
///
/// `cursor_local` is the fractional bar index inside the visible window.
/// Returns the new visible count and the offset that preserves the anchor.
pub(crate) fn zoom_at(
    current: usize,
    offset: usize,
    len: usize,
    factor: f64,
    cursor_local: f64,
) -> (usize, usize) {
    if len == 0 || current == 0 {
        return (current, offset);
    }
    let current = current.min(len);
    let offset = offset.min(max_offset(len, current));
    let next = zoom_window(current, factor, len);
    if next == current {
        return (current, offset);
    }
    let cursor = cursor_local.clamp(0.0, current as f64);
    let anchor = (len - offset - current) as f64 + cursor;
    let next_cursor = cursor * next as f64 / current as f64;
    let start = (anchor - next_cursor).round() as isize;
    let start = start.clamp(0, len.saturating_sub(next) as isize) as usize;
    (next, len - next - start)
}

/// Scale a manual price range around an anchor price.
///
/// `scale` multiplies the visible span: values below one zoom in and values
/// above one zoom out, matching the visible-bar factor used on the time axis.
pub(crate) fn zoom_price_range(range: (f64, f64), anchor: f64, scale: f64) -> Option<(f64, f64)> {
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

pub(crate) fn max_offset(len: usize, visible: usize) -> usize {
    len.saturating_sub(visible.min(len))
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
    let visible = state.visible.max(10).min(all.len());
    let offset = state.offset.min(max_offset(all.len(), visible));
    let end = all.len() - offset;
    let start = end - visible;
    let layout = layout_for(state, &all[start..end], width, height);
    if !layout.plot.contains(x, y) {
        return None;
    }
    let index = layout.index_at(x, y)?;
    let bar = all.get(start + index)?;
    Some(MeasurePoint {
        time: bar.time,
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
        .and_then(|index| drawings::PALETTE_RGB.get(usize::from(index)).copied())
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
) -> Option<(f64, f64)> {
    let index = bars.iter().position(|bar| bar.time == point.time)?;
    let candle = layout.candles.get(index)?;
    let y = layout.price_to_y(point.price);
    layout
        .plot
        .contains(candle.center_x, y)
        .then_some((candle.center_x, y))
}

pub(crate) fn drawing_geometry(
    drawing: &Drawing,
    bars: &[alpa_domain::Bar],
    layout: &ChartLayout,
) -> Option<DrawingGeometry> {
    if drawing.kind == DrawingKind::Horizontal {
        let y = layout.price_to_y(drawing.start.price);
        if y < layout.plot.y || y > layout.plot.bottom() {
            return None;
        }
        return Some(DrawingGeometry {
            start_x: layout.plot.x,
            start_y: y,
            end_x: layout.plot.right(),
            end_y: y,
        });
    }
    let (start_x, start_y) = drawing_xy(drawing.start, bars, layout)?;
    let (end_x, end_y) = drawing_xy(drawing.end, bars, layout)?;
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
    let visible = state.visible.max(10).min(all.len());
    let offset = state.offset.min(max_offset(all.len(), visible));
    let end = all.len() - offset;
    let start = end - visible;
    let bars = &all[start..end];
    let layout = layout_for(state, bars, width, height);
    if !layout.plot.contains(x, y) {
        return None;
    }
    state
        .drawings
        .get(&state.selected, state.timeframe)
        .iter()
        .enumerate()
        .rev()
        .find_map(|(index, drawing)| {
            let geometry = drawing_geometry(drawing, bars, &layout)?;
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
