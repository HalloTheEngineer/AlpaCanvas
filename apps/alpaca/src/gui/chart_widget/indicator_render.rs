//! Indicator overlays, separate panes, and their legends.

use super::{
    dim, down, fill, fill_alpha, grid, indicator_color, line, named_color, panel, resolve_paint,
    stroke, text, up, Align, ChartLayout, Painter, Rect,
};
use crate::gui::{theme, AppState};
use alpa_chart::{format_price, format_volume};
use alpa_domain::Bar;
use alpa_theme::Token;
use gtk4::cairo;

use super::indicator_cache::with_outputs;
use super::script_objects::{draw_objects, object_points};
use alpa_indicators::{
    FillValues, HLineStyle, IndicatorConfig, LineRole, LineStyle, MarkerLocation, Output, Pane,
    PlotStyle, ShapeStyle,
};

#[derive(Clone, Copy)]
pub(crate) struct Canvas<'a> {
    pub(crate) cr: &'a cairo::Context,
    pub(crate) painter: &'a Painter,
}

#[derive(Clone, Copy)]
pub(crate) struct SeriesView<'a> {
    pub(crate) layout: &'a ChartLayout,
    pub(crate) start: usize,
    pub(crate) data_len: usize,
    pub(crate) pad_start: f64,
}

impl SeriesView<'_> {
    fn x(&self, local: usize) -> f64 {
        self.layout.plot.x
            + (self.pad_start + local as f64) * self.layout.slot
            + self.layout.slot / 2.0
    }

    /// Screen x for a fractional bar index in the full series. Values outside
    /// the visible window still map, so the caller's clip decides what is
    /// drawn.
    pub(super) fn xf(&self, bar: f64) -> f64 {
        self.x_at(bar - self.start as f64)
    }

    fn x_at(&self, local: f64) -> f64 {
        self.layout.plot.x + (self.pad_start + local) * self.layout.slot + self.layout.slot / 2.0
    }
}

/// Map each output line to its PLOTS row. Marker and shape lines return
/// `None`: they are not editable plots and must not shift the next index.
fn plot_indices(output: &Output) -> Vec<Option<usize>> {
    let mut next = 0;
    output
        .lines
        .iter()
        .map(|line| {
            if matches!(line.style, LineStyle::Shape(_)) {
                None
            } else {
                let index = next;
                next += 1;
                Some(index)
            }
        })
        .collect()
}

pub(crate) fn draw_backgrounds(cr: &cairo::Context, stack: &alpa_chart::PaneStack) {
    for pane in &stack.panes {
        fill(cr, *pane, panel());
        stroke(cr, *pane, theme::rgb(Token::Border), 1.0);
    }
}

pub(crate) fn draw_indicator_series(
    canvas: Canvas<'_>,
    view: SeriesView<'_>,
    stack: &alpa_chart::PaneStack,
    all: &[Bar],
    state: &AppState,
    hover: Option<usize>,
) {
    if state.settings.indicators.is_empty() {
        return;
    }
    with_outputs(state, all, |outputs| {
        let mut pane_index = 0;
        let mut overlay_legend = Vec::new();
        for (index, config) in state.settings.indicators.iter().enumerate() {
            let Some(output) = outputs.get(index) else {
                continue;
            };
            if !config.visible {
                continue;
            }
            match config.pane() {
                Pane::Overlay => {
                    draw_overlay(canvas, view, all, config, output, index);
                    overlay_legend.push(legend_text(config, output, view, hover));
                }
                Pane::Separate => {
                    let Some(pane) = stack.panes.get(pane_index) else {
                        continue;
                    };
                    pane_index += 1;
                    draw_pane(canvas, view, *pane, config, output, hover, index);
                }
            }
        }
        if !overlay_legend.is_empty() {
            draw_overlay_legend(canvas.cr, canvas.painter, view.layout, &overlay_legend);
        }
    });
}

