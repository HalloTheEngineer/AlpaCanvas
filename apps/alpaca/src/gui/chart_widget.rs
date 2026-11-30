//! Cairo candlestick renderer and pointer interaction.

use super::drawings::{
    self, drawing_handles, fibonacci_y, hit_test, level_price, DragHandle, Drawing, DrawingDraft,
    DrawingDrag, DrawingGeometry, DrawingKind, DrawingPoint, DrawingStyle, DrawingTool,
};
use super::{AppState, MeasureState};
use alpa_chart::{
    format_measure_duration, format_price, format_volume, money, percent, signed_money,
    summarize_measure, ChartLayout, MeasurePoint, MeasureSummary, Rect,
};
use alpa_client::ResolveOptions;
use alpa_domain::{Bar, OrderType, Timeframe};
use gtk4::cairo;
use gtk4::prelude::*;
use gtk4::{glib, pango, DrawingArea};
use std::cell::RefCell;
use std::rc::Rc;

const BG: (f64, f64, f64) = (0.043, 0.055, 0.078);

#[derive(Clone, Copy)]
struct AxisDrag {
    lo: f64,
    hi: f64,
    anchor: f64,
}
const PANEL: (f64, f64, f64) = (0.067, 0.082, 0.110);
const GRID: (f64, f64, f64) = (0.118, 0.141, 0.180);
const TEXT: (f64, f64, f64) = (0.851, 0.878, 0.918);
const DIM: (f64, f64, f64) = (0.490, 0.529, 0.604);
const UP: (f64, f64, f64) = (0.204, 0.827, 0.600);
const DOWN: (f64, f64, f64) = (0.973, 0.443, 0.443);
const CROSS: (f64, f64, f64) = (0.780, 0.824, 0.996);
const MIN_VISIBLE: usize = 20;
const MAX_VISIBLE: usize = 600;

const DRAW_HORIZONTAL: (f64, f64, f64) = (0.980, 0.750, 0.300);
const DRAW_TREND: (f64, f64, f64) = (0.550, 0.750, 1.000);
const DRAW_RECTANGLE: (f64, f64, f64) = (0.750, 0.600, 1.000);
const DRAW_FIBONACCI: (f64, f64, f64) = (0.400, 0.850, 0.750);
const DRAW_SELECTED: (f64, f64, f64) = (1.000, 1.000, 1.000);
const DRAW_TOLERANCE: f64 = 6.0;

#[derive(Clone, Copy)]
enum Align {
    Left,
    Center,
    Right,
}

