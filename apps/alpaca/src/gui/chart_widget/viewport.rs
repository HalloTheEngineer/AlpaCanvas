//! Wheel zoom, fit, pan momentum, and the shared animation frame loop.

use super::{
    action, area_height, area_width, chart_view, current_price_range, ensure_manual_range,
    fit_window, pan_delta, pan_offset, pane_stack_for, price_axis_contains, price_point_contains,
    scroll_zoom_factor, sync_auto_scale, zoom_delta, zoom_price_range, zoom_window_f64, View,
    WheelAction, WheelModifiers, WheelRegion, MAX_VISIBLE,
};
use crate::gui::chart_series::series;
use crate::gui::AppState;
use alpa_chart::ChartLayout;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::DrawingArea;
use std::cell::RefCell;
use std::rc::Rc;

use crate::gui::chart_offset;
use crate::gui::history;
use crate::gui::motion::{PanMomentum, RangeBlend, RangeZoom, SeriesFade, ViewAnim};
use crate::gui::persist::persist;
use alpa_client::ResolveOptions;
use std::cell::Cell;
use std::time::{Duration, Instant};

thread_local! {
    static CHART: RefCell<Option<(Rc<RefCell<AppState>>, DrawingArea)>> = const { RefCell::new(None) };
    static FRAMES: Cell<bool> = const { Cell::new(false) };
}

/// Remember the chart surface so data updates can start an animation without
/// threading the widget through every caller.
pub(crate) fn register(state: &Rc<RefCell<AppState>>, area: &DrawingArea) {
    CHART.with(|slot| {
        *slot.borrow_mut() = Some((state.clone(), area.clone()));
    });
}

/// Queue the registered chart directly, including when no animation is running.
pub(crate) fn queue_chart_redraw() {
    let chart = CHART.with(|slot| slot.borrow().clone());
    if let Some((_, area)) = chart {
        area.queue_draw();
    }
}

/// Start the shared 60 Hz frame loop if one is not already running.
pub(crate) fn request_frames() {
    if FRAMES.get() {
        return;
    }
    let chart = CHART.with(|slot| slot.borrow().clone());
    if let Some((state, area)) = chart {
        run_frames(state, area);
    }
}

/// Fade the chart content in after a symbol or timeframe change.
pub(crate) fn start_series_fade(state: &Rc<RefCell<AppState>>) {
    let enabled = state.borrow().settings.motion.series_fade;
    if !enabled {
        return;
    }
    *state.borrow().chart_prefs.series_fade.borrow_mut() = Some(SeriesFade {
        started: Instant::now(),
    });
    request_frames();
}

/// Begin blending the automatic price range from the last painted range.
pub(crate) fn blend_auto_range(state: &Rc<RefCell<AppState>>) {
    let (enabled, auto, from) = {
        let st = state.borrow();
        (
            st.settings.motion.auto_scale,
            st.chart_prefs.auto_scale,
            st.chart_prefs.last_auto_range.get(),
        )
    };
    if !enabled || !auto {
        return;
    }
    let Some(from) = from else {
        return;
    };
    let active_blend = state.borrow().chart_prefs.range_blend;
    if let Some(blend) = active_blend {
        if blend.progress(std::time::Instant::now()).is_some() {
            return;
        }
        state.borrow_mut().chart_prefs.range_blend = None;
    }
    let Some(target) = super::geometry::price_range_target(&state.borrow()) else {
        return;
    };
    let span = (target.1 - target.0).abs().max(1e-9);
    if ((target.0 - from.0).abs() + (target.1 - from.1).abs()) / span < 0.002 {
        return;
    }
    state.borrow_mut().chart_prefs.range_blend = Some(RangeBlend {
        from,
        started: Instant::now(),
    });
    request_frames();
}

/// Cancel a view animation or momentum without touching the target viewport.
pub(crate) fn cancel_motion(state: &mut AppState) {
    state.viewport.view_anim = None;
    state.chart_prefs.momentum = None;
}