fn draw_overlay(
    canvas: Canvas<'_>,
    view: SeriesView<'_>,
    bars: &[Bar],
    config: &IndicatorConfig,
    output: &Output,
    index: usize,
) {
    let cr = canvas.cr;
    let layout = view.layout;
    let base = indicator_color(config, index);
    let map = |value| layout.price_to_y(value);
    let _ = cr.save();
    cr.rectangle(layout.plot.x, layout.plot.y, layout.plot.w, layout.plot.h);
    cr.clip();
    for fill in &output.fills {
        draw_fill(cr, view, fill, fill_color(fill, base), map);
    }
    let plots = plot_indices(output);
    for (position, line) in output.lines.iter().enumerate() {
        if let LineStyle::Level(style) = line.style {
            let Some(plot) = plots[position] else {
                continue;
            };
            let Some(paint) = resolve_paint(config, line, plot, base, index) else {
                continue;
            };
            draw_level(
                cr,
                layout.plot.x,
                layout.plot.right(),
                map(line.values.first().copied().flatten().unwrap_or(0.0)),
                paint.color,
                paint.width,
                style,
            );
        }
    }
    for (position, line) in output.lines.iter().enumerate() {
        let plot = plots[position].unwrap_or(usize::MAX);
        let Some(paint) = resolve_paint(config, line, plot, base, index) else {
            continue;
        };
        let (color, alpha, width) = (paint.color, paint.alpha, paint.width);
        match line.style {
            LineStyle::Plot(PlotStyle::Line) => {
                draw_values(cr, view, &line.values, color, alpha, width, map);
            }
            LineStyle::Plot(PlotStyle::StepLine) => {
                draw_step_values(cr, view, &line.values, color, alpha, width, map);
            }
            LineStyle::Plot(PlotStyle::Histogram) => {
                draw_histogram(cr, view, &line.values, map, Some(color));
            }
            LineStyle::Plot(PlotStyle::Cross) => {
                draw_marks(cr, view, &line.values, color, width, MarkKind::Cross, map);
            }
            LineStyle::Plot(PlotStyle::Circles) => {
                draw_marks(cr, view, &line.values, color, width, MarkKind::Circle, map);
            }
            LineStyle::Shape(shape) => {
                draw_shapes(cr, view, bars, &line.values, shape, line.location, color);
            }
            LineStyle::Level(_) => {}
        }
    }
    draw_objects(canvas, view, &output.objects, map, base);
    let _ = cr.restore();
}

