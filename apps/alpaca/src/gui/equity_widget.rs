//! Cairo account-equity renderer and pointer interaction.

use super::AppState;
use alpa_chart::{
    axis_money, equity_detailed_time_label, equity_layout, money, percent, signed_money,
    EquityLayout, Rect,
};
use gtk4::cairo;
use gtk4::prelude::*;
use gtk4::{pango, DrawingArea};
use std::cell::RefCell;
use std::rc::Rc;

const BG: (f64, f64, f64) = (0.043, 0.055, 0.078);
const PANEL: (f64, f64, f64) = (0.067, 0.082, 0.110);
const GRID: (f64, f64, f64) = (0.118, 0.141, 0.180);
const TEXT: (f64, f64, f64) = (0.851, 0.878, 0.918);
const DIM: (f64, f64, f64) = (0.490, 0.529, 0.604);
const UP: (f64, f64, f64) = (0.204, 0.827, 0.600);
const DOWN: (f64, f64, f64) = (0.973, 0.443, 0.443);
const ACCENT: (f64, f64, f64) = (0.176, 0.831, 0.749);
const CROSS: (f64, f64, f64) = (0.780, 0.824, 0.996);
const BENCHMARK: (f64, f64, f64) = (0.560, 0.650, 0.850);

#[derive(Clone, Copy)]
enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy)]
struct ChartMode {
    percent: bool,
    base: Option<f64>,
}

impl ChartMode {
    fn percent_from_base(self, value: f64) -> Option<f64> {
        if !self.percent {
            return None;
        }
        let base = self.base.filter(|base| *base != 0.0)?;
        Some((value / base - 1.0) * 100.0)
    }

    fn label(self, value: f64) -> String {
        match self.percent_from_base(value) {
            Some(pct) => format!("{pct:+.2}%"),
            None => money(value),
        }
    }

    fn axis_label(self, value: f64) -> String {
        match self.percent_from_base(value) {
            Some(pct) => format!("{pct:+.1}%"),
            None => axis_money(value),
        }
    }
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
            state_motion.borrow_mut().equity_hover = Some((x, y));
            area_motion.queue_draw();
        });
        let state_leave = state.clone();
        let area_leave = area.clone();
        motion.connect_leave(move |_| {
            state_leave.borrow_mut().equity_hover = None;
            area_leave.queue_draw();
        });
        area.add_controller(motion);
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

    let painter = Painter::new(area);
    let Some(history) = state.equity.as_ref() else {
        draw_empty(cr, &painter, width, height, state);
        return;
    };
    let expected_reporting = if state.equity_extended_hours {
        alpa_domain::IntradayReporting::ExtendedHours
    } else {
        alpa_domain::IntradayReporting::MarketHours
    };
    if history.range != state.equity_range || history.reporting != expected_reporting {
        draw_empty(cr, &painter, width, height, state);
        return;
    }

    let adjust = state.equity_adjust_cashflows;
    let points = history.points_for(adjust);
    let summary = history.summary(adjust);
    let base = summary.base.map(alpa_chart::to_f64);
    let mode = ChartMode {
        percent: state.equity_percent_view,
        base,
    };
    let daily = history.timeframe == "1D";
    let benchmark_values = if state.equity_benchmark {
        state
            .benchmark
            .as_ref()
            .map(|benchmark| benchmark.normalized_dollars(&points, daily))
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let extra_values = benchmark_values
        .iter()
        .flatten()
        .copied()
        .collect::<Vec<_>>();
    let layout = equity_layout(
        &points,
        base,
        &extra_values,
        width,
        height,
        state.equity_range,
        daily,
    );

    fill(
        cr,
        Rect {
            x: layout.plot.x,
            y: layout.plot.y,
            w: layout.plot.w,
            h: layout.plot.h,
        },
        PANEL,
    );

    if layout.points.is_empty() {
        draw_message(
            cr,
            &painter,
            width,
            height,
            "No equity history for this period",
            "Fund the account or choose a longer range",
        );
        return;
    }

    let change = summary.change.map(alpa_chart::to_f64);
    let change_pct = summary.change_pct.map(alpa_chart::to_f64);
    let line_color = match change {
        Some(value) if value < 0.0 => DOWN,
        Some(value) if value > 0.0 => UP,
        _ => ACCENT,
    };

    draw_summary(
        cr, &painter, &layout, state, &summary, change, change_pct, line_color, base,
    );
    draw_benchmark_status(cr, &painter, &layout, state, &benchmark_values);
    draw_grid(cr, &painter, &layout, mode);
    draw_area(cr, &layout, line_color);
    draw_line(cr, &layout, line_color);
    draw_benchmark(cr, &layout, &benchmark_values);
    draw_baseline(cr, &painter, &layout, mode);
    draw_last(cr, &painter, &layout, line_color, mode);

    if let Some((mouse_x, mouse_y)) = state.equity_hover {
        if let Some(index) = layout.index_at(mouse_x, mouse_y) {
            draw_crosshair(cr, &painter, &layout, mode, daily, index, line_color);
        }
    }

    if let Some(error) = &state.equity_error {
        painter.text(
            cr,
            layout.plot.right() - 8.0,
            layout.plot.bottom() - 10.0,
            error,
            DOWN,
            9,
            Align::Right,
        );
    }
}