/// Change the global latest-bar offset without losing the relative view.
pub(crate) fn set_candle_offset(state: &mut AppState, value: i64) -> bool {
    let changed = chart_offset::set(state, value);
    if changed {
        cancel_motion(state);
    }
    changed
}

/// Resolve the visible window, including blank padding around the data.
///
/// `offset` counts back from the newest bar. A negative value shows blank
/// space after the newest bar; a value past `len - visible` shows blank space
/// before the oldest. Horizontal panning has no artificial offset barrier.
pub(crate) fn view_slice(len: usize, visible: usize, offset: i64) -> View {
    let visible = visible.max(1);
    let raw_first = len as i128 - offset as i128 - visible as i128;
    let raw_end = raw_first + visible as i128;
    let len = len as i128;
    let data_start = raw_first.clamp(0, len) as usize;
    let data_end = raw_end.clamp(0, len) as usize;
    let data_len = data_end.saturating_sub(data_start);
    // Clamp each blank side to the window width. Besides handling ordinary
    // partial views, this keeps the invariant pad_start + data_len + pad_end
    // == visible for fully blank and empty-series windows.
    let pad_start = (-raw_first).clamp(0, visible as i128) as usize;
    let pad_end = (raw_end - len).clamp(0, visible as i128) as usize;
    View {
        start: data_start,
        data_len,
        pad_start,
        pad_end,
        visible,
        first: raw_first.clamp(i64::MIN as i128, i64::MAX as i128) as i64,
    }
}

/// Continuous window used for drawing: fractional left edge and width.
///
/// The integer sample below still drives history paging and hit-testing, but
/// the renderer uses this so an easing zoom slides the bars across the plot
/// instead of stepping them a whole slot at a time, which reads as a shudder
/// once the visible window is small enough for a slot to be tens of pixels.
pub(crate) fn window_f64(state: &AppState, len: usize) -> (f64, f64) {
    let (visible, offset) = match state.viewport.view_anim {
        Some(anim) => (anim.visible, anim.offset),
        None => (state.viewport.visible as f64, state.viewport.offset as f64),
    };
    let visible = visible.clamp(1.0, MAX_VISIBLE as f64);
    if len == 0 {
        return (0.0, visible);
    }
    (len as f64 - offset - visible, visible)
}

/// Bars to draw for the continuous window, with fractional padding.
pub(crate) struct WindowSlice {
    pub start: usize,
    pub data_len: usize,
    pub pad_start: f64,
    pub pad_end: f64,
    /// Continuous index of the left edge in the full series.
    pub first: f64,
}

pub(crate) fn window_slice(state: &AppState, len: usize) -> WindowSlice {
    let (first, visible) = window_f64(state, len);
    window_slice_f64(len, first, visible)
}

pub(crate) fn window_slice_f64(len: usize, first: f64, visible: f64) -> WindowSlice {
    if len == 0 {
        return WindowSlice {
            start: 0,
            data_len: 0,
            pad_start: 0.0,
            pad_end: visible,
            first: 0.0,
        };
    }
    let start = first.floor().clamp(0.0, len as f64) as usize;
    // The right edge usually falls between two bars, so include the one that
    // is still partly visible and let the plot clip it.
    let end = ((first + visible).ceil() as i64).clamp(0, len as i64) as usize;
    let data_len = end.saturating_sub(start);
    if data_len == 0 {
        return WindowSlice {
            start,
            data_len,
            pad_start: (-first).clamp(0.0, visible),
            pad_end: (first + visible - len as f64).clamp(0.0, visible),
            first,
        };
    }
    WindowSlice {
        start,
        data_len,
        pad_start: start as f64 - first,
        pad_end: (first + visible) - end as f64,
        first,
    }
}