fn draw_pane(
    canvas: Canvas<'_>,
    view: SeriesView<'_>,
    pane: Rect,
    config: &IndicatorConfig,
    output: &Output,
    hover: Option<usize>,
    index: usize,
) {
    let cr = canvas.cr;
    let painter = canvas.painter;
    let (lo, hi) = pane_range(output, view.start, view.data_len, config);
    let map = |value: f64| {
        if hi <= lo {
            pane.y + pane.h / 2.0
        } else {
            pane.y + (hi - value) / (hi - lo) * pane.h
        }
    };
    let base = indicator_color(config, index);
    let _ = cr.save();
    cr.rectangle(pane.x, pane.y, pane.w, pane.h);
    cr.clip();
    for fill in &output.fills {
        draw_fill(cr, view, fill, fill_color(fill, base), map);
    }
    let plots = plot_indices(output);
    for (position, line) in output.lines.iter().enumerate() {
        if let LineStyle::Level(style) = line.style {
            let Some(plot) = plots[position] else {
                continue;
            };
            let Some(paint) = resolve_paint(config, line, plot, base, index) else {
                continue;
            };
            let value = line.values.first().copied().flatten().unwrap_or(0.0);
            draw_level(
                cr,
                pane.x,
                pane.right(),
                map(value),
                paint.color,
                paint.width,
                style,
            );
        }
    }

    if config.params.kind() == alpa_indicators::IndicatorKind::Macd {
        let zero = map(0.0);
        line(cr, pane.x, zero, pane.right(), zero, grid(), 1.0);
    }
    if config.params.kind() == alpa_indicators::IndicatorKind::Rsi {
        for value in [30.0, 70.0] {
            let y = map(value);
            cr.set_dash(&[3.0, 4.0], 0.0);
            line(cr, pane.x, y, pane.right(), y, grid(), 1.0);
            cr.set_dash(&[], 0.0);
        }
    }

    for (position, line) in output.lines.iter().enumerate() {
        let plot = plots[position].unwrap_or(usize::MAX);
        let style = config.plots.get(plot);
        if style.and_then(|style| style.visible) == Some(false) {
            continue;
        }
        let explicit = style.and_then(|style| style.color.as_deref());
        if matches!(line.role, LineRole::Histogram) && explicit.is_none() {
            draw_histogram(cr, view, &line.values, map, None);
            continue;
        }
        let Some(paint) = resolve_paint(config, line, plot, base, index) else {
            continue;
        };
        let (color, width) = (paint.color, paint.width);
        match line.style {
            LineStyle::Plot(PlotStyle::Line) => {
                draw_values(cr, view, &line.values, color, 1.0, width, map);
            }
            LineStyle::Plot(PlotStyle::StepLine) => {
                draw_step_values(cr, view, &line.values, color, 1.0, width, map);
            }
            LineStyle::Plot(PlotStyle::Histogram) => {
                draw_histogram(cr, view, &line.values, map, Some(color));
            }
            LineStyle::Plot(PlotStyle::Cross) => {
                draw_marks(cr, view, &line.values, color, width, MarkKind::Cross, map);
            }
            LineStyle::Plot(PlotStyle::Circles) => {
                draw_marks(cr, view, &line.values, color, width, MarkKind::Circle, map);
            }
            LineStyle::Shape(_) => {}
            LineStyle::Level(_) => {}
        }
    }
    draw_objects(canvas, view, &output.objects, map, base);
    let _ = cr.restore();

    let (label, color) = (legend_text(config, output, view, hover), base);
    painter.text(
        cr,
        pane.x + 6.0,
        pane.y + 12.0,
        &label,
        color,
        9,
        Align::Left,
    );
    painter.text(
        cr,
        pane.right() + 6.0,
        pane.y + 10.0,
        &value_label(config, hi),
        dim(),
        8,
        Align::Left,
    );
    painter.text(
        cr,
        pane.right() + 6.0,
        pane.bottom() - 2.0,
        &value_label(config, lo),
        dim(),
        8,
        Align::Left,
    );
}

/// Raw range of one indicator's visible values, ignoring hidden plots.
///
/// Overlay indicators feed this into the price range so a cloud or a band that
/// reaches past the candles is not clipped at the pane edge.
pub(crate) fn visible_bounds(
    output: &Output,
    config: &IndicatorConfig,
    start: usize,
    visible: usize,
) -> Option<(f64, f64)> {
    let length = output
        .lines
        .iter()
        .map(|line| line.values.len())
        .chain(
            output
                .fills
                .iter()
                .map(|fill| fill.upper.len().max(fill.lower.len())),
        )
        .max()
        .unwrap_or(0);
    let end = (start + visible).min(length);
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    let plots = plot_indices(output);
    for (position, line) in output.lines.iter().enumerate() {
        // Marker shapes carry a signal (1.0) rather than a price; they are
        // anchored at the bar's high or low and must not set the range.
        if matches!(line.style, LineStyle::Shape(_)) {
            continue;
        }
        if let Some(plot) = plots[position] {
            if config.plots.get(plot).and_then(|style| style.visible) == Some(false) {
                continue;
            }
        }
        for value in line.values[start.min(end)..end].iter().flatten() {
            lo = lo.min(*value);
            hi = hi.max(*value);
        }
    }
    for fill in &output.fills {
        for values in [&fill.upper, &fill.lower] {
            let from = start.min(end).min(values.len());
            let to = end.min(values.len());
            for value in values[from..to].iter().flatten() {
                lo = lo.min(*value);
                hi = hi.max(*value);
            }
        }
    }
    for point in object_points(&output.objects)
        .filter(|point| point.0 >= start as f64 && point.0 < (start + visible) as f64)
    {
        lo = lo.min(point.1);
        hi = hi.max(point.1);
    }
    (lo.is_finite() && hi.is_finite()).then_some((lo, hi))
}

