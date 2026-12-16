//! Cairo candlestick renderer and pointer interaction.

mod candles;
mod geometry;
mod indicator_cache;
mod indicator_render;
mod overlays;
mod plot_paint;
mod render;
mod script_objects;

use crate::gui::chart_series::series;
use crate::gui::history;
use crate::gui::persist::persist;
pub(crate) use candles::*;
pub(crate) use geometry::*;
pub(crate) use indicator_render::{
    draw_backgrounds, draw_indicator_series, overlay_legend_height, Canvas, SeriesView,
};
pub(crate) use overlays::*;
pub(crate) use plot_paint::*;
pub(crate) use render::*;

use super::drawings::{
    self, drawing_handles, fibonacci_y, hit_test, level_price, DragHandle, Drawing, DrawingDraft,
    DrawingDrag, DrawingGeometry, DrawingKind, DrawingPoint, DrawingStyle, DrawingTool,
};
use super::{AppState, MeasureState};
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

thread_local! {
    static AUTO_SCALE_TOGGLE: RefCell<Option<gtk4::ToggleButton>> = const { RefCell::new(None) };
}

/// Register the chart toolbar's Auto toggle so a vertical drag can turn it off.
pub(crate) fn register_auto_scale(button: &gtk4::ToggleButton) {
    AUTO_SCALE_TOGGLE.with(|slot| *slot.borrow_mut() = Some(button.clone()));
}

