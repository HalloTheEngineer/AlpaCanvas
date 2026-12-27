//! Cairo candlestick renderer and pointer interaction.

mod auto_scale;
mod candles;
mod crosshair;
mod events;
mod feedback;
mod geometry;
mod gestures;
mod indicator_cache;
mod indicator_render;
mod overlay_input;
mod overlays;
mod plot_paint;
mod price_series;
mod render;
mod script_objects;
mod slots;
mod viewport;
mod volume_profile;

use crate::gui::chart_series::series;
use crate::gui::history;
use crate::gui::persist::persist;
pub(crate) use auto_scale::*;
pub(crate) use candles::*;
pub(crate) use feedback::*;
pub(crate) use geometry::*;
pub(crate) use gestures::*;
pub(crate) use indicator_cache::with_outputs;
pub(crate) use indicator_render::{
    draw_backgrounds, draw_indicator_series, overlay_legend_height, Canvas, SeriesView,
};
pub(crate) use overlays::*;
pub(crate) use plot_paint::*;
pub(crate) use price_series::draw_close_series;
pub(crate) use render::*;
pub(crate) use viewport::{
    blend_auto_range, cancel_motion, fit, queue_chart_redraw, request_frames, set_candle_offset,
    start_momentum, start_series_fade, view_slice,
};

use super::drawings::{
    self, drawing_handles, fibonacci_y, hit_test, level_price, DragHandle, Drawing, DrawingDraft,
    DrawingDrag, DrawingGeometry, DrawingKind, DrawingPoint, DrawingStyle, DrawingTool,
};
use super::{ui_scale, AppState, MeasureState};
use crate::gui::theme;
use alpa_chart::{
    format_measure_duration, format_price, format_volume, money, percent, signed_money,
    summarize_measure, ChartLayout, MeasurePoint, MeasureSummary, Rect,
};
use alpa_client::ResolveOptions;
use alpa_domain::{Bar, OrderType, Timeframe};
use alpa_theme::Token;
use gtk4::cairo;
use gtk4::prelude::*;
use gtk4::{glib, pango, DrawingArea};
use std::cell::RefCell;
use std::rc::Rc;

pub(crate) fn bg() -> (f64, f64, f64) {
    theme::rgb(Token::ChartBg)
}

#[derive(Clone, Copy)]
pub(crate) struct AxisDrag {
    lo: f64,
    hi: f64,
    anchor: f64,
}

pub(crate) fn panel() -> (f64, f64, f64) {
    theme::rgb(Token::ChartPane)
}
pub(crate) fn grid() -> (f64, f64, f64) {
    theme::rgb(Token::ChartGrid)
}
pub(crate) fn text() -> (f64, f64, f64) {
    theme::rgb(Token::Text)
}
pub(crate) fn dim() -> (f64, f64, f64) {
    theme::rgb(Token::Muted)
}
pub(crate) fn up() -> (f64, f64, f64) {
    theme::rgb(Token::Up)
}
pub(crate) fn down() -> (f64, f64, f64) {
    theme::rgb(Token::Down)
}
pub(crate) fn cross() -> (f64, f64, f64) {
    theme::rgb(Token::Crosshair)
}
pub(crate) const MIN_VISIBLE: usize = 20;
pub(crate) const MAX_VISIBLE: usize = 2_000;

pub(crate) fn draw_horizontal() -> (f64, f64, f64) {
    theme::rgb(Token::DrawingHorizontal)
}
pub(crate) fn draw_trend() -> (f64, f64, f64) {
    theme::rgb(Token::DrawingTrend)
}
pub(crate) fn draw_rectangle() -> (f64, f64, f64) {
    theme::rgb(Token::DrawingRectangle)
}
pub(crate) fn draw_fibonacci() -> (f64, f64, f64) {
    theme::rgb(Token::DrawingFibonacci)
}
pub(crate) fn draw_selected() -> (f64, f64, f64) {
    theme::rgb(Token::DrawingSelected)
}
pub(crate) const DRAW_TOLERANCE: f64 = 6.0;

fn area_width(area: &DrawingArea) -> f64 {
    ui_scale::logical_widget(area, theme::ui_factor()).0
}

fn area_height(area: &DrawingArea) -> f64 {
    ui_scale::logical_widget(area, theme::ui_factor()).1
}