fn pane_range(
    output: &Output,
    start: usize,
    visible: usize,
    config: &IndicatorConfig,
) -> (f64, f64) {
    if let Some((lo, hi)) = output.range {
        return (lo, hi);
    }
    let Some((mut lo, mut hi)) = visible_bounds(output, config, start, visible) else {
        return (0.0, 1.0);
    };
    if config.params.kind() == alpa_indicators::IndicatorKind::Macd {
        lo = lo.min(0.0);
        hi = hi.max(0.0);
    }
    let span = (hi - lo).abs().max(hi.abs() * 0.0001).max(0.0001);
    (lo - span * 0.08, hi + span * 0.08)
}

fn draw_values(
    cr: &cairo::Context,
    view: SeriesView<'_>,
    values: &[Option<f64>],
    color: (f64, f64, f64),
    alpha: f64,
    width: f64,
    map: impl Fn(f64) -> f64,
) {
    cr.set_source_rgba(color.0, color.1, color.2, alpha);
    cr.set_line_width(width.max(0.5));
    let mut drawing = false;
    for local in 0..view.data_len {
        let global = view.start + local;
        let Some(value) = values.get(global).copied().flatten() else {
            drawing = false;
            continue;
        };
        let x = view.x(local);
        let y = map(value);
        if drawing {
            cr.line_to(x, y);
        } else {
            cr.move_to(x, y);
            drawing = true;
        }
    }
    let _ = cr.stroke();
}

fn draw_step_values(
    cr: &cairo::Context,
    view: SeriesView<'_>,
    values: &[Option<f64>],
    color: (f64, f64, f64),
    alpha: f64,
    width: f64,
    map: impl Fn(f64) -> f64,
) {
    cr.set_source_rgba(color.0, color.1, color.2, alpha);
    cr.set_line_width(width.max(0.5));
    let mut previous = None;
    for local in 0..view.data_len {
        let global = view.start + local;
        let Some(value) = values.get(global).copied().flatten() else {
            previous = None;
            continue;
        };
        let x = view.x(local);
        let y = map(value);
        if let Some(previous) = previous {
            cr.line_to(x, previous);
            cr.line_to(x, y);
        } else {
            cr.move_to(x, y);
        }
        previous = Some(y);
    }
    let _ = cr.stroke();
}

fn draw_fill(
    cr: &cairo::Context,
    view: SeriesView<'_>,
    fill: &FillValues,
    color: (f64, f64, f64),
    map: impl Fn(f64) -> f64,
) {
    cr.set_source_rgba(color.0, color.1, color.2, 0.16);
    let mut segment = Vec::new();
    for local in 0..view.data_len {
        let global = view.start + local;
        let present = fill
            .upper
            .get(global)
            .copied()
            .flatten()
            .zip(fill.lower.get(global).copied().flatten())
            .is_some();
        if present {
            segment.push(local);
        } else {
            fill_segment(cr, view, fill, &segment, &map);
            segment.clear();
        }
    }
    fill_segment(cr, view, fill, &segment, &map);
}

fn fill_segment(
    cr: &cairo::Context,
    view: SeriesView<'_>,
    fill: &FillValues,
    segment: &[usize],
    map: &impl Fn(f64) -> f64,
) {
    if segment.len() < 2 {
        return;
    }
    cr.new_path();
    for (position, local) in segment.iter().copied().enumerate() {
        let upper = fill.upper[view.start + local].unwrap_or(0.0);
        let x = view.x(local);
        let y = map(upper);
        if position == 0 {
            cr.move_to(x, y);
        } else {
            cr.line_to(x, y);
        }
    }
    for local in segment.iter().rev().copied() {
        let lower = fill.lower[view.start + local].unwrap_or(0.0);
        cr.line_to(view.x(local), map(lower));
    }
    cr.close_path();
    let _ = cr.fill();
}

