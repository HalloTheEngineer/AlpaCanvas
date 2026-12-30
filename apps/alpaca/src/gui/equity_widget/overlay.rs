//! Equity measure, crosshair, and paint helpers.

use super::{
    bg, cross, dim, down, grid, money, percent, signed_money, text, up, Align, ChartMode, Painter,
    Rect,
};
use crate::gui::AppState;
use alpa_chart::{
    equity_detailed_time_label, format_measure_duration, summarize_measure, EquityLayout,
    MeasurePoint, MeasureSummary,
};
use gtk4::cairo;

pub(crate) fn draw_measure(
    cr: &cairo::Context,
    painter: &Painter,
    layout: &EquityLayout,
    points: &[alpa_domain::EquityPoint],
    state: &AppState,
) {
    let Some(measure) = state.viewport.measure else {
        return;
    };
    let Some(start_index) = points
        .iter()
        .position(|point| point.time == measure.start.time)
    else {
        return;
    };
    let (end_index, end_value, preview) = if let Some(end) = measure.end {
        let Some(index) = points.iter().position(|point| point.time == end.time) else {
            return;
        };
        (index, end.value, false)
    } else {
        let Some((mouse_x, mouse_y)) = state.equity_view.hover else {
            return;
        };
        if !layout.plot.contains(mouse_x, mouse_y) {
            return;
        }
        let Some(index) = layout.index_at(mouse_x, mouse_y) else {
            return;
        };
        (index, layout.y_to_value(mouse_y), true)
    };
    let (Some(start_plot), Some(end_plot)) =
        (layout.points.get(start_index), layout.points.get(end_index))
    else {
        return;
    };

    let start_value = measure.start.value;
    let y1 = layout.value_to_y(start_value);
    let y2 = layout.value_to_y(end_value);
    let x1 = start_plot.x;
    let x2 = end_plot.x;
    if !layout.plot.contains(x1, y1) || !layout.plot.contains(x2, y2) {
        return;
    }

    let summary: MeasureSummary = summarize_measure(
        measure.start,
        MeasurePoint {
            time: points[end_index].time,
            value: end_value,
        },
        end_index.abs_diff(start_index) + 1,
    );
    let color = if summary.up { up() } else { down() };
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
        set_color(cr, bg());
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
        text(),
        10,
        Align::Left,
    );
    painter.text(
        cr,
        box_x + 10.0,
        box_y + 44.0,
        &line_three,
        dim(),
        10,
        Align::Left,
    );
}

pub(crate) fn draw_crosshair(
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
        cross(),
        1.0,
    );
    line(
        cr,
        layout.plot.x,
        point.y,
        layout.plot.right(),
        point.y,
        cross(),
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
        text(),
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
        text(),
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
        grid(),
        1.0,
    );
    painter.text(
        cr,
        layout.plot.x + 18.0,
        layout.plot.y + 17.0,
        &line_one,
        text(),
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

pub(crate) fn tag(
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
    painter.text(
        cr,
        x + width / 2.0,
        y,
        text,
        contrast_foreground(background, foreground),
        10,
        Align::Center,
    );
}

pub(crate) fn contrast_foreground(
    background: (f64, f64, f64),
    fallback: (f64, f64, f64),
) -> (f64, f64, f64) {
    let luminance = 0.2126 * background.0 + 0.7152 * background.1 + 0.0722 * background.2;
    if luminance > 0.58 {
        (0.035, 0.055, 0.075)
    } else {
        fallback
    }
}

pub(crate) fn fill(cr: &cairo::Context, rect: Rect, color: (f64, f64, f64)) {
    set_color(cr, color);
    cr.rectangle(rect.x, rect.y, rect.w, rect.h);
    let _ = cr.fill();
}

pub(crate) fn fill_alpha(cr: &cairo::Context, rect: Rect, color: (f64, f64, f64), alpha: f64) {
    cr.set_source_rgba(color.0, color.1, color.2, alpha);
    cr.rectangle(rect.x, rect.y, rect.w, rect.h);
    let _ = cr.fill();
}

pub(crate) fn stroke(cr: &cairo::Context, rect: Rect, color: (f64, f64, f64), width: f64) {
    set_color(cr, color);
    cr.set_line_width(width);
    cr.rectangle(rect.x, rect.y, rect.w, rect.h);
    let _ = cr.stroke();
}

pub(crate) fn line(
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

pub(crate) fn set_color(cr: &cairo::Context, color: (f64, f64, f64)) {
    cr.set_source_rgb(color.0, color.1, color.2);
}
