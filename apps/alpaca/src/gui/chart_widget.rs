//! Cairo candlestick renderer and pointer interaction.

use super::AppState;
use alpa_chart::{format_price, format_volume, ChartLayout, Rect};
use alpa_domain::Timeframe;
use gtk4::cairo;
use gtk4::prelude::*;
use gtk4::{glib, pango, DrawingArea};
use std::cell::RefCell;
use std::rc::Rc;

const BG: (f64, f64, f64) = (0.043, 0.055, 0.078);
const PANEL: (f64, f64, f64) = (0.067, 0.082, 0.110);
const GRID: (f64, f64, f64) = (0.118, 0.141, 0.180);
const TEXT: (f64, f64, f64) = (0.851, 0.878, 0.918);
const DIM: (f64, f64, f64) = (0.490, 0.529, 0.604);
const UP: (f64, f64, f64) = (0.204, 0.827, 0.600);
const DOWN: (f64, f64, f64) = (0.973, 0.443, 0.443);
const CROSS: (f64, f64, f64) = (0.780, 0.824, 0.996);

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

pub fn build(state: Rc<RefCell<AppState>>) -> DrawingArea {
    let area = DrawingArea::new();
    area.set_hexpand(true);
    area.set_vexpand(true);
    area.set_height_request(240);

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
            state_motion.borrow_mut().hover = Some((x, y));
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
            state.visible = ((state.visible as f64 * factor).round() as usize).clamp(20, 600);
            let key = (state.selected.clone(), state.timeframe);
            let len = state.bars.get(&key).map(Vec::len).unwrap_or(0);
            state.offset = state.offset.min(len.saturating_sub(state.visible.min(len)));
            drop(state);
            area_scroll.queue_draw();
            glib::Propagation::Proceed
        });
        area.add_controller(scroll);
    }

    {
        let state = state.clone();
        let area_drag = area.clone();
        let origin = Rc::new(std::cell::Cell::new((0.0_f64, 0_usize)));
        let drag = gtk4::GestureDrag::new();
        let origin_begin = origin.clone();
        let state_begin = state.clone();
        drag.connect_drag_begin(move |_, x, _| {
            origin_begin.set((x, state_begin.borrow().offset));
        });
        drag.connect_drag_update(move |_, dx, _| {
            let (_, start_offset) = origin.get();
            let mut state = state.borrow_mut();
            let key = (state.selected.clone(), state.timeframe);
            let len = state.bars.get(&key).map(Vec::len).unwrap_or(0);
            let slot = ((area_drag.width() as f64 - 86.0).max(40.0) / state.visible.max(10) as f64)
                .max(1.0);
            let delta = (dx / slot).round() as isize;
            let max_offset = len.saturating_sub(state.visible.min(len));
            let offset = (start_offset as isize + delta).clamp(0, max_offset as isize);
            state.offset = offset as usize;
            drop(state);
            area_drag.queue_draw();
        });
        area.add_controller(drag);
    }

    area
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

    let layout = alpa_chart::layout(bars, width, height, state.timeframe);
    let painter = Painter::new(area);

    draw_grid(cr, &painter, &layout);
    draw_candles(cr, &layout);
    draw_last_price(cr, &painter, &layout, bars, state.timeframe);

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
    painter.text(cr, x + 6.0, y, text, foreground, 10, Align::Left);
}

fn set_color(cr: &cairo::Context, color: (f64, f64, f64)) {
    cr.set_source_rgb(color.0, color.1, color.2);
}

fn fill(cr: &cairo::Context, rect: Rect, color: (f64, f64, f64)) {
    set_color(cr, color);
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