fn draw_level(
    cr: &cairo::Context,
    from: f64,
    to: f64,
    y: f64,
    color: (f64, f64, f64),
    width: f64,
    style: HLineStyle,
) {
    cr.set_source_rgba(color.0, color.1, color.2, 1.0);
    cr.set_line_width(width.max(0.5));
    let dash: &[f64] = match style {
        HLineStyle::Solid => &[],
        HLineStyle::Dashed => &[8.0, 5.0],
        HLineStyle::Dotted => &[2.0, 4.0],
    };
    cr.set_dash(dash, 0.0);
    cr.new_path();
    cr.move_to(from, y);
    cr.line_to(to, y);
    let _ = cr.stroke();
    cr.set_dash(&[], 0.0);
}

fn fill_color(fill: &FillValues, base: (f64, f64, f64)) -> (f64, f64, f64) {
    named_color(fill.color).unwrap_or(base)
}

#[derive(Clone, Copy)]
enum MarkKind {
    Cross,
    Circle,
}

fn draw_marks(
    cr: &cairo::Context,
    view: SeriesView<'_>,
    values: &[Option<f64>],
    color: (f64, f64, f64),
    width: f64,
    kind: MarkKind,
    map: impl Fn(f64) -> f64,
) {
    let radius = 2.5;
    cr.set_source_rgba(color.0, color.1, color.2, 1.0);
    cr.set_line_width(width.max(0.5));
    for local in 0..view.data_len {
        let global = view.start + local;
        let Some(value) = values.get(global).copied().flatten() else {
            continue;
        };
        let x = view.x(local);
        let y = map(value);
        match kind {
            MarkKind::Cross => {
                cr.move_to(x - radius, y - radius);
                cr.line_to(x + radius, y + radius);
                cr.move_to(x - radius, y + radius);
                cr.line_to(x + radius, y - radius);
            }
            MarkKind::Circle => {
                cr.new_sub_path();
                cr.arc(x, y, radius, 0.0, std::f64::consts::TAU);
            }
        }
    }
    match kind {
        MarkKind::Cross => {
            let _ = cr.stroke();
        }
        MarkKind::Circle => {
            let _ = cr.fill();
        }
    }
}

fn draw_shapes(
    cr: &cairo::Context,
    view: SeriesView<'_>,
    bars: &[Bar],
    values: &[Option<f64>],
    shape: ShapeStyle,
    location: MarkerLocation,
    color: (f64, f64, f64),
) {
    let size = 5.0;
    let offset = 7.0;
    cr.set_source_rgba(color.0, color.1, color.2, 1.0);
    cr.set_line_width(1.5);
    for local in 0..view.data_len {
        let global = view.start + local;
        let Some(value) = values.get(global).copied().flatten() else {
            continue;
        };
        if value <= 0.0 {
            continue;
        }
        let Some(bar) = bars.get(global) else {
            continue;
        };
        let price = match location {
            MarkerLocation::AboveBar => alpa_chart::to_f64(bar.high),
            MarkerLocation::BelowBar => alpa_chart::to_f64(bar.low),
        };
        let x = view.x(local);
        let y = view.layout.price_to_y(price)
            + match location {
                MarkerLocation::AboveBar => -offset,
                MarkerLocation::BelowBar => offset,
            };
        cr.new_path();
        match shape {
            ShapeStyle::Circle => {
                cr.arc(x, y, size, 0.0, std::f64::consts::TAU);
                let _ = cr.fill();
            }
            ShapeStyle::Square => {
                cr.rectangle(x - size, y - size, size * 2.0, size * 2.0);
                let _ = cr.fill();
            }
            ShapeStyle::TriangleUp => {
                cr.move_to(x, y - size);
                cr.line_to(x - size, y + size);
                cr.line_to(x + size, y + size);
                cr.close_path();
                let _ = cr.fill();
            }
            ShapeStyle::TriangleDown => {
                cr.move_to(x, y + size);
                cr.line_to(x - size, y - size);
                cr.line_to(x + size, y - size);
                cr.close_path();
                let _ = cr.fill();
            }
            ShapeStyle::Cross => {
                cr.move_to(x - size, y - size);
                cr.line_to(x + size, y + size);
                cr.move_to(x - size, y + size);
                cr.line_to(x + size, y - size);
                let _ = cr.stroke();
            }
        }
    }
}

