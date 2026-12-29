//! Drawings, position levels, measure, and crosshair overlays.

use super::{
    bg, cross, dim, down, draw_selected, drawing_bounds, drawing_color, drawing_geometry,
    drawing_xy, fill, fill_alpha, grid, line, money, percent, price_point_contains, set_color,
    signed_money, slot_of_time, slot_time, stroke, tag, text, up, x_at_time, Align, ChartLayout,
    Drawing, DrawingGeometry, DrawingKind, DrawingPoint, DrawingStyle, HoverSlot, Painter, Rect,
    SeriesClock, View,
};
use super::{fibonacci_y, level_price};
use crate::gui::AppState;
use alpa_chart::{
    format_measure_duration, format_price, summarize_measure, MeasurePoint, MeasureSummary,
};
use gtk4::cairo;

use crate::gui::theme;
use alpa_theme::Token;

pub(crate) fn draw_drawings(
    cr: &cairo::Context,
    painter: &Painter,
    layout: &ChartLayout,
    bars: &[alpa_domain::Bar],
    state: &AppState,
) {
    for (index, drawing) in state
        .drawings
        .store
        .get(&state.selection.symbol, state.selection.timeframe)
        .iter()
        .enumerate()
    {
        let Some(geometry) = drawing_geometry(drawing, bars, layout, SeriesClock::for_state(state))
        else {
            continue;
        };
        let selected = state.drawings.selected == Some(index);
        let color = drawing_color(drawing.kind, drawing.style);
        draw_drawing(cr, painter, layout, drawing, geometry, color, selected, 1.0);
    }

    let Some(draft) = state.drawings.draft.as_ref() else {
        return;
    };
    let clock = SeriesClock::for_state(state);
    let Some((start_x, start_y)) = drawing_xy(draft.start, bars, layout, clock) else {
        return;
    };
    let end = state
        .viewport
        .hover
        .filter(|(x, y)| drawing_bounds(layout).contains(*x, *y))
        .and_then(|(x, y)| {
            let index = layout.global_bar_index_at(x)?;
            let slot = layout.slot_at_x(x)?;
            Some((
                layout.slot_center_x(slot),
                DrawingPoint {
                    time: slot_time(bars, clock, index)?,
                    price: layout.y_to_price_extended(y),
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
pub(crate) fn draw_drawing(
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
    let handle_color = if selected { draw_selected() } else { color };
    match drawing.kind {
        DrawingKind::Horizontal => {
            if selected {
                cr.set_source_rgba(
                    draw_selected().0,
                    draw_selected().1,
                    draw_selected().2,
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
                    draw_handle(cr, x, y, draw_selected(), true);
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
                    draw_handle(cr, x, y, draw_selected(), true);
                }
            }
        }
    }
}

pub(crate) fn set_drawing_dash(cr: &cairo::Context, dashed: bool) {
    if dashed {
        cr.set_dash(&[6.0, 4.0], 0.0);
    } else {
        cr.set_dash(&[], 0.0);
    }
}

pub(crate) fn draw_handle(
    cr: &cairo::Context,
    x: f64,
    y: f64,
    color: (f64, f64, f64),
    selected: bool,
) {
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
        set_color(cr, bg());
        let _ = cr.fill();
    }
}

pub(crate) fn draw_drawing_badge(
    cr: &cairo::Context,
    painter: &Painter,
    layout: &ChartLayout,
    state: &AppState,
) {
    let Some(kind) = state.drawings.tool.kind() else {
        return;
    };
    let text = if state.drawings.draft.is_some() {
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
    fill(cr, rect, theme::rgb(Token::Panel2));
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

pub(crate) fn draw_measure(
    cr: &cairo::Context,
    painter: &Painter,
    layout: &ChartLayout,
    bars: &[alpa_domain::Bar],
    state: &AppState,
) {
    let Some(measure) = state.viewport.measure else {
        return;
    };
    let clock = SeriesClock::for_state(state);
    let Some(start_index) = slot_of_time(bars, clock, measure.start.time) else {
        return;
    };
    let (end_index, end_value, preview) = if let Some(end) = measure.end {
        let Some(index) = slot_of_time(bars, clock, end.time) else {
            return;
        };
        (index, end.value, false)
    } else {
        let Some((mouse_x, mouse_y)) = state.viewport.hover else {
            return;
        };
        if !price_point_contains(layout, mouse_x, mouse_y) {
            return;
        }
        let Some(index) = layout.global_bar_index_at(mouse_x) else {
            return;
        };
        (index, layout.y_to_price(mouse_y), true)
    };
    let (Some(x1), Some(x2)) = (
        x_at_time(bars, layout, clock, measure.start.time),
        slot_time(bars, clock, end_index).and_then(|time| x_at_time(bars, layout, clock, time)),
    ) else {
        return;
    };

    let start_value = measure.start.value;
    let y1 = layout.price_to_y(start_value);
    let y2 = layout.price_to_y(end_value);
    if !price_point_contains(layout, x1, y1) || !price_point_contains(layout, x2, y2) {
        return;
    }

    let summary: MeasureSummary = summarize_measure(
        measure.start,
        MeasurePoint {
            time: slot_time(bars, clock, end_index).unwrap_or(measure.start.time),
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
    fill(cr, label_box, theme::rgb(Token::Panel2));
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

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_crosshair(
    cr: &cairo::Context,
    painter: &Painter,
    layout: &ChartLayout,
    bars: &[alpa_domain::Bar],
    all: &[alpa_domain::Bar],
    presentation_all: &[alpa_domain::Bar],
    view: &View,
    hover: &HoverSlot,
    state: &AppState,
    mouse_x: f64,
    mouse_y: f64,
    bottom: f64,
    legend_offset: f64,
) {
    let bar = hover.bar.and_then(|index| bars.get(index));
    cr.set_dash(&[3.0, 4.0], 0.0);
    line(cr, hover.x, layout.plot.y, hover.x, bottom, cross(), 1.0);
    if price_point_contains(layout, mouse_x, mouse_y) {
        line(
            cr,
            layout.plot.x,
            mouse_y,
            layout.plot.right(),
            mouse_y,
            cross(),
            1.0,
        );
    }
    cr.set_dash(&[], 0.0);

    if price_point_contains(layout, mouse_x, mouse_y) {
        tag(
            cr,
            painter,
            layout.plot.right() + 2.0,
            mouse_y,
            &format_price(layout.y_to_price(mouse_y)),
            theme::rgb(Token::Panel2),
            text(),
        );
    }

    // Blank padding slots still show the extrapolated time, without an
    // OHLC summary because there is no bar there yet.
    let time_label = alpa_chart::detailed_time_label(hover.time, state.selection.timeframe);
    let (time_width, _) = painter.measure(&time_label, 10);
    let tag_width = f64::from(time_width) + 14.0;
    let tag_x = (hover.x - tag_width / 2.0).clamp(layout.plot.x, layout.plot.right() - tag_width);
    fill(
        cr,
        Rect {
            x: tag_x,
            y: layout.volume.bottom() + 3.0,
            w: tag_width,
            h: 18.0,
        },
        theme::rgb(Token::Panel2),
    );
    painter.text(
        cr,
        tag_x + tag_width / 2.0,
        layout.volume.bottom() + 12.0,
        &time_label,
        text(),
        10,
        Align::Center,
    );

    let Some(bar) = bar else {
        return;
    };
    let profile_line = if price_point_contains(layout, mouse_x, mouse_y) {
        super::volume_profile::crosshair_line(state, all, view, layout, layout.y_to_price(mouse_y))
    } else {
        None
    };
    let line_one = format!(
        "{} · {}",
        state.selection.symbol,
        state.selection.timeframe.as_api()
    );
    let ha_bar = hover
        .bar
        .and_then(|index| presentation_all.get(view.start + index));
    let (line_two, raw_line) =
        super::crosshair::ohlc_lines(state.chart_prefs.style.candle, bar, ha_bar);
    let (w1, _) = painter.measure(&line_one, 10);
    let (w2, _) = painter.measure(&line_two, 10);
    let raw_width = raw_line
        .as_ref()
        .map(|line| painter.measure(line, 10).0)
        .unwrap_or(0);
    let profile_width = profile_line
        .as_ref()
        .map(|line| painter.measure(line, 10).0)
        .unwrap_or(0);
    // A hovered bar with an earnings event names the quarter and its source in
    // the same box as OHLC, so the marker has details without a second panel.
    let event_line =
        state
            .chart_events
            .event_for_bar(&state.selection.symbol, state.selection.timeframe, bar);
    let event_width = event_line
        .as_ref()
        .map(|line| painter.measure(line, 10).0)
        .unwrap_or(0);
    let box_width = f64::from(
        w1.max(w2)
            .max(raw_width)
            .max(profile_width)
            .max(event_width),
    ) + 22.0;
    let extra_lines = usize::from(raw_line.is_some())
        + usize::from(profile_line.is_some())
        + usize::from(event_line.is_some());
    let box_height = 40.0 + extra_lines as f64 * 15.0;
    let has_raw_line = raw_line.is_some();
    let box_y = (layout.plot.y + 6.0 + legend_offset)
        .min((layout.plot.bottom() - box_height - 4.0).max(layout.plot.y + 6.0));
    fill(
        cr,
        Rect {
            x: layout.plot.x + 8.0,
            y: box_y,
            w: box_width,
            h: box_height,
        },
        theme::rgb(Token::Panel2),
    );
    stroke(
        cr,
        Rect {
            x: layout.plot.x + 8.0,
            y: box_y,
            w: box_width,
            h: box_height,
        },
        grid(),
        1.0,
    );
    painter.text(
        cr,
        layout.plot.x + 18.0,
        box_y + 11.0,
        &line_one,
        text(),
        10,
        Align::Left,
    );
    painter.text(
        cr,
        layout.plot.x + 18.0,
        box_y + 27.0,
        &line_two,
        text(),
        10,
        Align::Left,
    );
    if let Some(line) = raw_line {
        painter.text(
            cr,
            layout.plot.x + 18.0,
            box_y + 43.0,
            &line,
            dim(),
            10,
            Align::Left,
        );
    }
    let profile_offset = if has_raw_line { 15.0 } else { 0.0 };
    if let Some(line) = profile_line.as_ref() {
        painter.text(
            cr,
            layout.plot.x + 18.0,
            box_y + 43.0 + profile_offset,
            line,
            theme::rgb(Token::AccentBright),
            10,
            Align::Left,
        );
    }
    if let Some(line) = event_line.as_ref() {
        painter.text(
            cr,
            layout.plot.x + 18.0,
            box_y + 43.0 + profile_offset + if profile_line.is_some() { 15.0 } else { 0.0 },
            line,
            theme::rgb(Token::Warning),
            10,
            Align::Left,
        );
    }

    let _ = mouse_x;
}