struct Painter {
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
        let mut font = pango::FontDescription::from_string("DejaVu Sans Mono");
        font.set_absolute_size(f64::from(size) * f64::from(pango::SCALE));
        layout.set_font_description(Some(&font));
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
            let over_axis =
                !state.auto_scale && x >= area_motion.width() as f64 - alpa_chart::PRICE_AXIS_WIDTH;
            let cursor = if over_axis {
                "ns-resize"
            } else {
                state.drawing_tool.cursor_name()
            };
            drop(state);
            area_motion.set_cursor_from_name(Some(cursor));
            area_motion.queue_draw();
        });
        let state_leave = state.clone();
        let area_leave = area.clone();
        motion.connect_leave(move |_| {
            state_leave.borrow_mut().hover = None;
            area_leave.queue_draw();
        });
        area.add_controller(motion);
    }

    {
        let state = state.clone();
        let area_scroll = area.clone();
        let scroll = gtk4::EventControllerScroll::new(gtk4::EventControllerScrollFlags::VERTICAL);
        scroll.connect_scroll(move |_, _dx, dy| {
            let mut state = state.borrow_mut();
            let factor = if dy < 0.0 { 1.15 } else { 0.87 };
            let key = (state.selected.clone(), state.timeframe);
            let len = state.bars.get(&key).map(Vec::len).unwrap_or(0);
            state.visible = zoom_window(state.visible, factor, len);
            state.offset = state.offset.min(max_offset(len, state.visible));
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
        let origin = Rc::new(std::cell::Cell::new((0.0_f64, 0_usize)));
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
            if !state.auto_scale {
                let key = (state.selected.clone(), state.timeframe);
                if let Some(all) = state.bars.get(&key) {
                    let visible = state.visible.max(10).min(all.len());
                    if visible > 0 {
                        let offset = state.offset.min(max_offset(all.len(), visible));
                        let end = all.len() - offset;
                        let start = end - visible;
                        let layout = layout_for(
                            &state,
                            &all[start..end],
                            area_begin.width() as f64,
                            area_begin.height() as f64,
                        );
                        if x >= layout.plot.right()
                            && y >= layout.plot.y
                            && y <= layout.plot.bottom()
                        {
                            axis_begin.set(Some(AxisDrag {
                                lo: layout.lo,
                                hi: layout.hi,
                                anchor: layout.y_to_price(y).clamp(layout.lo, layout.hi),
                            }));
                            drop(state);
                            area_begin.queue_draw();
                            return;
                        }
                    }
                }
            }
            origin_begin.set((x, state.offset));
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
                if let Some(all) = state.bars.get(&key) {
                    let visible = state.visible.max(10).min(all.len());
                    if visible > 0 {
                        let offset = state.offset.min(max_offset(all.len(), visible));
                        let end = all.len() - offset;
                        let start = end - visible;
                        let layout = layout_for(
                            &state,
                            &all[start..end],
                            area_update.width() as f64,
                            area_update.height() as f64,
                        );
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
                    let Some(all) = state.bars.get(&key) else {
                        return;
                    };
                    let visible = state.visible.max(10).min(all.len());
                    if visible == 0 {
                        return;
                    }
                    let offset = state.offset.min(max_offset(all.len(), visible));
                    let end = all.len() - offset;
                    let start = end - visible;
                    let layout = layout_for(
                        &state,
                        &all[start..end],
                        area_update.width() as f64,
                        area_update.height() as f64,
                    );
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
                                for point in [&mut drawing.start, &mut drawing.end] {
                                    if let Some(global) =
                                        all.iter().position(|bar| bar.time == point.time)
                                    {
                                        let next = (global as isize + index_delta)
                                            .clamp(0, all.len() as isize - 1);
                                        point.time = all[next as usize].time;
                                        point.price = (point.price + price_delta).clamp(lo, hi);
                                    }
                                }
                            }
                        }
                        DragHandle::Start | DragHandle::End => {
                            let Some(index) = layout.index_at(pointer_x, pointer_y) else {
                                return;
                            };
                            let Some(bar) = all.get(start + index) else {
                                return;
                            };
                            let point = if active.handle == DragHandle::Start {
                                &mut drawing.start
                            } else {
                                &mut drawing.end
                            };
                            point.time = bar.time;
                            point.price = pointer_price.clamp(lo, hi);
                        }
                        DragHandle::Corner(corner) => {
                            let Some(geometry) =
                                drawing_geometry(&original, &all[start..end], &layout)
                            else {
                                return;
                            };
                            let (fixed_x, fixed_y) = match corner {
                                0 => (geometry.right(), geometry.bottom()),
                                1 => (geometry.left(), geometry.bottom()),
                                2 => (geometry.right(), geometry.top()),
                                _ => (geometry.left(), geometry.top()),
                            };
                            let Some(index) = layout.index_at(pointer_x, pointer_y) else {
                                return;
                            };
                            let Some(bar) = all.get(start + index) else {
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
                                time: bar.time,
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
            let (_, start_offset) = origin.get();
            let key = (symbol, timeframe);
            let len = state.bars.get(&key).map(Vec::len).unwrap_or(0);
            let visible = state.visible.min(len).max(1);
            let slot =
                ((area_update.width() as f64 - 86.0).max(40.0) / visible.max(10) as f64).max(1.0);
            let delta = (dx / slot).round() as isize;
            let max_offset = len.saturating_sub(visible);
            let offset = (start_offset as isize + delta).clamp(0, max_offset as isize);
            state.offset = offset as usize;
            drop(state);
            area_update.queue_draw();
        });
        let state_end = state.clone();
        let area_end = area_drag.clone();
        let axis_end = axis_drag.clone();
        drag.connect_drag_end(move |_, _, _| {
            if axis_end.take().is_some() {
                tracing::debug!(
                    range = ?state_end.borrow().price_range,
                    "manual price scale"
                );
                area_end.queue_draw();
                return;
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

    area
}

pub(crate) fn current_price_range(state: &AppState) -> Option<(f64, f64)> {
    let all = state.bars.get(&(state.selected.clone(), state.timeframe))?;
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

fn axis_scale_range(active: AxisDrag, dy: f64, plot_height: f64) -> Option<(f64, f64)> {
    let factor = (dy / plot_height.max(1.0) * 2.5).exp().clamp(0.05, 20.0);
    let lo = active.anchor - (active.anchor - active.lo) * factor;
    let hi = active.anchor + (active.hi - active.anchor) * factor;
    (lo.is_finite() && hi.is_finite() && hi > lo).then_some((lo, hi))
}

fn layout_for(state: &AppState, bars: &[Bar], width: f64, height: f64) -> ChartLayout {
    let range = if state.auto_scale {
        None
    } else {
        state.price_range
    };
    alpa_chart::layout_with_range(bars, width, height, state.timeframe, range)
}

fn zoom_window(current: usize, factor: f64, len: usize) -> usize {
    if len == 0 {
        return current;
    }
    let max = len.min(MAX_VISIBLE);
    let min = MIN_VISIBLE.min(max).max(1);
    ((current.min(max) as f64 * factor).round() as usize).clamp(min, max)
}

pub(crate) fn fit_window(len: usize) -> usize {
    len.clamp(MIN_VISIBLE, MAX_VISIBLE)
}

fn max_offset(len: usize, visible: usize) -> usize {
    len.saturating_sub(visible.min(len))
}

fn measure_point_at(
    state: &AppState,
    width: f64,
    height: f64,
    x: f64,
    y: f64,
) -> Option<MeasurePoint> {
    let key = (state.selected.clone(), state.timeframe);
    let all = state.bars.get(&key)?;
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

fn snap_drawing_point(state: &AppState, point: MeasurePoint, snap: bool) -> DrawingPoint {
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

fn add_drawing(state: &mut AppState, options: &ResolveOptions, drawing: Drawing) {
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

fn drawing_color(kind: DrawingKind, style: DrawingStyle) -> (f64, f64, f64) {
    style
        .color
        .and_then(|index| drawings::PALETTE_RGB.get(usize::from(index)).copied())
        .unwrap_or(match kind {
            DrawingKind::Horizontal => DRAW_HORIZONTAL,
            DrawingKind::Trend => DRAW_TREND,
            DrawingKind::Rectangle => DRAW_RECTANGLE,
            DrawingKind::Fibonacci => DRAW_FIBONACCI,
        })
}

fn drawing_xy(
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

fn drawing_geometry(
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

fn drawing_hit_at(state: &AppState, width: f64, height: f64, x: f64, y: f64) -> Option<usize> {
    drawing_grab_at(state, width, height, x, y).map(|(index, _)| index)
}

fn drawing_grab_at(
    state: &AppState,
    width: f64,
    height: f64,
    x: f64,
    y: f64,
) -> Option<(usize, DragHandle)> {
    let key = (state.selected.clone(), state.timeframe);
    let all = state.bars.get(&key)?;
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

fn draw(area: &DrawingArea, cr: &cairo::Context, width: i32, height: i32, state: &AppState) {
    let width = f64::from(width);
    let height = f64::from(height);
    fill(
        cr,
        Rect {
            x: 0.0,
            y: 0.0,
            w: width,
            h: height,
        },
        BG,
    );
    fill(
        cr,
        Rect {
            x: 10.0,
            y: 26.0,
            w: (width - 86.0).max(10.0),
            h: (height - 52.0).max(10.0),
        },
        PANEL,
    );

    let key = (state.selected.clone(), state.timeframe);
    let all = state.bars.get(&key).map(Vec::as_slice).unwrap_or(&[]);

    if all.is_empty() {
        let painter = Painter::new(area);
        let message = if state.loading {
            "Loading…".to_string()
        } else {
            "No data".to_string()
        };
        painter.text(
            cr,
            width / 2.0,
            height / 2.0 - 8.0,
            &message,
            DIM,
            14,
            Align::Center,
        );
        if !state.selected.is_empty() {
            painter.text(
                cr,
                width / 2.0,
                height / 2.0 + 14.0,
                &format!("{} · {}", state.selected, state.timeframe.as_api()),
                DIM,
                11,
                Align::Center,
            );
        }
        return;
    }

    let visible = state.visible.max(10).min(all.len());
    let max_offset = all.len() - visible;
    let offset = state.offset.min(max_offset);
    let end = all.len() - offset;
    let start = end - visible;
    let bars = &all[start..end];

    let layout = layout_for(state, bars, width, height);
    let painter = Painter::new(area);

    draw_grid(cr, &painter, &layout);
    draw_candles(cr, &layout);
    draw_last_price(cr, &painter, &layout, bars, state.timeframe);
    draw_position_levels(cr, &painter, &layout, state);
    draw_drawings(cr, &painter, &layout, bars, state);
    draw_drawing_badge(cr, &painter, &layout, state);

    if let Some((mouse_x, mouse_y)) = state.hover {
        if let Some(index) = layout.index_at(mouse_x, mouse_y) {
            draw_crosshair(
                cr,
                &painter,
                &layout,
                bars,
                index,
                start + index,
                state,
                mouse_x,
                mouse_y,
            );
        }
    }

    draw_measure(cr, &painter, &layout, bars, state);
}

fn draw_grid(cr: &cairo::Context, painter: &Painter, layout: &ChartLayout) {
    for tick in &layout.price_ticks {
        line(
            cr,
            layout.plot.x,
            tick.y,
            layout.plot.right(),
            tick.y,
            GRID,
            1.0,
        );
        painter.text(
            cr,
            layout.plot.right() + 8.0,
            tick.y,
            &format_price(tick.price),
            DIM,
            10,
            Align::Left,
        );
    }

    for tick in &layout.time_ticks {
        line(
            cr,
            tick.x,
            layout.plot.y,
            tick.x,
            layout.volume.bottom(),
            GRID,
            1.0,
        );
        let (label_width, _) = painter.measure(&tick.label, 10);
        let half = f64::from(label_width) / 2.0;
        let (label_x, align) = if tick.x - half < layout.plot.x {
            (layout.plot.x, Align::Left)
        } else if tick.x + half > layout.plot.right() {
            (layout.plot.right(), Align::Right)
        } else {
            (tick.x, Align::Center)
        };
        painter.text(
            cr,
            label_x,
            layout.volume.bottom() + 14.0,
            &tick.label,
            DIM,
            10,
            align,
        );
    }

    line(
        cr,
        layout.plot.x,
        layout.volume.y - 5.0,
        layout.plot.right(),
        layout.volume.y - 5.0,
        GRID,
        1.0,
    );
}

fn draw_candles(cr: &cairo::Context, layout: &ChartLayout) {
    let _ = cr.save();
    cr.rectangle(layout.plot.x, layout.plot.y, layout.plot.w, layout.plot.h);
    cr.clip();

    for candle in &layout.candles {
        let color = if candle.up { UP } else { DOWN };
        set_color(cr, color);
        cr.set_line_width(1.0);
        cr.move_to(candle.center_x, candle.wick_top);
        cr.line_to(candle.center_x, candle.wick_bottom);
        let _ = cr.stroke();

        cr.rectangle(candle.body.x, candle.body.y, candle.body.w, candle.body.h);
        let _ = cr.fill();
    }
    let _ = cr.restore();

    let _ = cr.save();
    cr.rectangle(
        layout.volume.x,
        layout.volume.y,
        layout.volume.w,
        layout.volume.h,
    );
    cr.clip();
    for volume in &layout.volume_bars {
        let (r, g, b) = if volume.up { UP } else { DOWN };
        cr.set_source_rgba(r, g, b, 0.55);
        cr.rectangle(volume.rect.x, volume.rect.y, volume.rect.w, volume.rect.h);
        let _ = cr.fill();
    }
    let _ = cr.restore();
}

fn draw_last_price(
    cr: &cairo::Context,
    painter: &Painter,
    layout: &ChartLayout,
    bars: &[alpa_domain::Bar],
    _timeframe: Timeframe,
) {
    let Some(last) = bars.last() else {
        return;
    };
    let price = alpa_chart::to_f64(last.close);
    let y = layout.price_to_y(price);
    if y < layout.plot.y || y > layout.plot.bottom() {
        return;
    }
    let up = alpa_chart::to_f64(last.close) >= alpa_chart::to_f64(last.open);
    let color = if up { UP } else { DOWN };

    cr.set_dash(&[4.0, 4.0], 0.0);
    line(cr, layout.plot.x, y, layout.plot.right(), y, color, 1.0);
    cr.set_dash(&[], 0.0);

    tag(
        cr,
        painter,
        layout.plot.right() + 2.0,
        y,
        &format_price(price),
        color,
        (1.0, 1.0, 1.0),
    );
}

fn draw_position_levels(
    cr: &cairo::Context,
    painter: &Painter,
    layout: &ChartLayout,
    state: &AppState,
) {
    if !state.positions_visible {
        return;
    }
    let symbol = state.selected.as_str();
    if let Some(position) = state
        .positions
        .iter()
        .find(|position| position.symbol.as_str() == symbol)
    {
        if let Some(entry) = position.avg_entry_price {
            draw_level(
                cr,
                painter,
                layout,
                alpa_chart::to_f64(entry),
                CROSS,
                &format!(
                    "{} {} @ {}",
                    if position.is_short() { "SHORT" } else { "LONG" },
                    position.qty.normalize(),
                    money(alpa_chart::to_f64(entry))
                ),
            );
        }
    }
    for order in state
        .orders
        .iter()
        .filter(|order| order.symbol.as_str() == symbol)
    {
        if let Some(stop) = order.stop_price {
            draw_level(
                cr,
                painter,
                layout,
                alpa_chart::to_f64(stop),
                DOWN,
                &format!("STOP {}", money(alpa_chart::to_f64(stop))),
            );
        }
        if let Some(limit) = order.limit_price {
            let color = if order.order_type == OrderType::StopLimit {
                DOWN
            } else {
                UP
            };
            draw_level(
                cr,
                painter,
                layout,
                alpa_chart::to_f64(limit),
                color,
                &format!("LIMIT {}", money(alpa_chart::to_f64(limit))),
            );
        }
    }
}

fn draw_level(
    cr: &cairo::Context,
    painter: &Painter,
    layout: &ChartLayout,
    price: f64,
    color: (f64, f64, f64),
    label: &str,
) {
    let y = layout.price_to_y(price);
    if y < layout.plot.y || y > layout.plot.bottom() {
        return;
    }
    cr.set_dash(&[5.0, 4.0], 0.0);
    line(cr, layout.plot.x, y, layout.plot.right(), y, color, 1.0);
    cr.set_dash(&[], 0.0);
    let (width, _) = painter.measure(label, 9);
    let box_width = f64::from(width) + 10.0;
    let x = layout.plot.x + 6.0;
    let text_y = y.clamp(layout.plot.y + 9.0, layout.plot.bottom() - 9.0);
    fill(
        cr,
        Rect {
            x: x - 3.0,
            y: text_y - 8.0,
            w: box_width,
            h: 16.0,
        },
        (0.075, 0.086, 0.110),
    );
    painter.text(cr, x + 2.0, text_y, label, color, 9, Align::Left);
}

fn draw_drawings(
    cr: &cairo::Context,
    painter: &Painter,
    layout: &ChartLayout,
    bars: &[alpa_domain::Bar],
    state: &AppState,
) {
    for (index, drawing) in state
        .drawings
        .get(&state.selected, state.timeframe)
        .iter()
        .enumerate()
    {
        let Some(geometry) = drawing_geometry(drawing, bars, layout) else {
            continue;
        };
        let selected = state.selected_drawing == Some(index);
        let color = drawing_color(drawing.kind, drawing.style);
        draw_drawing(cr, painter, layout, drawing, geometry, color, selected, 1.0);
    }

    let Some(draft) = state.drawing_draft.as_ref() else {
        return;
    };
    let Some((start_x, start_y)) = drawing_xy(draft.start, bars, layout) else {
        return;
    };
    let end = state
        .hover
        .filter(|(x, y)| layout.plot.contains(*x, *y))
        .and_then(|(x, y)| {
            let index = layout.index_at(x, y)?;
            let bar = bars.get(index)?;
            let candle = layout.candles.get(index)?;
            Some((
                candle.center_x,
                DrawingPoint {
                    time: bar.time,
                    price: layout.y_to_price(y),
                },
            ))
        });
    let (end_x, end_point) = end.unwrap_or((start_x, draft.start));
    let geometry = DrawingGeometry {
        start_x,
        start_y,
        end_x,
        end_y: layout.price_to_y(end_point.price),
    };
    let drawing = Drawing {
        kind: draft.kind,
        start: draft.start,
        end: end_point,
        style: DrawingStyle::default(),
    };
    draw_drawing(
        cr,
        painter,
        layout,
        &drawing,
        geometry,
        drawing_color(draft.kind, DrawingStyle::default()),
        false,
        0.55,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_drawing(
    cr: &cairo::Context,
    painter: &Painter,
    layout: &ChartLayout,
    drawing: &Drawing,
    geometry: DrawingGeometry,
    color: (f64, f64, f64),
    selected: bool,
    alpha: f64,
) {
    let width = if selected {
        f64::from(drawing.style.width.max(2)) + 0.6
    } else {
        f64::from(drawing.style.width.max(1))
    };
    let handle_color = if selected { DRAW_SELECTED } else { color };
    match drawing.kind {
        DrawingKind::Horizontal => {
            if selected {
                cr.set_source_rgba(
                    DRAW_SELECTED.0,
                    DRAW_SELECTED.1,
                    DRAW_SELECTED.2,
                    alpha * 0.75,
                );
                cr.set_line_width(width + 1.6);
                cr.move_to(geometry.start_x, geometry.start_y);
                cr.line_to(geometry.end_x, geometry.end_y);
                let _ = cr.stroke();
            }
            set_drawing_dash(cr, drawing.style.dashed);
            cr.set_source_rgba(color.0, color.1, color.2, alpha);
            cr.set_line_width(width);
            cr.move_to(geometry.start_x, geometry.start_y);
            cr.line_to(geometry.end_x, geometry.end_y);
            let _ = cr.stroke();
            cr.set_dash(&[], 0.0);
            if alpha > 0.9 {
                tag(
                    cr,
                    painter,
                    layout.plot.right() + 2.0,
                    geometry.start_y,
                    &format_price(drawing.start.price),
                    color,
                    (1.0, 1.0, 1.0),
                );
            }
        }
        DrawingKind::Trend => {
            set_drawing_dash(cr, drawing.style.dashed);
            cr.set_source_rgba(color.0, color.1, color.2, alpha);
            cr.set_line_width(width);
            cr.move_to(geometry.start_x, geometry.start_y);
            cr.line_to(geometry.end_x, geometry.end_y);
            let _ = cr.stroke();
            cr.set_dash(&[], 0.0);
            if selected || alpha > 0.9 {
                draw_handle(
                    cr,
                    geometry.start_x,
                    geometry.start_y,
                    handle_color,
                    selected,
                );
                draw_handle(cr, geometry.end_x, geometry.end_y, handle_color, selected);
            }
        }
        DrawingKind::Rectangle => {
            let rect = Rect {
                x: geometry.left(),
                y: geometry.top(),
                w: (geometry.right() - geometry.left()).max(1.0),
                h: (geometry.bottom() - geometry.top()).max(1.0),
            };
            fill_alpha(cr, rect, color, if selected { 0.16 } else { 0.08 } * alpha);
            set_drawing_dash(cr, drawing.style.dashed);
            cr.set_source_rgba(color.0, color.1, color.2, alpha);
            cr.set_line_width(width);
            cr.rectangle(rect.x, rect.y, rect.w, rect.h);
            let _ = cr.stroke();
            cr.set_dash(&[], 0.0);
            if selected {
                for (x, y) in [
                    (geometry.left(), geometry.top()),
                    (geometry.right(), geometry.top()),
                    (geometry.left(), geometry.bottom()),
                    (geometry.right(), geometry.bottom()),
                ] {
                    draw_handle(cr, x, y, DRAW_SELECTED, true);
                }
            }
        }
        DrawingKind::Fibonacci => {
            let left = geometry.left();
            let right = geometry.right();
            cr.set_dash(&[3.0, 4.0], 0.0);
            cr.set_source_rgba(color.0, color.1, color.2, alpha);
            cr.set_line_width(1.0);
            cr.move_to(left, layout.plot.y);
            cr.line_to(left, layout.plot.bottom());
            cr.move_to(right, layout.plot.y);
            cr.line_to(right, layout.plot.bottom());
            let _ = cr.stroke();
            cr.set_dash(&[], 0.0);

            set_drawing_dash(cr, drawing.style.dashed);
            for (fraction, y) in fibonacci_y(geometry.start_y, geometry.end_y) {
                cr.set_source_rgba(color.0, color.1, color.2, alpha);
                cr.set_line_width(width);
                cr.move_to(left, y);
                cr.line_to(right, y);
                let _ = cr.stroke();
                if alpha > 0.9 {
                    let price = level_price(drawing.start.price, drawing.end.price, fraction);
                    painter.text(
                        cr,
                        right - 4.0,
                        y - 5.0,
                        &format!("{:.1}%  {}", fraction * 100.0, format_price(price)),
                        color,
                        9,
                        Align::Right,
                    );
                }
            }
            cr.set_dash(&[], 0.0);
            if selected {
                for (x, y) in [
                    (geometry.start_x, geometry.start_y),
                    (geometry.end_x, geometry.end_y),
                ] {
                    draw_handle(cr, x, y, DRAW_SELECTED, true);
                }
            }
        }
    }
}

fn set_drawing_dash(cr: &cairo::Context, dashed: bool) {
    if dashed {
        cr.set_dash(&[6.0, 4.0], 0.0);
    } else {
        cr.set_dash(&[], 0.0);
    }
}

fn draw_handle(cr: &cairo::Context, x: f64, y: f64, color: (f64, f64, f64), selected: bool) {
    cr.arc(
        x,
        y,
        if selected { 4.0 } else { 2.6 },
        0.0,
        std::f64::consts::TAU,
    );
    set_color(cr, color);
    let _ = cr.fill();
    if selected {
        cr.arc(x, y, 1.8, 0.0, std::f64::consts::TAU);
        set_color(cr, BG);
        let _ = cr.fill();
    }
}

fn draw_drawing_badge(
    cr: &cairo::Context,
    painter: &Painter,
    layout: &ChartLayout,
    state: &AppState,
) {
    let Some(kind) = state.drawing_tool.kind() else {
        return;
    };
    let text = if state.drawing_draft.is_some() {
        format!("{} · click end · Esc", kind.label())
    } else if kind == DrawingKind::Horizontal {
        format!("{} · click to place", kind.label())
    } else {
        format!("{} · click start", kind.label())
    };
    let (width, _) = painter.measure(&text, 9);
    let box_width = f64::from(width) + 16.0;
    let x = (layout.plot.right() - box_width - 6.0).max(layout.plot.x + 6.0);
    let y = layout.plot.y + 6.0;
    let rect = Rect {
        x,
        y,
        w: box_width,
        h: 18.0,
    };
    fill(cr, rect, (0.075, 0.086, 0.110));
    stroke(cr, rect, drawing_color(kind, DrawingStyle::default()), 1.0);
    painter.text(
        cr,
        x + 8.0,
        y + 9.0,
        &text,
        drawing_color(kind, DrawingStyle::default()),
        9,
        Align::Left,
    );
}

fn draw_measure(
    cr: &cairo::Context,
    painter: &Painter,
    layout: &ChartLayout,
    bars: &[alpa_domain::Bar],
    state: &AppState,
) {
    let Some(measure) = state.measure else {
        return;
    };
    let Some(start_index) = bars.iter().position(|bar| bar.time == measure.start.time) else {
        return;
    };
    let (end_index, end_value, preview) = if let Some(end) = measure.end {
        let Some(index) = bars.iter().position(|bar| bar.time == end.time) else {
            return;
        };
        (index, end.value, false)
    } else {
        let Some((mouse_x, mouse_y)) = state.hover else {
            return;
        };
        if !layout.plot.contains(mouse_x, mouse_y) {
            return;
        }
        let Some(index) = layout.index_at(mouse_x, mouse_y) else {
            return;
        };
        (index, layout.y_to_price(mouse_y), true)
    };
    let (Some(start_candle), Some(end_candle)) = (
        layout.candles.get(start_index),
        layout.candles.get(end_index),
    ) else {
        return;
    };

    let start_value = measure.start.value;
    let y1 = layout.price_to_y(start_value);
    let y2 = layout.price_to_y(end_value);
    let x1 = start_candle.center_x;
    let x2 = end_candle.center_x;
    if !layout.plot.contains(x1, y1) || !layout.plot.contains(x2, y2) {
        return;
    }

    let summary: MeasureSummary = summarize_measure(
        measure.start,
        MeasurePoint {
            time: bars[end_index].time,
            value: end_value,
        },
        end_index.abs_diff(start_index) + 1,
    );
    let color = if summary.up { UP } else { DOWN };
    let alpha = if preview { 0.05 } else { 0.09 };

    let _ = cr.save();
    cr.rectangle(layout.plot.x, layout.plot.y, layout.plot.w, layout.plot.h);
    cr.clip();
    fill_alpha(
        cr,
        Rect {
            x: x1.min(x2),
            y: y1.min(y2),
            w: (x1 - x2).abs().max(1.0),
            h: (y1 - y2).abs().max(1.0),
        },
        color,
        alpha,
    );

    cr.set_dash(&[4.0, 4.0], 0.0);
    line(cr, x1, layout.plot.y, x1, layout.plot.bottom(), color, 1.0);
    line(cr, x2, layout.plot.y, x2, layout.plot.bottom(), color, 1.0);
    line(cr, layout.plot.x, y1, layout.plot.right(), y1, color, 1.0);
    line(cr, layout.plot.x, y2, layout.plot.right(), y2, color, 1.0);
    cr.set_dash(&[], 0.0);
    line(cr, x1, y1, x2, y2, color, 1.5);

    for (x, y) in [(x1, y1), (x2, y2)] {
        cr.arc(x, y, 3.5, 0.0, std::f64::consts::TAU);
        set_color(cr, color);
        let _ = cr.fill();
        cr.arc(x, y, 1.5, 0.0, std::f64::consts::TAU);
        set_color(cr, BG);
        let _ = cr.fill();
    }
    let _ = cr.restore();

    let line_one = match summary.fraction {
        Some(fraction) => format!("{}  ({})", signed_money(summary.delta), percent(fraction)),
        None => signed_money(summary.delta),
    };
    let line_two = format!("{}  →  {}", money(start_value), money(end_value));
    let line_three = format!(
        "{} bars  ·  {}",
        summary.bars,
        format_measure_duration(summary.duration)
    );
    let (w1, _) = painter.measure(&line_one, 10);
    let (w2, _) = painter.measure(&line_two, 10);
    let (w3, _) = painter.measure(&line_three, 10);
    let box_width = f64::from(w1.max(w2).max(w3)) + 20.0;
    let box_height = 52.0;

    let mut box_x = x2 + 12.0;
    if box_x + box_width > layout.plot.right() {
        box_x = x2 - 12.0 - box_width;
    }
    let box_x = box_x.clamp(
        layout.plot.x + 4.0,
        (layout.plot.right() - box_width - 4.0).max(layout.plot.x + 4.0),
    );
    let mut box_y = y2 - box_height - 10.0;
    if box_y < layout.plot.y + 4.0 {
        box_y = y2 + 12.0;
    }
    let box_y = box_y.clamp(
        layout.plot.y + 4.0,
        (layout.plot.bottom() - box_height - 4.0).max(layout.plot.y + 4.0),
    );
    let label_box = Rect {
        x: box_x,
        y: box_y,
        w: box_width,
        h: box_height,
    };
    fill(cr, label_box, (0.075, 0.086, 0.110));
    stroke(cr, label_box, color, 1.0);
    painter.text(
        cr,
        box_x + 10.0,
        box_y + 14.0,
        &line_one,
        color,
        10,
        Align::Left,
    );
    painter.text(
        cr,
        box_x + 10.0,
        box_y + 29.0,
        &line_two,
        TEXT,
        10,
        Align::Left,
    );
    painter.text(
        cr,
        box_x + 10.0,
        box_y + 44.0,
        &line_three,
        DIM,
        10,
        Align::Left,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_crosshair(
    cr: &cairo::Context,
    painter: &Painter,
    layout: &ChartLayout,
    bars: &[alpa_domain::Bar],
    index: usize,
    _global_index: usize,
    state: &AppState,
    mouse_x: f64,
    mouse_y: f64,
) {
    let Some(candle) = layout.candles.get(index) else {
        return;
    };
    let Some(bar) = bars.get(index) else {
        return;
    };

    cr.set_dash(&[3.0, 4.0], 0.0);
    line(
        cr,
        candle.center_x,
        layout.plot.y,
        candle.center_x,
        layout.volume.bottom(),
        CROSS,
        1.0,
    );
    line(
        cr,
        layout.plot.x,
        mouse_y,
        layout.plot.right(),
        mouse_y,
        CROSS,
        1.0,
    );
    cr.set_dash(&[], 0.0);

    tag(
        cr,
        painter,
        layout.plot.right() + 2.0,
        mouse_y,
        &format_price(layout.y_to_price(mouse_y)),
        (0.16, 0.18, 0.22),
        TEXT,
    );

    let time_label = alpa_chart::detailed_time_label(bar.time, state.timeframe);
    let (time_width, _) = painter.measure(&time_label, 10);
    let tag_width = f64::from(time_width) + 14.0;
    let tag_x =
        (candle.center_x - tag_width / 2.0).clamp(layout.plot.x, layout.plot.right() - tag_width);
    fill(
        cr,
        Rect {
            x: tag_x,
            y: layout.volume.bottom() + 3.0,
            w: tag_width,
            h: 18.0,
        },
        (0.16, 0.18, 0.22),
    );
    painter.text(
        cr,
        tag_x + tag_width / 2.0,
        layout.volume.bottom() + 12.0,
        &time_label,
        TEXT,
        10,
        Align::Center,
    );

    let line_one = format!("{} · {}", state.selected, state.timeframe.as_api());
    let line_two = format!(
        "O {}   H {}   L {}   C {}   V {}",
        format_price(alpa_chart::to_f64(bar.open)),
        format_price(alpa_chart::to_f64(bar.high)),
        format_price(alpa_chart::to_f64(bar.low)),
        format_price(alpa_chart::to_f64(bar.close)),
        format_volume(bar.volume)
    );
    let (w1, _) = painter.measure(&line_one, 10);
    let (w2, _) = painter.measure(&line_two, 10);
    let box_width = f64::from(w1.max(w2)) + 22.0;
    let box_height = 40.0;
    fill(
        cr,
        Rect {
            x: layout.plot.x + 8.0,
            y: layout.plot.y + 6.0,
            w: box_width,
            h: box_height,
        },
        (0.075, 0.086, 0.110),
    );
    stroke(
        cr,
        Rect {
            x: layout.plot.x + 8.0,
            y: layout.plot.y + 6.0,
            w: box_width,
            h: box_height,
        },
        GRID,
        1.0,
    );
    painter.text(
        cr,
        layout.plot.x + 18.0,
        layout.plot.y + 17.0,
        &line_one,
        TEXT,
        10,
        Align::Left,
    );
    painter.text(
        cr,
        layout.plot.x + 18.0,
        layout.plot.y + 33.0,
        &line_two,
        TEXT,
        10,
        Align::Left,
    );

    let _ = mouse_x;
}

fn tag(
    cr: &cairo::Context,
    painter: &Painter,
    x: f64,
    y: f64,
    text: &str,
    background: (f64, f64, f64),
    foreground: (f64, f64, f64),
) {
    let height = 18.0;
    fill(
        cr,
        Rect {
            x,
            y: y - height / 2.0,
            w: 72.0,
            h: height,
        },
        background,
    );
    painter.text(
        cr,
        x + 6.0,
        y,
        text,
        contrast_foreground(background, foreground),
        10,
        Align::Left,
    );
}

fn contrast_foreground(background: (f64, f64, f64), fallback: (f64, f64, f64)) -> (f64, f64, f64) {
    let luminance = 0.2126 * background.0 + 0.7152 * background.1 + 0.0722 * background.2;
    if luminance > 0.58 {
        (0.035, 0.055, 0.075)
    } else {
        fallback
    }
}

fn set_color(cr: &cairo::Context, color: (f64, f64, f64)) {
    cr.set_source_rgb(color.0, color.1, color.2);
}

fn fill(cr: &cairo::Context, rect: Rect, color: (f64, f64, f64)) {
    set_color(cr, color);
    cr.rectangle(rect.x, rect.y, rect.w, rect.h);
    let _ = cr.fill();
}

fn fill_alpha(cr: &cairo::Context, rect: Rect, color: (f64, f64, f64), alpha: f64) {
    cr.set_source_rgba(color.0, color.1, color.2, alpha);
    cr.rectangle(rect.x, rect.y, rect.w, rect.h);
    let _ = cr.fill();
}

fn stroke(cr: &cairo::Context, rect: Rect, color: (f64, f64, f64), width: f64) {
    set_color(cr, color);
    cr.set_line_width(width);
    cr.rectangle(rect.x, rect.y, rect.w, rect.h);
    let _ = cr.stroke();
}

fn line(
    cr: &cairo::Context,
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    color: (f64, f64, f64),
    width: f64,
) {
    set_color(cr, color);
    cr.set_line_width(width);
    cr.move_to(x1, y1);
    cr.line_to(x2, y2);
    let _ = cr.stroke();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_clamps_to_the_loaded_data() {
        assert_eq!(zoom_window(600, 0.87, 100), 87);
        assert_eq!(zoom_window(600, 1.15, 100), 100);
        assert_eq!(zoom_window(140, 0.87, 100), 87);
        assert_eq!(zoom_window(5, 0.87, 5), 5);
        assert_eq!(zoom_window(300, 0.87, 0), 300);
    }

    #[test]
    fn zoom_keeps_the_normal_floor_and_ceiling() {
        assert_eq!(zoom_window(20, 0.87, 1_000), 20);
        assert_eq!(zoom_window(20, 1.15, 1_000), 23);
        assert_eq!(zoom_window(590, 1.15, 5_000), MAX_VISIBLE);
    }

    #[test]
    fn axis_drag_scales_around_the_pointer_anchor() {
        let active = AxisDrag {
            lo: 100.0,
            hi: 200.0,
            anchor: 150.0,
        };
        let (lo, hi) = axis_scale_range(active, -50.0, 400.0).expect("range");
        assert!(lo < 150.0 && hi > 150.0);
        assert!(hi - lo < 100.0);

        let (lo, hi) = axis_scale_range(active, 50.0, 400.0).expect("range");
        assert!(hi - lo > 100.0);

        assert!(axis_scale_range(active, f64::NAN, 400.0).is_none());
    }

    #[test]
    fn price_tags_use_dark_text_on_bright_backgrounds() {
        let dark = contrast_foreground((1.0, 1.0, 1.0), (1.0, 1.0, 1.0));
        assert!(dark.0 < 0.1 && dark.1 < 0.1 && dark.2 < 0.1);
        let light = contrast_foreground((0.1, 0.1, 0.1), (0.9, 0.9, 0.9));
        assert!((light.0 - 0.9).abs() < 1e-9);
    }

    #[test]
    fn fit_and_offset_helpers_handle_short_series() {
        assert_eq!(fit_window(260), 260);
        assert_eq!(fit_window(0), MIN_VISIBLE);
        assert_eq!(fit_window(5_000), MAX_VISIBLE);
        assert_eq!(max_offset(260, 260), 0);
        assert_eq!(max_offset(10, 20), 0);
        assert_eq!(max_offset(300, 140), 160);
    }
}