/// Keep the toolbar's Auto toggle in sync without re-entering its handler.
pub(crate) fn sync_auto_scale(active: bool) {
    AUTO_SCALE_TOGGLE.with(|slot| {
        if let Some(button) = slot.borrow().as_ref() {
            button.set_active(active);
        }
    });
}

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
pub(crate) const MAX_VISIBLE: usize = 600;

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
        font.set_absolute_size(f64::from(size) * f64::from(pango::SCALE));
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
    if x >= layout.plot.right() {
        let over_axis = y >= layout.plot.y && y <= layout.volume.bottom();
        return if over_axis && !state.auto_scale {
            "ns-resize"
        } else {
            "default"
        };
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
    area.set_hexpand(true);
    area.set_vexpand(true);
    area.set_height_request(240);
    area.set_focusable(true);
    area.add_css_class("chart-canvas");

    {
        let state = state.clone();
        let area_for_draw = area.clone();
        area.set_draw_func(move |_widget, cr, width, height| {
            let state = state.borrow();
            draw(&area_for_draw, cr, width, height, &state);
        });
    }

    {
        let motion = gtk4::EventControllerMotion::new();
        let state_motion = state.clone();
        let area_motion = area.clone();
        motion.connect_motion(move |_, x, y| {
            let mut state = state_motion.borrow_mut();
            state.hover = Some((x, y));
            let cursor = chart_cursor(
                &state,
                area_motion.width() as f64,
                area_motion.height() as f64,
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
        let scroll = gtk4::EventControllerScroll::new(
            gtk4::EventControllerScrollFlags::VERTICAL
                | gtk4::EventControllerScrollFlags::HORIZONTAL,
        );
        scroll.connect_scroll(move |controller, dx, dy| {
            let modifiers = controller.current_event_state();
            let shift = modifiers.contains(gtk4::gdk::ModifierType::SHIFT_MASK);
            let delta = scroll_delta(dx, dy, shift);
            if delta.abs() < f64::EPSILON {
                return glib::Propagation::Proceed;
            }
            let mut state = state.borrow_mut();
            let factor = scroll_zoom_factor(delta);
            let key = (state.selected.clone(), state.timeframe);
            let len = series(&state, &key).map(|bars| bars.len()).unwrap_or(0);
            let free_zoom =
                !state.auto_scale && modifiers.contains(gtk4::gdk::ModifierType::CONTROL_MASK);
            // Shift+scroll only changes the time window around the pointer;
            // Ctrl+Shift keeps the two-axis free zoom.
            let anchor_x = shift && !free_zoom;
            let mut anchored = None;
            if free_zoom || anchor_x {
                if let (Some((x, y)), Some(all)) = (state.hover, series(&state, &key)) {
                    let visible = state.visible.max(10).min(all.len());
                    if let Some((_, layout)) = chart_view(
                        &state,
                        all,
                        area_scroll.width() as f64,
                        area_scroll.height() as f64,
                    ) {
                        let stack = pane_stack_for(
                            &state,
                            area_scroll.width() as f64,
                            area_scroll.height() as f64,
                        );
                        let over_chart = layout.plot.contains(x, y)
                            || layout.volume.contains(x, y)
                            || stack.panes.iter().any(|pane| pane.contains(x, y));
                        if over_chart {
                            let cursor = (x - layout.plot.x) / layout.slot.max(f64::EPSILON);
                            let (next_visible, next_offset) =
                                zoom_at(visible, state.offset, all.len(), factor, cursor);
                            // Use the window's actual ratio, not the raw wheel
                            // step, so the price axis and the time axis always
                            // scale by the same amount even when visibility is
                            // clamped to MIN_VISIBLE or MAX_VISIBLE.
                            let scale = next_visible as f64 / visible as f64;
                            let range = if free_zoom
                                && layout.plot.contains(x, y)
                                && (scale - 1.0).abs() > f64::EPSILON
                            {
                                zoom_price_range(
                                    (layout.lo, layout.hi),
                                    layout.y_to_price(y),
                                    scale,
                                )
                            } else {
                                None
                            };
                            anchored = Some((next_visible, next_offset, range));
                        }
                    }
                }
            }
            if let Some((next_visible, next_offset, range)) = anchored {
                state.visible = next_visible;
                state.offset = next_offset;
                if let Some(range) = range {
                    state.price_range = Some(range);
                }
            } else {
                state.visible = zoom_window(state.visible, factor, len);
                state.offset = clamp_offset(state.offset, len, state.visible);
            }
            history::request_older(&mut state);
            drop(state);
            area_scroll.queue_draw();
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
        let drag = gtk4::GestureDrag::new();
        let origin_begin = origin.clone();
        let axis_begin = axis_drag.clone();
        let state_begin = state.clone();
        let area_begin = area_drag.clone();
        drag.connect_drag_begin(move |_, x, y| {
            let mut state = state_begin.borrow_mut();
            let symbol = state.selected.clone();
            let timeframe = state.timeframe;
            if state.drawing_tool == DrawingTool::Cursor && state.measure.is_none() {
                if let Some((index, handle)) = drawing_grab_at(
                    &state,
                    area_begin.width() as f64,
                    area_begin.height() as f64,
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
                    area_begin.width() as f64,
                    area_begin.height() as f64,
                ) {
                    slot = layout.slot.max(1.0);
                    plot_height = layout.plot.h;
                    // Capture the effective range even in Auto so a vertical
                    // drag can hand off to a manual range.
                    start_range = Some((layout.lo, layout.hi));
                    if !state.auto_scale
                        && x >= layout.plot.right()
                        && y >= layout.plot.y
                        && y <= layout.plot.bottom()
                    {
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
            origin_begin.set((slot, state.offset, start_range, plot_height));
        });
        let state_update = state.clone();
        let area_update = area_drag.clone();
        let axis_update = axis_drag.clone();
        drag.connect_drag_update(move |_, dx, dy| {
            let mut state = state_update.borrow_mut();
            let symbol = state.selected.clone();
            let timeframe = state.timeframe;
            if let Some(active) = axis_update.get() {
                let key = (symbol, timeframe);
                if let Some(all) = series(&state, &key) {
                    if let Some((_, layout)) = chart_view(
                        &state,
                        all,
                        area_update.width() as f64,
                        area_update.height() as f64,
                    ) {
                        if let Some(range) = axis_scale_range(active, dy, layout.plot.h.max(1.0)) {
                            state.price_range = Some(range);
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
                    let Some((view, layout)) = chart_view(
                        &state,
                        all,
                        area_update.width() as f64,
                        area_update.height() as f64,
                    ) else {
                        return;
                    };
                    let start = view.start;
                    let Some(original) = active.before.get(active.index).cloned() else {
                        return;
                    };
                    let pointer_x = (active.start_x + dx).clamp(layout.plot.x, layout.plot.right());
                    let pointer_y =
                        (active.start_y + dy).clamp(layout.plot.y, layout.plot.bottom());
                    let pointer_price = layout.y_to_price(pointer_y);
                    let lo = layout.lo;
                    let hi = layout.hi;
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
                                price_delta = price_delta.clamp(lo - min_price, hi - max_price);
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
                                    point.price = (point.price + price_delta).clamp(lo, hi);
                                }
                            }
                        }
                        DragHandle::Start | DragHandle::End => {
                            let Some(index) = layout.bar_index_at(pointer_x) else {
                                return;
                            };
                            let Some(time) = slot_time(
                                &all[start..start + view.data_len],
                                SeriesClock::for_state(&state),
                                index,
                            ) else {
                                return;
                            };
                            let point = if active.handle == DragHandle::Start {
                                &mut drawing.start
                            } else {
                                &mut drawing.end
                            };
                            point.time = time;
                            point.price = pointer_price.clamp(lo, hi);
                        }
                        DragHandle::Corner(corner) => {
                            let Some(geometry) = drawing_geometry(
                                &original,
                                &all[start..start + view.data_len],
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
                            let Some(index) = layout.bar_index_at(pointer_x) else {
                                return;
                            };
                            let Some(time) = slot_time(
                                &all[start..start + view.data_len],
                                SeriesClock::for_state(&state),
                                index,
                            ) else {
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
                                price: fixed_price.clamp(lo, hi),
                            };
                            drawing.end = DrawingPoint {
                                time,
                                price: pointer_price.clamp(lo, hi),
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
            let key = (symbol, timeframe);
            let len = series(&state, &key).map(|bars| bars.len()).unwrap_or(0);
            let visible = state.visible.min(len).max(1);
            let delta = (dx / slot.max(1.0)).round() as i64;
            state.offset = clamp_offset(start_offset + delta, len, visible);
            history::request_older(&mut state);
            let mut auto_changed = false;
            if let Some(range) = start_range {
                if dy.abs() > 0.5 {
                    if let Some(next) = pan_price_range(range, dy, plot_height) {
                        state.price_range = Some(next);
                        if state.auto_scale {
                            // Dragging vertically freezes the current range.
                            state.auto_scale = false;
                            auto_changed = true;
                        }
                    }
                }
            }
            drop(state);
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
            let state = &mut *borrowed;
            let Some(active) = state.drawing_drag.take() else {
                return;
            };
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
            let shift = gesture
                .current_event_state()
                .contains(gtk4::gdk::ModifierType::SHIFT_MASK);
            let (tool, point) = {
                let state = state.borrow();
                let Some(point) = measure_point_at(
                    &state,
                    area_click.width() as f64,
                    area_click.height() as f64,
                    x,
                    y,
                ) else {
                    return;
                };
                (state.drawing_tool, point)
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
                area_click.width() as f64,
                area_click.height() as f64,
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