fn pointer(x: f64, y: f64) -> (f64, f64) {
    ui_scale::logical_point(x, y, theme::ui_factor())
}

fn delta(x: f64, y: f64) -> (f64, f64) {
    pointer(x, y)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Align {
    Left,
    Center,
    Right,
}

pub(crate) struct Painter {
    context: pango::Context,
}

impl Painter {
    fn new(area: &DrawingArea) -> Self {
        Self {
            context: area.create_pango_context(),
        }
    }

    fn layout(&self, text: &str, size: i32) -> pango::Layout {
        let layout = pango::Layout::new(&self.context);
        let mut font = pango::FontDescription::from_string(super::fonts::numeric_family());
        let size = f64::from(size) * theme::text_factor();
        font.set_absolute_size(size * f64::from(pango::SCALE));
        layout.set_font_description(Some(&font));
        let attrs = pango::AttrList::new();
        attrs.insert(pango::AttrFontFeatures::new("tnum"));
        layout.set_attributes(Some(&attrs));
        layout.set_text(text);
        layout
    }

    fn measure(&self, text: &str, size: i32) -> (i32, i32) {
        self.layout(text, size).pixel_size()
    }

    #[allow(clippy::too_many_arguments)]
    fn text(
        &self,
        cr: &cairo::Context,
        x: f64,
        y: f64,
        text: &str,
        color: (f64, f64, f64),
        size: i32,
        align: Align,
    ) {
        let layout = self.layout(text, size);
        let (width, height) = layout.pixel_size();
        let px = match align {
            Align::Left => x,
            Align::Center => x - f64::from(width) / 2.0,
            Align::Right => x - f64::from(width),
        };
        cr.move_to(px, y - f64::from(height) / 2.0);
        set_color(cr, color);
        pangocairo::functions::show_layout(cr, &layout);
    }
}

/// Pointer shape for the current chart region and mode.
fn chart_cursor(state: &AppState, width: f64, height: f64, x: f64, y: f64) -> &'static str {
    if state.drawing_tool != DrawingTool::Cursor || state.measure.is_some() {
        return "crosshair";
    }
    if reset_view_hit(state, width, height, x, y) {
        return "pointer";
    }
    let key = (state.selected.clone(), state.timeframe);
    let Some(all) = series(state, &key) else {
        return "default";
    };
    if all.is_empty() {
        return "default";
    }
    let Some((_, layout)) = chart_view(state, all, width, height) else {
        return "default";
    };
    if price_axis_contains(&layout, x, y) {
        return "ns-resize";
    }
    let stack = pane_stack_for(state, width, height);
    let over_chart = layout.plot.contains(x, y)
        || layout.volume.contains(x, y)
        || stack.panes.iter().any(|pane| pane.contains(x, y));
    if !over_chart {
        return "default";
    }
    if drawing_grab_at(state, width, height, x, y).is_some() {
        return "move";
    }
    // Keep the crosshair in both Auto and manual price modes; dragging still
    // pans, but the pointer should read as a chart crosshair.
    "crosshair"
}

