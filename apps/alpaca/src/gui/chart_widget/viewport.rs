//! Wheel zoom, fit, pan momentum, and the shared animation frame loop.

use super::*;
use crate::gui::history;
use crate::gui::motion::{PanMomentum, RangeBlend, SeriesFade, ViewAnim};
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
    let enabled = state.borrow().motion.series_fade;
    if !enabled {
        return;
    }
    *state.borrow().series_fade.borrow_mut() = Some(SeriesFade {
        started: Instant::now(),
    });
    request_frames();
}

/// Begin blending the automatic price range from the last painted range.
pub(crate) fn blend_auto_range(state: &Rc<RefCell<AppState>>) {
    let (enabled, auto, from) = {
        let st = state.borrow();
        (
            st.motion.auto_scale,
            st.auto_scale,
            st.last_auto_range.get(),
        )
    };
    if !enabled || !auto {
        return;
    }
    let Some(from) = from else {
        return;
    };
    let active_blend = state.borrow().range_blend;
    if let Some(blend) = active_blend {
        if blend.progress(std::time::Instant::now()).is_some() {
            return;
        }
        state.borrow_mut().range_blend = None;
    }
    let Some(target) = super::geometry::auto_range_target(&state.borrow()) else {
        return;
    };
    let span = (target.1 - target.0).abs().max(1e-9);
    if ((target.0 - from.0).abs() + (target.1 - from.1).abs()) / span < 0.002 {
        return;
    }
    state.borrow_mut().range_blend = Some(RangeBlend {
        from,
        started: Instant::now(),
    });
    request_frames();
}