fn draw_histogram(
    cr: &cairo::Context,
    view: SeriesView<'_>,
    values: &[Option<f64>],
    map: impl Fn(f64) -> f64,
    color: Option<(f64, f64, f64)>,
) {
    let zero = map(0.0);
    let width = (view.layout.candle_width * 0.7).clamp(1.0, 12.0);
    for local in 0..view.data_len {
        let global = view.start + local;
        let Some(value) = values.get(global).copied().flatten() else {
            continue;
        };
        let x = view.x(local);
        let y = map(value);
        let (r, g, b) = color.unwrap_or_else(|| if value >= 0.0 { up() } else { down() });
        cr.set_source_rgba(r, g, b, 0.65);
        cr.rectangle(
            x - width / 2.0,
            y.min(zero),
            width,
            (y - zero).abs().max(1.0),
        );
        let _ = cr.fill();
    }
}

fn draw_overlay_legend(
    cr: &cairo::Context,
    painter: &Painter,
    layout: &ChartLayout,
    labels: &[String],
) {
    let mut y = layout.plot.y + 14.0;
    for label in labels {
        let (width, _) = painter.measure(label, 9);
        fill_alpha(
            cr,
            Rect {
                x: layout.plot.x + 6.0,
                y: y - 10.0,
                w: f64::from(width) + 10.0,
                h: 16.0,
            },
            panel(),
            0.82,
        );
        painter.text(cr, layout.plot.x + 10.0, y, label, text(), 9, Align::Left);
        y += 16.0;
    }
}

pub(crate) fn overlay_legend_height(state: &AppState) -> f64 {
    let count = state
        .settings
        .indicators
        .iter()
        .filter(|config| config.visible && config.pane() == Pane::Overlay)
        .count();
    if count == 0 {
        0.0
    } else {
        count as f64 * 16.0 + 4.0
    }
}

fn legend_text(
    config: &IndicatorConfig,
    output: &Output,
    view: SeriesView<'_>,
    hover: Option<usize>,
) -> String {
    if config.params.kind() == alpa_indicators::IndicatorKind::Ultimate {
        return config.label();
    }
    let index = hover
        .filter(|index| *index < view.data_len)
        .unwrap_or(view.data_len.saturating_sub(1));
    let global = view.start + index;
    let mut values = Vec::new();
    let plots = plot_indices(output);
    for (position, line) in output.lines.iter().enumerate() {
        let Some(plot) = plots[position] else {
            continue;
        };
        if config.plots.get(plot).and_then(|style| style.visible) == Some(false) {
            continue;
        }
        if matches!(
            line.role,
            LineRole::Histogram | LineRole::Shape(_) | LineRole::Level(_)
        ) {
            continue;
        }
        if let Some(Some(value)) = line.values.get(global) {
            values.push(value_label(config, *value));
        }
    }
    if values.is_empty() {
        config.label()
    } else {
        format!("{} {}", config.label(), values.join("  "))
    }
}

fn value_label(config: &IndicatorConfig, value: f64) -> String {
    match config.params.kind() {
        alpa_indicators::IndicatorKind::Rsi => format!("{value:.1}"),
        alpa_indicators::IndicatorKind::VolumeMa => format_volume(value.max(0.0).round() as u64),
        alpa_indicators::IndicatorKind::Macd | alpa_indicators::IndicatorKind::Wvf => {
            format!("{value:.2}")
        }
        alpa_indicators::IndicatorKind::Script => format_price(value),
        _ => format_price(value),
    }
}

#[cfg(test)]
mod tests;