fn draw_empty(cr: &cairo::Context, painter: &Painter, width: f64, height: f64, state: &AppState) {
    if let Some(error) = &state.equity_error {
        draw_message(
            cr,
            painter,
            width,
            height,
            "Equity history unavailable",
            error,
        );
    } else if state.equity_loading {
        draw_message(
            cr,
            painter,
            width,
            height,
            "Loading equity history…",
            &state.equity_range.description(),
        );
    } else {
        draw_message(
            cr,
            painter,
            width,
            height,
            "No equity history",
            "Choose a range or open the account",
        );
    }
}

fn draw_message(
    cr: &cairo::Context,
    painter: &Painter,
    width: f64,
    height: f64,
    title: &str,
    detail: &str,
) {
    painter.text(
        cr,
        width / 2.0,
        height / 2.0 - 10.0,
        title,
        DIM,
        14,
        Align::Center,
    );
    painter.text(
        cr,
        width / 2.0,
        height / 2.0 + 12.0,
        detail,
        DIM,
        11,
        Align::Center,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_summary(
    cr: &cairo::Context,
    painter: &Painter,
    layout: &EquityLayout,
    state: &AppState,
    summary: &alpa_domain::PortfolioSummary,
    change: Option<f64>,
    change_pct: Option<f64>,
    color: (f64, f64, f64),
    base: Option<f64>,
) {
    let Some(latest) = summary.latest else {
        return;
    };
    let value = alpa_chart::to_f64(latest);
    painter.text(
        cr,
        layout.plot.x + 4.0,
        18.0,
        &money(value),
        TEXT,
        18,
        Align::Left,
    );

    let change_text = match (change, change_pct) {
        (Some(change), Some(pct)) if state.equity_percent_view => {
            format!("{}  ({})", percent(pct), signed_money(change))
        }
        (Some(change), Some(pct)) => format!("{}  {}", signed_money(change), percent(pct)),
        (Some(change), None) => signed_money(change),
        _ => "no change".to_string(),
    };
    painter.text(
        cr,
        layout.plot.x + 4.0,
        38.0,
        &change_text,
        color,
        11,
        Align::Left,
    );

    let (width, _) = painter.measure(&change_text, 11);
    let basis = if state.equity_adjust_cashflows {
        "cashflow adj."
    } else {
        "account value"
    };
    let base_text = match base {
        Some(base) => format!(
            "{}  ·  {}  ·  vs {}",
            state.equity_range.description(),
            basis,
            money(base)
        ),
        None => format!("{}  ·  {}", state.equity_range.description(), basis),
    };
    painter.text(
        cr,
        layout.plot.x + 14.0 + f64::from(width),
        38.0,
        &base_text,
        DIM,
        10,
        Align::Left,
    );
}

fn draw_benchmark_status(
    cr: &cairo::Context,
    painter: &Painter,
    layout: &EquityLayout,
    state: &AppState,
    values: &[Option<f64>],
) {
    if !state.equity_benchmark {
        return;
    }
    let has_values = values.iter().any(Option::is_some);
    let (text, color) = if state.benchmark_error.is_some() {
        if has_values {
            ("SPY stale", DOWN)
        } else {
            ("SPY unavailable", DOWN)
        }
    } else if state.benchmark_loading && !has_values {
        ("SPY loading…", BENCHMARK)
    } else if has_values {
        ("— SPY", BENCHMARK)
    } else {
        ("SPY —", BENCHMARK)
    };
    painter.text(
        cr,
        layout.plot.right() - 4.0,
        18.0,
        text,
        color,
        10,
        Align::Right,
    );
}

fn draw_grid(cr: &cairo::Context, painter: &Painter, layout: &EquityLayout, mode: ChartMode) {
    for tick in &layout.y_ticks {
        line(
            cr,
            layout.plot.x,
            tick.y,
            layout.plot.right(),
            tick.y,
            GRID,
            1.0,
        );
        let label = mode.axis_label(tick.value);
        painter.text(
            cr,
            layout.plot.right() + 8.0,
            tick.y,
            &label,
            DIM,
            10,
            Align::Left,
        );
    }

    for tick in &layout.x_ticks {
        line(
            cr,
            tick.x,
            layout.plot.y,
            tick.x,
            layout.plot.bottom(),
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
            layout.plot.bottom() + 14.0,
            &tick.label,
            DIM,
            10,
            align,
        );
    }
}

fn draw_benchmark(cr: &cairo::Context, layout: &EquityLayout, values: &[Option<f64>]) {
    if values.is_empty() {
        return;
    }
    let _ = cr.save();
    cr.rectangle(layout.plot.x, layout.plot.y, layout.plot.w, layout.plot.h);
    cr.clip();
    cr.set_line_width(1.5);
    cr.set_dash(&[5.0, 4.0], 0.0);
    set_color(cr, BENCHMARK);
    let mut previous: Option<(f64, f64)> = None;
    for (index, value) in values.iter().enumerate() {
        let Some(value) = value else {
            previous = None;
            continue;
        };
        let Some(point) = layout.points.get(index) else {
            continue;
        };
        let y = layout.value_to_y(*value);
        if let Some((previous_x, previous_y)) = previous {
            cr.move_to(previous_x, previous_y);
            cr.line_to(point.x, y);
            let _ = cr.stroke();
        }
        previous = Some((point.x, y));
    }
    cr.set_dash(&[], 0.0);
    let _ = cr.restore();
}

fn draw_baseline(cr: &cairo::Context, painter: &Painter, layout: &EquityLayout, mode: ChartMode) {
    let Some(base) = mode.base else {
        return;
    };
    let Some(y) = layout.base_y else {
        return;
    };
    cr.set_dash(&[4.0, 4.0], 0.0);
    line(cr, layout.plot.x, y, layout.plot.right(), y, DIM, 1.0);
    cr.set_dash(&[], 0.0);
    tag(
        cr,
        painter,
        layout.plot.x + 4.0,
        (y - 2.0).max(layout.plot.y + 10.0),
        &if mode.percent_from_base(base).is_some() {
            "0.0%".to_string()
        } else {
            format!("base {}", money(base))
        },
        PANEL,
        DIM,
    );
}

fn draw_area(cr: &cairo::Context, layout: &EquityLayout, color: (f64, f64, f64)) {
    let Some(first) = layout.points.first() else {
        return;
    };
    let Some(last) = layout.points.last() else {
        return;
    };
    let _ = cr.save();
    cr.rectangle(layout.plot.x, layout.plot.y, layout.plot.w, layout.plot.h);
    cr.clip();

    cr.move_to(first.x, layout.plot.bottom());
    cr.line_to(first.x, first.y);
    for point in &layout.points {
        cr.line_to(point.x, point.y);
    }
    cr.line_to(last.x, layout.plot.bottom());
    cr.close_path();
    let (r, g, b) = color;
    cr.set_source_rgba(r, g, b, 0.12);
    let _ = cr.fill();

    let _ = cr.restore();
}

fn draw_line(cr: &cairo::Context, layout: &EquityLayout, color: (f64, f64, f64)) {
    let Some(first) = layout.points.first() else {
        return;
    };
    let _ = cr.save();
    cr.rectangle(layout.plot.x, layout.plot.y, layout.plot.w, layout.plot.h);
    cr.clip();

    cr.move_to(first.x, first.y);
    for point in &layout.points {
        cr.line_to(point.x, point.y);
    }
    cr.set_line_width(2.0);
    set_color(cr, color);
    let _ = cr.stroke();
    let _ = cr.restore();
}

fn draw_last(
    cr: &cairo::Context,
    painter: &Painter,
    layout: &EquityLayout,
    color: (f64, f64, f64),
    mode: ChartMode,
) {
    let Some(last) = layout.points.last() else {
        return;
    };
    cr.arc(last.x, last.y, 3.0, 0.0, std::f64::consts::TAU);
    set_color(cr, color);
    let _ = cr.fill();

    let label = mode.label(last.equity);
    tag(
        cr,
        painter,
        layout.plot.right() + 2.0,
        last.y,
        &label,
        color,
        (1.0, 1.0, 1.0),
    );
}

fn draw_crosshair(
    cr: &cairo::Context,
    painter: &Painter,
    layout: &EquityLayout,
    mode: ChartMode,
    daily: bool,
    index: usize,
    color: (f64, f64, f64),
) {
    let Some(point) = layout.points.get(index) else {
        return;
    };
    let change = mode.base.map(|base| point.equity - base);
    let change_pct = mode.base.and_then(|base| {
        if base == 0.0 {
            None
        } else {
            Some((point.equity - base) / base)
        }
    });

    cr.set_dash(&[3.0, 4.0], 0.0);
    line(
        cr,
        point.x,
        layout.plot.y,
        point.x,
        layout.plot.bottom(),
        CROSS,
        1.0,
    );
    line(
        cr,
        layout.plot.x,
        point.y,
        layout.plot.right(),
        point.y,
        CROSS,
        1.0,
    );
    cr.set_dash(&[], 0.0);

    let point_label = mode.label(point.equity);
    tag(
        cr,
        painter,
        layout.plot.right() + 2.0,
        point.y,
        &point_label,
        (0.16, 0.18, 0.22),
        TEXT,
    );

    let time_label = equity_detailed_time_label(point.time, daily);
    let (time_width, _) = painter.measure(&time_label, 10);
    let tag_width = f64::from(time_width) + 14.0;
    let tag_x = (point.x - tag_width / 2.0).clamp(layout.plot.x, layout.plot.right() - tag_width);
    fill(
        cr,
        Rect {
            x: tag_x,
            y: layout.plot.bottom() + 3.0,
            w: tag_width,
            h: 18.0,
        },
        (0.16, 0.18, 0.22),
    );
    painter.text(
        cr,
        tag_x + tag_width / 2.0,
        layout.plot.bottom() + 12.0,
        &time_label,
        TEXT,
        10,
        Align::Center,
    );

    let line_one = match mode.percent_from_base(point.equity) {
        Some(pct) => format!("{pct:+.2}%  {}", money(point.equity)),
        None => money(point.equity),
    };
    let line_two = match (change, change_pct) {
        (Some(change), Some(pct)) => {
            format!("{}  {} since base", signed_money(change), percent(pct))
        }
        _ => "since base".to_string(),
    };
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
        color,
        10,
        Align::Left,
    );

    let _ = index;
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
    let (text_width, _) = painter.measure(text, 10);
    let width = f64::from(text_width) + 12.0;
    fill(
        cr,
        Rect {
            x,
            y: y - height / 2.0,
            w: width,
            h: height,
        },
        background,
    );
    painter.text(cr, x + width / 2.0, y, text, foreground, 10, Align::Center);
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

fn set_color(cr: &cairo::Context, color: (f64, f64, f64)) {
    cr.set_source_rgb(color.0, color.1, color.2);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chart_mode_formats_percent_and_dollar_labels() {
        let mode = ChartMode {
            percent: true,
            base: Some(100.0),
        };
        assert_eq!(mode.label(110.0), "+10.00%");
        assert_eq!(mode.axis_label(110.0), "+10.0%");

        let plain = ChartMode {
            percent: false,
            base: Some(100.0),
        };
        assert_eq!(plain.label(110.0), "$110.00");
        assert_eq!(plain.axis_label(110.0), "$110");

        let zero = ChartMode {
            percent: true,
            base: Some(0.0),
        };
        assert_eq!(zero.label(110.0), "$110.00");
    }
}