/// Cancel a view animation or momentum without touching the target viewport.
pub(crate) fn cancel_motion(state: &mut AppState) {
    state.view_anim = None;
    state.momentum = None;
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

/// Continuous window used for drawing: fractional left edge and width.
///
/// The integer sample below still drives history paging and hit-testing, but
/// the renderer uses this so an easing zoom slides the bars across the plot
/// instead of stepping them a whole slot at a time, which reads as a shudder
/// once the visible window is small enough for a slot to be tens of pixels.
pub(crate) fn window_f64(state: &AppState, len: usize) -> (f64, f64) {
    let (visible, offset) = match state.view_anim {
        Some(anim) => (anim.visible, anim.offset),
        None => (state.visible as f64, state.offset as f64),
    };
    let visible = visible.max(1.0);
    if len == 0 {
        return (0.0, visible);
    }
    let offset = offset.clamp(-(visible - 1.0), (len as f64 - 1.0).max(0.0));
    (len as f64 - offset - visible, visible)
}

/// Bars to draw for the continuous window, with fractional padding.
pub(crate) struct WindowSlice {
    pub start: usize,
    pub data_len: usize,
    pub pad_start: f64,
    pub pad_end: f64,
}

pub(crate) fn window_slice(state: &AppState, len: usize) -> WindowSlice {
    let (first, visible) = window_f64(state, len);
    if len == 0 {
        return WindowSlice {
            start: 0,
            data_len: 0,
            pad_start: 0.0,
            pad_end: visible,
        };
    }
    let start = first.floor().clamp(0.0, len as f64) as usize;
    // The right edge usually falls between two bars, so include the one that
    // is still partly visible and let the plot clip it.
    let end = ((first + visible).ceil() as i64).clamp(0, len as i64) as usize;
    let end = end.max(start);
    WindowSlice {
        start,
        data_len: end - start,
        pad_start: start as f64 - first,
        pad_end: (first + visible) - end as f64,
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
    (rounded, len as i64 - rounded as i64 - start)
}

/// Handle a wheel event over the chart.
pub(crate) fn wheel(
    state: &Rc<RefCell<AppState>>,
    area: &DrawingArea,
    dx: f64,
    dy: f64,
    shift: bool,
    ctrl: bool,
) {
    let delta = scroll_delta(dx, dy, shift);
    if delta.abs() < f64::EPSILON {
        return;
    }
    let width = f64::from(area.width());
    let height = f64::from(area.height());
    let mut st = state.borrow_mut();
    st.momentum = None;
    let key = (st.selected.clone(), st.timeframe);
    let Some(all) = series(&st, &key) else {
        return;
    };
    let len = all.len();
    if len == 0 {
        return;
    }
    let animated = st.motion.zoom;
    let (sampled_visible, sampled_offset) = match st.view_anim {
        Some(anim) => (anim.visible, anim.offset),
        None => (st.visible as f64, st.offset as f64),
    };
    let (base_visible, base_offset) = match st.view_anim {
        Some(anim) => (anim.target_visible, anim.target_offset),
        None => (st.visible as f64, st.offset as f64),
    };
    let factor = scroll_zoom_factor(delta);
    let next_visible_f = zoom_window_f64(base_visible, factor, len);

    // The pointer is measured as a fraction of the plot, not as a bar index in
    // the window currently on screen: while an animation is still catching up
    // those are different windows, and anchoring the target to the lagging one
    // slides the view away from the bar under the pointer.
    let mut fraction = None;
    let mut over_plot = false;
    let mut layout_range = st.price_range;
    if let (Some((x, y)), Some((_, layout))) = (st.hover, chart_view(&st, all, width, height)) {
        let stack = pane_stack_for(&st, width, height);
        let over_chart = layout.plot.contains(x, y)
            || layout.volume.contains(x, y)
            || stack.panes.iter().any(|pane| pane.contains(x, y));
        if over_chart {
            fraction =
                Some(((x - layout.plot.x) / layout.plot.w.max(f64::EPSILON)).clamp(0.0, 1.0));
            over_plot = layout.plot.contains(x, y);
            layout_range = Some((layout.lo, layout.hi));
        }
    }
    // Without a pointer, zoom around the right edge where new bars arrive.
    let fraction = fraction.unwrap_or(1.0);

    let free_zoom = ctrl && !st.auto_scale;
    let range = if free_zoom && over_plot {
        let Some((lo, hi)) = layout_range else {
            return;
        };
        // Scale the range the gesture has accumulated instead of the sampled
        // one: mid-animation the sample lags the target, which made the price
        // axis fall behind the time axis on a burst of notches.
        let base = st.price_range.unwrap_or((lo, hi));
        let scale = next_visible_f / base_visible.max(1.0);
        // The price under the cursor comes from what is actually drawn: the
        // layout can be wider than the manual range when the data needs room.
        let anchor = st
            .hover
            .map(|(_, y)| {
                chart_view(&st, all, width, height)
                    .map(|(_, layout)| {
                        let t = ((y - layout.plot.y) / layout.plot.h.max(1.0)).clamp(0.0, 1.0);
                        price_at_fraction((lo, hi), t, st.log_scale)
                    })
                    .unwrap_or((base.0 + base.1) / 2.0)
            })
            .unwrap_or((base.0 + base.1) / 2.0);
        zoom_price_range(base, anchor, scale, st.log_scale)
    } else {
        st.price_range
    };

    let (target_visible, mut target_offset) =
        zoom_to_anchor_f64(base_visible, base_offset, len, next_visible_f, fraction);
    if factor > 1.0 {
        target_offset = keep_future_padding(target_offset, base_offset);
    }
    // The state keeps integers, but store the same rounded window the last
    // animation frame draws so the chart does not jump when the easing ends.
    let (next_visible, next_offset) = sample_window(len, target_visible, target_offset);
    st.visible = next_visible;
    st.offset = next_offset;
    if free_zoom && range.is_some() {
        st.price_range = range;
    }
    if factor > 1.0 {
        history::request_for_zoom(&mut st, next_visible_f);
    }
    history::request_older(&mut st);

    if animated {
        let sampled_range = st
            .view_anim
            .and_then(|anim| anim.range)
            .or(layout_range)
            .or(st.price_range);
        // Ease onto the same whole-bar window the state keeps: a fractional
        // target would leave the last frame half a slot off and snap when the
        // animation hands over to the state.
        st.view_anim = Some(ViewAnim::new(
            sampled_visible,
            sampled_offset,
            next_visible as f64,
            next_offset as f64,
            sampled_range,
            range.or(st.price_range),
        ));
    } else {
        st.view_anim = None;
    }
    drop(st);
    request_frames();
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
    let current = current.min(len as f64);
    let offset = offset.clamp(-(current - 1.0), (len as f64 - 1.0).max(0.0));
    if !next.is_finite() {
        return (current, offset);
    }
    let next = next.clamp(1.0, len.min(MAX_VISIBLE) as f64);
    if (next - current).abs() < f64::EPSILON {
        return (current, offset);
    }
    let cursor = fraction.clamp(0.0, 1.0) * current;
    let anchor = len as f64 - offset - current + cursor;
    let start = anchor - cursor * next / current;
    let next_offset = (len as f64 - next - start).clamp(-(next - 1.0), (len as f64 - 1.0).max(0.0));
    (next, next_offset)
}

/// Keep a zoom-out from opening more blank space past the newest bar.
///
/// Anchoring at the pointer grows the window on both sides, so at the live edge
/// a deep zoom-out would put the data in the left third and leave the rest
/// empty. Panning into the future is explicit and keeps its padding, but a
/// wheel zoom-out adds none: the right edge stays where the gesture found it.
pub(crate) fn keep_future_padding(next_offset: f64, base_offset: f64) -> f64 {
    next_offset.max(base_offset.min(0.0))
}

/// Fit the loaded series into the window, optionally easing into it.
pub(crate) fn fit(state: &Rc<RefCell<AppState>>) {
    let (animated, sampled_visible, sampled_offset, target) = {
        let mut st = state.borrow_mut();
        let key = (st.selected.clone(), st.timeframe);
        let Some(all) = series(&st, &key) else {
            return;
        };
        if all.is_empty() {
            return;
        }
        let (sampled_visible, sampled_offset) = match st.view_anim {
            Some(anim) => (anim.visible, anim.offset),
            None => (st.visible as f64, st.offset as f64),
        };
        let target = fit_window(all.len());
        st.view_anim = None;
        st.momentum = None;
        st.visible = target;
        st.offset = 0;
        st.price_range = None;
        (st.motion.fit, sampled_visible, sampled_offset, target)
    };
    if animated {
        state.borrow_mut().view_anim = Some(ViewAnim::new(
            sampled_visible,
            sampled_offset,
            target as f64,
            0.0,
            None,
            None,
        ));
    }
    request_frames();
}

/// Continue a released horizontal drag.
pub(crate) fn start_momentum(state: &Rc<RefCell<AppState>>, velocity: f64) {
    let enabled = state.borrow().motion.momentum;
    if !enabled || !velocity.is_finite() || velocity.abs() < 0.08 {
        return;
    }
    let offset = state.borrow().offset as f64;
    state.borrow_mut().momentum = Some(PanMomentum {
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
            if let Some(mut anim) = st.view_anim.take() {
                if anim.step(now) {
                    st.view_anim = Some(anim);
                    active = true;
                }
            }
            if let Some(mut momentum) = st.momentum.take() {
                let moving = momentum.step(now);
                let key = (st.selected.clone(), st.timeframe);
                let len = series(&st, &key).map(|bars| bars.len()).unwrap_or(0);
                let visible = st.visible.max(1).min(len.max(1));
                let raw = momentum.offset.round() as i64;
                let next = clamp_offset(raw, len, visible);
                st.offset = next;
                momentum.offset = next as f64;
                if moving && raw == next {
                    st.momentum = Some(momentum);
                    active = true;
                }
            }
            if let Some(blend) = st.range_blend {
                if blend.progress(now).is_some() {
                    active = true;
                } else {
                    st.range_blend = None;
                }
            }
            let fade_done = st
                .series_fade
                .borrow()
                .as_ref()
                .is_none_or(|fade| fade.progress(now).is_none());
            if fade_done {
                *st.series_fade.borrow_mut() = None;
            } else {
                active = true;
            }
            active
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