/// Round an animated window for drawing.
///
/// The plotted left edge is `len - offset - visible`. Rounding `visible` and
/// `offset` on their own lets that edge step back and forth by a bar while an
/// animation runs, which reads as a horizontal shudder. One rounding decision
/// on the visible count plus a single rounded left edge keep the sample
/// monotone, so the content only moves the way the animation moves it.
pub(crate) fn sample_window(len: usize, visible: f64, offset: f64) -> (usize, i64) {
    let rounded = visible.round().max(1.0) as usize;
    if len == 0 {
        return (rounded, offset.round() as i64);
    }
    let start = (len as f64 - offset - visible).round() as i64;
    let next_offset = (len as i128 - rounded as i128 - start as i128)
        .clamp(i64::MIN as i128, i64::MAX as i128) as i64;
    (rounded, next_offset)
}

fn wheel_region(
    layout: &ChartLayout,
    stack: &alpa_chart::PaneStack,
    x: f64,
    y: f64,
) -> WheelRegion {
    if price_point_contains(layout, x, y) {
        return WheelRegion::Plot;
    }
    if price_axis_contains(layout, x, y) {
        return WheelRegion::PriceAxis;
    }
    if layout.volume.contains(x, y) || stack.panes.iter().any(|pane| pane.contains(x, y)) {
        return WheelRegion::OtherChart;
    }
    WheelRegion::Outside
}

/// Hand a wheel gesture a manual range when Auto would otherwise ignore its
/// Y-axis intent. The caller synchronizes and persists after releasing the
/// state borrow.
fn handoff_manual(st: &mut AppState, range: (f64, f64)) -> bool {
    if !st.chart_prefs.auto_scale {
        return false;
    }
    st.chart_prefs.auto_scale = false;
    st.viewport.price_range = Some(range);
    st.chart_prefs.range_blend = None;
    true
}

fn finish_wheel(state: &Rc<RefCell<AppState>>, options: &ResolveOptions, auto_changed: bool) {
    if auto_changed {
        sync_auto_scale(false);
        persist(options, state);
    }
    request_frames();
}