pub fn build(state: Rc<RefCell<AppState>>, options: ResolveOptions) -> DrawingArea {
    let area = DrawingArea::new();
    viewport::register(&state, &area);
    area.set_hexpand(true);
    area.set_vexpand(true);
    crate::gui::ui_scale::height_request(&area, 240);
    area.set_focusable(true);
    area.add_css_class("chart-canvas");

    {
        let state = state.clone();
        let area_for_draw = area.clone();
        area.set_draw_func(move |_widget, cr, width, height| {
            {
                let mut state = state.borrow_mut();
                ensure_manual_range(&mut state);
            }
            let state = state.borrow();
            cr.save().ok();
            let (width, height) = ui_scale::begin(cr, width, height, theme::ui_factor());
            draw(&area_for_draw, cr, width, height, &state);
            cr.restore().ok();
        });
    }

    {
        let motion = gtk4::EventControllerMotion::new();
        let state_motion = state.clone();
        let area_motion = area.clone();
        motion.connect_motion(move |_, x, y| {
            let (x, y) = pointer(x, y);
            let mut state = state_motion.borrow_mut();
            state.hover = Some((x, y));
            let cursor = chart_cursor(
                &state,
                area_width(&area_motion),
                area_height(&area_motion),
                x,
                y,
            );
            drop(state);
            area_motion.set_cursor_from_name(Some(cursor));
            area_motion.queue_draw();
        });
        let state_leave = state.clone();
        let area_leave = area.clone();
        motion.connect_leave(move |_| {
            state_leave.borrow_mut().hover = None;
            area_leave.set_cursor_from_name(Some("default"));
            area_leave.queue_draw();
        });
        area.add_controller(motion);
    }

    {
        let state = state.clone();
        let area_scroll = area.clone();
        let options_scroll = options.clone();
        let scroll = gtk4::EventControllerScroll::new(
            gtk4::EventControllerScrollFlags::VERTICAL
                | gtk4::EventControllerScrollFlags::HORIZONTAL,
        );
        scroll.connect_scroll(move |controller, dx, dy| {
            let position = controller
                .current_event()
                .and_then(|event| event.position());
            if let Some((x, y)) = position {
                state.borrow_mut().hover = Some(pointer(x, y));
            }
            let modifiers = controller.current_event_state();
            let wheel_modifiers = WheelModifiers {
                shift: modifiers.contains(gtk4::gdk::ModifierType::SHIFT_MASK),
                uniform: modifiers.contains(gtk4::gdk::ModifierType::CONTROL_MASK)
                    || modifiers.contains(gtk4::gdk::ModifierType::META_MASK)
                    || modifiers.contains(gtk4::gdk::ModifierType::SUPER_MASK),
                alternate: modifiers.contains(gtk4::gdk::ModifierType::ALT_MASK),
            };
            viewport::wheel(
                &state,
                &area_scroll,
                &options_scroll,
                dx,
                dy,
                wheel_modifiers,
            );
            glib::Propagation::Proceed
        });
        area.add_controller(scroll);
    }

    {
        let state = state.clone();
        let area_drag = area.clone();
        let options_drag = options.clone();
        let origin = Rc::new(std::cell::Cell::new((
            1.0_f64,
            0_i64,
            None::<(f64, f64)>,
            1.0_f64,
        )));
        let axis_drag = Rc::new(std::cell::Cell::new(None::<AxisDrag>));
        let drag_sample = Rc::new(std::cell::Cell::new((0.0_f64, std::time::Instant::now())));
        let pan_velocity = Rc::new(std::cell::Cell::new(0.0_f64));
        let drag = gtk4::GestureDrag::new();
        let drag_sample_begin = drag_sample.clone();
        let pan_velocity_begin = pan_velocity.clone();
        let origin_begin = origin.clone();
        let axis_begin = axis_drag.clone();
        let state_begin = state.clone();
        let area_begin = area_drag.clone();
        drag.connect_drag_begin(move |gesture, x, y| {
            let (x, y) = pointer(x, y);
            let mut state = state_begin.borrow_mut();
            if state.drawing_tool == DrawingTool::Cursor
                && state.measure.is_none()
                && reset_view_hit(
                    &state,
                    area_width(&area_begin),
                    area_height(&area_begin),
                    x,
                    y,
                )
            {
                gesture.set_state(gtk4::EventSequenceState::Claimed);
                drop(state);
                fit(&state_begin);
                area_begin.queue_draw();
                return;
            }
            cancel_motion(&mut state);
            let symbol = state.selected.clone();
            let timeframe = state.timeframe;
            if state.drawing_tool == DrawingTool::Cursor && state.measure.is_none() {
                if let Some((index, handle)) = drawing_grab_at(
                    &state,
                    area_width(&area_begin),
                    area_height(&area_begin),
                    x,
                    y,
                ) {
                    tracing::debug!(index, ?handle, "drawing drag start");
                    area_begin.set_cursor_from_name(Some("grabbing"));
                    let before = state.drawings.get(&symbol, timeframe).to_vec();
                    state.selected_drawing = Some(index);
                    state.drawing_drag = Some(DrawingDrag {
                        start_x: x,
                        start_y: y,
                        before,
                        index,
                        handle,
                    });
                    drop(state);
                    area_begin.queue_draw();
                    return;
                }
            }
            let mut start_range = None;
            let mut plot_height = 1.0;
            let mut slot = 1.0;
            let key = (state.selected.clone(), state.timeframe);
            if let Some(all) = series(&state, &key) {
                if let Some((_, layout)) = chart_view(
                    &state,
                    all,
                    area_width(&area_begin),
                    area_height(&area_begin),
                ) {
                    slot = layout.slot.max(1.0);
                    plot_height = layout.plot.h;
                    // Capture the effective range even in Auto so a vertical
                    // drag can hand off to a manual range.
                    start_range = Some((layout.lo, layout.hi));
                    if !state.auto_scale && price_axis_contains(&layout, x, y) {
                        axis_begin.set(Some(AxisDrag {
                            lo: layout.lo,
                            hi: layout.hi,
                            anchor: layout.y_to_price(y).clamp(layout.lo, layout.hi),
                        }));
                        area_begin.set_cursor_from_name(Some("ns-resize"));
                        drop(state);
                        area_begin.queue_draw();
                        return;
                    }
                }
            }
            area_begin.set_cursor_from_name(Some("grabbing"));
            pan_velocity_begin.set(0.0);
            drag_sample_begin.set((0.0, std::time::Instant::now()));
            origin_begin.set((slot, state.offset, start_range, plot_height));
        });
        let state_update = state.clone();
        let area_update = area_drag.clone();
        let axis_update = axis_drag.clone();
        let drag_sample_update = drag_sample.clone();
        let pan_velocity_update = pan_velocity.clone();
        drag.connect_drag_update(move |_, dx, dy| {
            let (dx, dy) = delta(dx, dy);
            let mut state = state_update.borrow_mut();
            let symbol = state.selected.clone();
            let timeframe = state.timeframe;
            if let Some(active) = axis_update.get() {
                let key = (symbol, timeframe);
                if let Some(all) = series(&state, &key) {
                    if let Some((_, layout)) = chart_view(
                        &state,
                        all,
                        area_width(&area_update),
                        area_height(&area_update),
                    ) {
                        if let Some(range) =
                            axis_scale_range(active, dy, layout.plot.h.max(1.0), state.log_scale)
                        {
                            state.price_range = Some(range);
                            state.range_blend = None;
                        }
                    }
                }
                drop(state);
                area_update.queue_draw();
                return;
            }
            if let Some(active) = state.drawing_drag.clone() {
                if dx.abs() < 0.5 && dy.abs() < 0.5 {
                    return;
                }
                let key = (symbol.clone(), timeframe);
                let moved = {
                    let Some(all) = series(&state, &key) else {
                        return;
                    };
                    let Some((_, layout)) = chart_view(
                        &state,
                        all,
                        area_width(&area_update),
                        area_height(&area_update),
                    ) else {
                        return;
                    };
                    let Some(original) = active.before.get(active.index).cloned() else {
                        return;
                    };
                    let pointer_x = (active.start_x + dx).clamp(layout.plot.x, layout.plot.right());
                    let draw_bottom = drawing_bounds(&layout).bottom();
                    let pointer_y = (active.start_y + dy).clamp(layout.plot.y, draw_bottom);
                    let pointer_price = layout.y_to_price_extended(pointer_y);
                    let lo = layout.lo;
                    let hi = layout.hi;
                    let floor = layout.y_to_price_extended(draw_bottom).min(lo);
                    let mut drawing = original.clone();
                    match active.handle {
                        DragHandle::Body => {
                            let mut price_delta = pointer_price
                                - layout.y_to_price(
                                    active.start_y.clamp(layout.plot.y, layout.plot.bottom()),
                                );
                            let index_delta = (dx / layout.slot.max(1.0)).round() as isize;
                            if drawing.kind == DrawingKind::Horizontal {
                                drawing.start.price =
                                    (drawing.start.price + price_delta).clamp(lo, hi);
                                drawing.end.price = drawing.start.price;
                            } else {
                                let min_price = drawing.start.price.min(drawing.end.price);
                                let max_price = drawing.start.price.max(drawing.end.price);
                                price_delta = price_delta.clamp(floor - min_price, hi - max_price);
                                let clock = SeriesClock::for_state(&state);
                                let bound = layout.bar_count as isize;
                                for point in [&mut drawing.start, &mut drawing.end] {
                                    let Some(current) = slot_of_time(all, clock, point.time) else {
                                        continue;
                                    };
                                    let next = (current + index_delta)
                                        .clamp(-bound, all.len() as isize + bound);
                                    if let Some(time) = slot_time(all, clock, next) {
                                        point.time = time;
                                    }
                                    point.price = (point.price + price_delta).clamp(floor, hi);
                                }
                            }
                        }
                        DragHandle::Start | DragHandle::End => {
                            let Some(index) = layout.global_bar_index_at(pointer_x) else {
                                return;
                            };
                            let Some(time) = slot_time(all, SeriesClock::for_state(&state), index)
                            else {
                                return;
                            };
                            let point = if active.handle == DragHandle::Start {
                                &mut drawing.start
                            } else {
                                &mut drawing.end
                            };
                            point.time = time;
                            point.price = pointer_price.clamp(floor, hi);
                        }
                        DragHandle::Corner(corner) => {
                            let Some(geometry) = drawing_geometry(
                                &original,
                                all,
                                &layout,
                                SeriesClock::for_state(&state),
                            ) else {
                                return;
                            };
                            let (fixed_x, fixed_y) = match corner {
                                0 => (geometry.right(), geometry.bottom()),
                                1 => (geometry.left(), geometry.bottom()),
                                2 => (geometry.right(), geometry.top()),
                                _ => (geometry.left(), geometry.top()),
                            };
                            let Some(index) = layout.global_bar_index_at(pointer_x) else {
                                return;
                            };
                            let Some(time) = slot_time(all, SeriesClock::for_state(&state), index)
                            else {
                                return;
                            };
                            let fixed_time = if (geometry.start_x - fixed_x).abs()
                                <= (geometry.end_x - fixed_x).abs()
                            {
                                original.start.time
                            } else {
                                original.end.time
                            };
                            let fixed_price = if (geometry.start_y - fixed_y).abs()
                                <= (geometry.end_y - fixed_y).abs()
                            {
                                original.start.price
                            } else {
                                original.end.price
                            };
                            drawing.start = DrawingPoint {
                                time: fixed_time,
                                price: fixed_price.clamp(floor, hi),
                            };
                            drawing.end = DrawingPoint {
                                time,
                                price: pointer_price.clamp(floor, hi),
                            };
                        }
                    }
                    drawing
                };
                if let Some(slot) = state
                    .drawings
                    .get_mut(&symbol, timeframe)
                    .get_mut(active.index)
                {
                    *slot = moved;
                }
                drop(state);
                area_update.queue_draw();
                return;
            }
            let (slot, start_offset, start_range, plot_height) = origin.get();
            let now = std::time::Instant::now();
            let (previous_x, previous_at) = drag_sample_update.get();
            let elapsed = now
                .saturating_duration_since(previous_at)
                .as_secs_f64()
                .max(0.001);
            pan_velocity_update.set(((dx - previous_x) / slot.max(1.0)) / elapsed);
            drag_sample_update.set((dx, now));
            let delta = (dx / slot.max(1.0)).round() as i64;
            let previous_offset = state.offset;
            state.offset = start_offset.saturating_add(delta);
            history::request_older(&mut state);
            let mut auto_changed = false;
            if let Some(range) = start_range {
                if dy.abs() > 0.5 {
                    if let Some(next) = pan_price_range(range, dy, plot_height, state.log_scale) {
                        state.price_range = Some(next);
                        state.range_blend = None;
                        if state.auto_scale {
                            // Dragging vertically freezes the current range.
                            state.auto_scale = false;
                            auto_changed = true;
                        }
                    }
                }
            }
            let blend_range = state.offset != previous_offset && dy.abs() <= 0.5;
            drop(state);
            if blend_range {
                blend_auto_range(&state_update);
            }
            if auto_changed {
                // Update the toolbar after releasing the state borrow: the
                // toggle's handler borrows the same state.
                sync_auto_scale(false);
            }
            area_update.queue_draw();
        });
        let state_end = state.clone();
        let area_end = area_drag.clone();
        let axis_end = axis_drag.clone();
        let pan_velocity_end = pan_velocity.clone();
        drag.connect_drag_end(move |_, _, _| {
            area_end.set_cursor_from_name(Some("default"));
            if axis_end.take().is_some() {
                tracing::debug!(
                    range = ?state_end.borrow().price_range,
                    "manual price scale"
                );
                area_end.queue_draw();
                return;
            }
            // A vertical drag may have frozen Auto; persist that choice.
            if state_end.borrow().price_range.is_some() {
                persist(&options_drag, &state_end);
            }
            let mut borrowed = state_end.borrow_mut();
            let Some(active) = borrowed.drawing_drag.take() else {
                let velocity = pan_velocity_end.get();
                drop(borrowed);
                start_momentum(&state_end, velocity);
                return;
            };
            let state = &mut *borrowed;
            let symbol = state.selected.clone();
            let timeframe = state.timeframe;
            let current = state.drawings.get(&symbol, timeframe).to_vec();
            if current != active.before {
                tracing::debug!(index = active.index, "drawing moved");
                drawings::remember(
                    &mut state.drawing_undo,
                    &mut state.drawing_redo,
                    active.before,
                );
                if let Err(error) = drawings::save(&options_drag, &state.drawings) {
                    tracing::warn!(%error, "saving drawings failed");
                }
            }
            area_end.queue_draw();
        });
        area.add_controller(drag);
    }

    {
        let state = state.clone();
        let area_click = area.clone();
        let click = gtk4::GestureClick::new();
        click.set_button(1);
        let options_click = options.clone();
        click.connect_pressed(move |gesture, _n_press, x, y| {
            area_click.grab_focus();
            let (x, y) = pointer(x, y);
            if overlay_input::click(&state, &area_click, x, y) {
                gesture.set_state(gtk4::EventSequenceState::Claimed);
                return;
            }
            let shift = gesture
                .current_event_state()
                .contains(gtk4::gdk::ModifierType::SHIFT_MASK);
            let (tool, point) = {
                let state = state.borrow();
                let resolve = if state.drawing_tool.kind().is_some() {
                    drawing_point_at
                } else {
                    measure_point_at
                };
                let point = resolve(
                    &state,
                    area_width(&area_click),
                    area_height(&area_click),
                    x,
                    y,
                );
                (state.drawing_tool, point)
            };
            let Some(point) = point else {
                // A cursor click in the volume strip can still select a
                // drawing whose body extends down there.
                let mut state = state.borrow_mut();
                if !shift && tool == DrawingTool::Cursor && state.measure.is_none() {
                    state.selected_drawing = drawing_hit_at(
                        &state,
                        area_width(&area_click),
                        area_height(&area_click),
                        x,
                        y,
                    );
                    drop(state);
                    area_click.queue_draw();
                }
                return;
            };
            let mut state = state.borrow_mut();
            if let Some(kind) = tool.kind() {
                let point = snap_drawing_point(&state, point, shift);
                if kind == DrawingKind::Horizontal {
                    add_drawing(
                        &mut state,
                        &options_click,
                        Drawing {
                            kind,
                            start: point,
                            end: point,
                            style: DrawingStyle::default(),
                        },
                    );
                } else {
                    let draft = state.drawing_draft.take();
                    if let Some(draft) = draft.filter(|draft| draft.kind == kind) {
                        add_drawing(
                            &mut state,
                            &options_click,
                            Drawing {
                                kind,
                                start: draft.start,
                                end: point,
                                style: DrawingStyle::default(),
                            },
                        );
                    } else {
                        state.drawing_draft = Some(DrawingDraft { kind, start: point });
                        state.selected_drawing = None;
                    }
                }
                drop(state);
                area_click.queue_draw();
                return;
            }

            let complete = state.measure.is_some_and(|measure| measure.end.is_some());
            if shift {
                tracing::debug!(time = ?point.time, value = point.value, "measure start");
                state.measure = Some(MeasureState {
                    start: point,
                    end: None,
                });
            } else if complete {
                tracing::debug!("measure cleared");
                state.measure = None;
                state.selected_drawing = None;
            } else if let Some(measure) = state.measure.as_mut() {
                tracing::debug!(time = ?point.time, value = point.value, "measure end");
                measure.end = Some(point);
            } else if let Some(index) = drawing_hit_at(
                &state,
                area_width(&area_click),
                area_height(&area_click),
                x,
                y,
            ) {
                tracing::debug!(index, "drawing selected");
                state.selected_drawing = Some(index);
            } else {
                state.selected_drawing = None;
            }
            drop(state);
            area_click.queue_draw();
        });
        area.add_controller(click);
    }

    {
        // Keep the live candle countdown ticking even between trades.
        let tick_area = area.clone();
        glib::timeout_add_seconds_local(1, move || {
            if tick_area.is_mapped() {
                tick_area.queue_draw();
            }
            glib::ControlFlow::Continue
        });
    }

    area
}

#[cfg(test)]
mod tests;
