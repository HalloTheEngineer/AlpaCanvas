//! Equity chart lines, grid, and summary rendering.

use super::{
    accent, benchmark, bg, dim, down, draw_crosshair, draw_measure, fill, grid, line, panel,
    percent, set_color, signed_money, tag, text, up, Align, ChartMode, Painter,
};
use crate::gui::AppState;
use alpa_chart::{equity_layout, money, EquityLayout, Rect};
use gtk4::cairo;
use gtk4::DrawingArea;

pub(crate) fn draw(
    area: &DrawingArea,
    cr: &cairo::Context,
    width: f64,
    height: f64,
    state: &AppState,
) {
    fill(
        cr,
        Rect {
            x: 0.0,
            y: 0.0,
            w: width,
            h: height,
        },
        bg(),
    );

    let painter = Painter::new(area);
    let Some(history) = state.account.equity.as_ref() else {
        draw_empty(cr, &painter, width, height, state);
        return;
    };
    let expected_reporting = if state.equity_view.extended_hours {
        alpa_domain::IntradayReporting::ExtendedHours
    } else {
        alpa_domain::IntradayReporting::MarketHours
    };
    if history.range != state.equity_view.range || history.reporting != expected_reporting {
        draw_empty(cr, &painter, width, height, state);
        return;
    }

    let adjust = state.equity_view.adjust_cashflows;
    let points = history.points_for(adjust);
    let summary = history.summary(adjust);
    let base = summary.base.map(alpa_chart::to_f64);
    let mode = ChartMode {
        percent: state.equity_view.percent_view,
        base,
    };
    let daily = history.timeframe == "1D";
    let benchmark_values = if state.equity_view.benchmark {
        state
            .account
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
        state.equity_view.range,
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
        panel(),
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
        Some(value) if value < 0.0 => down(),
        Some(value) if value > 0.0 => up(),
        _ => accent(),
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

    if let Some((mouse_x, mouse_y)) = state.equity_view.hover {
        if let Some(index) = layout.index_at(mouse_x, mouse_y) {
            draw_crosshair(cr, &painter, &layout, mode, daily, index, line_color);
        }
    }

    draw_measure(cr, &painter, &layout, &points, state);

    if let Some(error) = &state.equity_view.error {
        painter.text(
            cr,
            layout.plot.right() - 8.0,
            layout.plot.bottom() - 10.0,
            error,
            down(),
            9,
            Align::Right,
        );
    }
}

pub(crate) fn draw_empty(
    cr: &cairo::Context,
    painter: &Painter,
    width: f64,
    height: f64,
    state: &AppState,
) {
    if let Some(error) = &state.equity_view.error {
        draw_message(
            cr,
            painter,
            width,
            height,
            "Equity history unavailable",
            error,
        );
    } else if state.equity_view.loading {
        draw_message(
            cr,
            painter,
            width,
            height,
            "Loading equity history…",
            &state.equity_view.range.description(),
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

pub(crate) fn draw_message(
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
        dim(),
        14,
        Align::Center,
    );
    painter.text(
        cr,
        width / 2.0,
        height / 2.0 + 12.0,
        detail,
        dim(),
        11,
        Align::Center,
    );
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_summary(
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
        text(),
        18,
        Align::Left,
    );

    let change_text = match (change, change_pct) {
        (Some(change), Some(pct)) if state.equity_view.percent_view => {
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
    let basis = if state.equity_view.adjust_cashflows {
        "cashflow adj."
    } else {
        "account value"
    };
    let base_text = match base {
        Some(base) => format!(
            "{}  ·  {}  ·  vs {}",
            state.equity_view.range.description(),
            basis,
            money(base)
        ),
        None => format!("{}  ·  {}", state.equity_view.range.description(), basis),
    };
    painter.text(
        cr,
        layout.plot.x + 14.0 + f64::from(width),
        38.0,
        &base_text,
        dim(),
        10,
        Align::Left,
    );
}

pub(crate) fn draw_benchmark_status(
    cr: &cairo::Context,
    painter: &Painter,
    layout: &EquityLayout,
    state: &AppState,
    values: &[Option<f64>],
) {
    if !state.equity_view.benchmark {
        return;
    }
    let has_values = values.iter().any(Option::is_some);
    let (text, color) = if state.account.benchmark_error.is_some() {
        if has_values {
            ("SPY stale", down())
        } else {
            ("SPY unavailable", down())
        }
    } else if state.account.benchmark_loading && !has_values {
        ("SPY loading…", benchmark())
    } else if has_values {
        ("— SPY", benchmark())
    } else {
        ("SPY —", benchmark())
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

pub(crate) fn draw_grid(
    cr: &cairo::Context,
    painter: &Painter,
    layout: &EquityLayout,
    mode: ChartMode,
) {
    for tick in &layout.y_ticks {
        line(
            cr,
            layout.plot.x,
            tick.y,
            layout.plot.right(),
            tick.y,
            grid(),
            1.0,
        );
        let label = mode.axis_label(tick.value);
        painter.text(
            cr,
            layout.plot.right() + 8.0,
            tick.y,
            &label,
            dim(),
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
            grid(),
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
            dim(),
            10,
            align,
        );
    }
}

pub(crate) fn draw_benchmark(cr: &cairo::Context, layout: &EquityLayout, values: &[Option<f64>]) {
    if values.is_empty() {
        return;
    }
    let _ = cr.save();
    cr.rectangle(layout.plot.x, layout.plot.y, layout.plot.w, layout.plot.h);
    cr.clip();
    cr.set_line_width(1.5);
    cr.set_dash(&[5.0, 4.0], 0.0);
    set_color(cr, benchmark());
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

pub(crate) fn draw_baseline(
    cr: &cairo::Context,
    painter: &Painter,
    layout: &EquityLayout,
    mode: ChartMode,
) {
    let Some(base) = mode.base else {
        return;
    };
    let Some(y) = layout.base_y else {
        return;
    };
    cr.set_dash(&[4.0, 4.0], 0.0);
    line(cr, layout.plot.x, y, layout.plot.right(), y, dim(), 1.0);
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
        panel(),
        dim(),
    );
}

pub(crate) fn draw_area(cr: &cairo::Context, layout: &EquityLayout, color: (f64, f64, f64)) {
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

pub(crate) fn draw_line(cr: &cairo::Context, layout: &EquityLayout, color: (f64, f64, f64)) {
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

pub(crate) fn draw_last(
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