/// Handle a wheel event over the chart.
pub(crate) fn wheel(
    state: &Rc<RefCell<AppState>>,
    area: &DrawingArea,
    options: &ResolveOptions,
    dx: f64,
    dy: f64,
    modifiers: WheelModifiers,
) {
    let width = area_width(area);
    let height = area_height(area);
    let mut st = state.borrow_mut();
    st.chart_prefs.momentum = None;
    let key = (st.selection.symbol.clone(), st.selection.timeframe);
    let Some(all) = series(&st, &key) else {
        return;
    };
    let len = all.len();
    if len == 0 {
        return;
    }
    let animated = st.settings.motion.zoom;
    let (sampled_visible, sampled_offset) = match st.viewport.view_anim {
        Some(anim) => (anim.visible, anim.offset),
        None => (st.viewport.visible as f64, st.viewport.offset as f64),
    };
    let (base_visible, base_offset) = match st.viewport.view_anim {
        Some(anim) => (anim.target_visible, anim.target_offset),
        None => (st.viewport.visible as f64, st.viewport.offset as f64),
    };
    // The pointer is measured as a fraction of the plot, not as a bar index in
    // the window currently on screen: while an animation is still catching up
    // those are different windows, and anchoring the target to the lagging one
    // slides the view away from the bar under the pointer.
    let layout = chart_view(&st, all, width, height).map(|(_, layout)| layout);
    let stack = pane_stack_for(&st, width, height);
    let mut region = WheelRegion::Outside;
    let mut fraction = None;
    let mut pointer_y = None;
    if let (Some((x, y)), Some(layout)) = (st.viewport.hover, layout.as_ref()) {
        region = wheel_region(layout, &stack, x, y);
        if region != WheelRegion::Outside {
            fraction =
                Some(((x - layout.plot.x) / layout.plot.w.max(f64::EPSILON)).clamp(0.0, 1.0));
        }
        if matches!(region, WheelRegion::Plot | WheelRegion::PriceAxis) {
            pointer_y = Some(y);
        }
    }
    let layout_range = if region == WheelRegion::Outside {
        st.viewport.price_range
    } else {
        layout
            .as_ref()
            .map(|layout| (layout.lo, layout.hi))
            .or(st.viewport.price_range)
    };
    let action = action(modifiers, region);
    let delta = match action {
        WheelAction::PanX => pan_delta(dx, dy),
        _ => zoom_delta(dx, dy, modifiers.shift),
    };
    if delta.abs() < f64::EPSILON {
        return;
    }
    let factor = scroll_zoom_factor(delta);
    let next_visible_f = zoom_window_f64(base_visible, factor, len);

    // Without a pointer, zoom around the right edge where new bars arrive.
    let fraction = fraction.unwrap_or(1.0);

    let mut auto_changed = false;
    if action == WheelAction::ZoomXy {
        if let Some(range) = layout_range {
            auto_changed = handoff_manual(&mut st, range);
        }
    }
    let free_zoom = action == WheelAction::ZoomXy && !st.chart_prefs.auto_scale;

    if action == WheelAction::PanX {
        let target_offset = pan_offset(base_visible, base_offset, len, delta);
        let (next_visible, next_offset) = sample_window(len, base_visible, target_offset);
        st.viewport.visible = next_visible;
        st.viewport.offset = next_offset;
        history::request_older(&mut st);
        if animated {
            let sampled_range = st
                .viewport
                .view_anim
                .and_then(|anim| anim.range)
                .or(layout_range)
                .or(st.viewport.price_range);
            st.viewport.view_anim = Some(ViewAnim::new(
                sampled_visible,
                sampled_offset,
                next_visible as f64,
                next_offset as f64,
                sampled_range,
                st.viewport.price_range,
            ));
        } else {
            st.viewport.view_anim = None;
        }
        drop(st);
        blend_auto_range(state);
        request_frames();
        return;
    }

    if action == WheelAction::ZoomY {
        let Some((lo, hi)) = layout_range else {
            drop(st);
            return;
        };
        // Keep the currently painted range as the animation's starting point,
        // but accumulate repeated wheel events from the target range.
        let sampled_range = st
            .viewport
            .view_anim
            .and_then(|anim| anim.range)
            .or(layout_range)
            .or(st.viewport.price_range);
        let base = st
            .viewport
            .view_anim
            .and_then(|anim| anim.target_range)
            .or(st.viewport.price_range)
            .unwrap_or((lo, hi));
        let anchor = pointer_y
            .map(|y| {
                let t = layout
                    .as_ref()
                    .map(|layout| (y - layout.plot.y) / layout.plot.h.max(1.0))
                    .unwrap_or(0.5)
                    .clamp(0.0, 1.0);
                price_at_fraction((lo, hi), t, st.chart_prefs.log_scale)
            })
            .unwrap_or((base.0 + base.1) / 2.0);
        if let Some(next) = zoom_price_range(base, anchor, factor, st.chart_prefs.log_scale) {
            auto_changed = handoff_manual(&mut st, (lo, hi));
            st.viewport.price_range = Some(next);
            if animated {
                // Y-only zoom eases the range while preserving the current X
                // target. This also continues any in-flight X animation.
                let mut anim = ViewAnim::new(
                    sampled_visible,
                    sampled_offset,
                    base_visible,
                    base_offset,
                    sampled_range,
                    Some(next),
                );
                anim.log_range = st.chart_prefs.log_scale;
                st.viewport.view_anim = Some(anim);
            } else if let Some(anim) = st.viewport.view_anim.as_mut() {
                anim.range = Some(next);
                anim.target_range = Some(next);
                anim.range_zoom = None;
            }
        }
        drop(st);
        finish_wheel(state, options, auto_changed);
        return;
    }

    let mut range_zoom = None;
    let range = if free_zoom {
        let Some((lo, hi)) = layout_range else {
            return;
        };
        // Scale the range the gesture has accumulated instead of the sampled
        // one: mid-animation the sample lags the target, which made the price
        // axis fall behind the time axis on a burst of notches.
        let base = st.viewport.price_range.unwrap_or((lo, hi));
        let scale = next_visible_f / base_visible.max(1.0);
        // The price under the cursor comes from what is actually drawn,
        // including the current frame of an in-flight range animation.
        let anchor = pointer_y
            .map(|y| {
                let t = layout
                    .as_ref()
                    .map(|layout| (y - layout.plot.y) / layout.plot.h.max(1.0))
                    .unwrap_or(0.5)
                    .clamp(0.0, 1.0);
                price_at_fraction((lo, hi), t, st.chart_prefs.log_scale)
            })
            .unwrap_or((base.0 + base.1) / 2.0);
        let next = zoom_price_range(base, anchor, scale, st.chart_prefs.log_scale);
        if next.is_some() {
            range_zoom = Some(RangeZoom {
                base,
                anchor,
                base_visible,
                log: st.chart_prefs.log_scale,
            });
        }
        next
    } else {
        st.viewport.price_range
    };

    let (target_visible, target_offset) =
        zoom_to_anchor_f64(base_visible, base_offset, len, next_visible_f, fraction);
    // The state keeps integers, but store the same rounded window the last
    // animation frame draws so the chart does not jump when the easing ends.
    let (next_visible, next_offset) = sample_window(len, target_visible, target_offset);
    st.viewport.visible = next_visible;
    st.viewport.offset = next_offset;
    if free_zoom && range.is_some() {
        st.viewport.price_range = range;
    }
    if factor > 1.0 {
        history::request_for_zoom(&mut st, next_visible_f);
    }
    history::request_older(&mut st);

    if animated {
        let sampled_range = st
            .viewport
            .view_anim
            .and_then(|anim| anim.range)
            .or(layout_range)
            .or(st.viewport.price_range);
        // Ease onto the same whole-bar window the state keeps: a fractional
        // target would leave the last frame half a slot off and snap when the
        // animation hands over to the state.
        let mut anim = ViewAnim::new(
            sampled_visible,
            sampled_offset,
            next_visible as f64,
            next_offset as f64,
            sampled_range,
            range.or(st.viewport.price_range),
        );
        anim.range_zoom = range_zoom;
        st.viewport.view_anim = Some(anim);
    } else {
        st.viewport.view_anim = None;
    }
    drop(st);
    finish_wheel(state, options, auto_changed);
}

/// Price at a screen height for a given range.
///
/// The zoom gesture converts the pointer's y with the range it scales, so the
/// price under the cursor stays put even while the drawn frame lags behind.
pub(crate) fn price_at_fraction(range: (f64, f64), t: f64, log: bool) -> f64 {
    let t = t.clamp(0.0, 1.0);
    if log && range.0 > 0.0 && range.1 > range.0 {
        (range.1.ln() - t * (range.1.ln() - range.0.ln())).exp()
    } else {
        range.1 - t * (range.1 - range.0)
    }
}

/// Zoom to a fractional window while keeping the bar under the pointer fixed.
///
/// `fraction` is the pointer position across the plot: 0 at the left edge, 1
/// at the right. It is applied to the target window, since the pointer's bar
/// is defined there even when the frame on screen still lags behind. The new
/// window stays fractional so consecutive wheel notches add up without a
/// rounding loss on every event.
pub(crate) fn zoom_to_anchor_f64(
    current: f64,
    offset: f64,
    len: usize,
    next: f64,
    fraction: f64,
) -> (f64, f64) {
    if len == 0 || !current.is_finite() || current < 1.0 {
        return (current, offset);
    }
    let current = current.min(MAX_VISIBLE as f64);
    if !next.is_finite() {
        return (current, offset);
    }
    let next = next.clamp(1.0, MAX_VISIBLE as f64);
    if (next - current).abs() < f64::EPSILON {
        return (current, offset);
    }
    let cursor = fraction.clamp(0.0, 1.0) * current;
    let anchor = len as f64 - offset - current + cursor;
    let start = anchor - cursor * next / current;
    let next_offset = len as f64 - next - start;
    (next, next_offset)
}

/// Fit the loaded series into the window, optionally easing into it.
pub(crate) fn fit(state: &Rc<RefCell<AppState>>) {
    let (
        animated,
        sampled_visible,
        sampled_offset,
        sampled_range,
        target,
        target_offset,
        target_range,
    ) = {
        let mut st = state.borrow_mut();
        let key = (st.selection.symbol.clone(), st.selection.timeframe);
        let Some(all) = series(&st, &key) else {
            return;
        };
        if all.is_empty() {
            return;
        }
        let sampled_range = current_price_range(&st);
        let (sampled_visible, sampled_offset) = match st.viewport.view_anim {
            Some(anim) => (anim.visible, anim.offset),
            None => (st.viewport.visible as f64, st.viewport.offset as f64),
        };
        let target_offset = chart_offset::latest(st.chart_prefs.candle_offset);
        let target = fit_window(chart_offset::fit_len(
            all.len(),
            st.chart_prefs.candle_offset,
        ));
        st.viewport.view_anim = None;
        st.chart_prefs.momentum = None;
        st.viewport.visible = target;
        st.viewport.offset = target_offset;
        st.viewport.price_range = None;
        // Auto fits continuously. Manual mode captures this fit once and then
        // keeps the resulting range exact during later zoom and pan gestures.
        ensure_manual_range(&mut st);
        let target_range = st.viewport.price_range;
        (
            st.settings.motion.fit,
            sampled_visible,
            sampled_offset,
            sampled_range,
            target,
            target_offset,
            target_range,
        )
    };
    if animated {
        state.borrow_mut().viewport.view_anim = Some(ViewAnim::new(
            sampled_visible,
            sampled_offset,
            target as f64,
            target_offset as f64,
            sampled_range,
            target_range,
        ));
    }
    request_frames();
}

/// Continue a released horizontal drag.
pub(crate) fn start_momentum(state: &Rc<RefCell<AppState>>, velocity: f64) {
    let enabled = state.borrow().settings.motion.momentum;
    if !enabled || !velocity.is_finite() || velocity.abs() < 0.08 {
        return;
    }
    let offset = state.borrow().viewport.offset as f64;
    state.borrow_mut().chart_prefs.momentum = Some(PanMomentum {
        offset,
        velocity,
        last: Instant::now(),
    });
    request_frames();
}

fn run_frames(state: Rc<RefCell<AppState>>, area: DrawingArea) {
    FRAMES.set(true);
    glib::timeout_add_local(Duration::from_millis(16), move || {
        let active = {
            let mut st = state.borrow_mut();
            let now = Instant::now();
            let mut active = false;
            if let Some(mut anim) = st.viewport.view_anim.take() {
                if anim.step(now) {
                    st.viewport.view_anim = Some(anim);
                    active = true;
                }
            }
            if let Some(mut momentum) = st.chart_prefs.momentum.take() {
                let moving = momentum.step(now);
                let next = momentum.offset.round() as i64;
                st.viewport.offset = next;
                momentum.offset = next as f64;
                history::request_older(&mut st);
                if moving {
                    st.chart_prefs.momentum = Some(momentum);
                    active = true;
                }
            }
            if let Some(blend) = st.chart_prefs.range_blend {
                if blend.progress(now).is_some() {
                    active = true;
                } else {
                    st.chart_prefs.range_blend = None;
                }
            }
            let fade_done = st
                .chart_prefs
                .series_fade
                .borrow()
                .as_ref()
                .is_none_or(|fade| fade.progress(now).is_none());
            if fade_done {
                *st.chart_prefs.series_fade.borrow_mut() = None;
            } else {
                active = true;
            }
            let key = (st.selection.symbol.clone(), st.selection.timeframe);
            let history_loading = st.series.history.get(&key).is_some_and(|load| load.loading);
            active || history_loading
        };
        area.queue_draw();
        if active {
            glib::ControlFlow::Continue
        } else {
            FRAMES.set(false);
            glib::ControlFlow::Break
        }
    });
}
