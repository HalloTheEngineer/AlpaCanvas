//! Indicator overlays, separate panes, and their legends.

use super::indicator_cache::with_outputs;
use super::*;
use alpa_indicators::{IndicatorConfig, LineRole, Output, Pane};

#[derive(Clone, Copy)]
pub(crate) struct Canvas<'a> {
    pub(crate) cr: &'a cairo::Context,
    pub(crate) painter: &'a Painter,
}

#[derive(Clone, Copy)]
pub(crate) struct SeriesView<'a> {
    pub(crate) layout: &'a ChartLayout,
    pub(crate) start: usize,
}

impl SeriesView<'_> {
    fn x(&self, local: usize) -> f64 {
        self.layout.plot.x + (local as f64 + 0.5) * self.layout.slot
    }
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
    if state.indicators.is_empty() {
        return;
    }
    with_outputs(state, all, |outputs| {
        let mut pane_index = 0;
        let mut overlay_legend = Vec::new();
        for (index, config) in state.indicators.iter().enumerate() {
            let Some(output) = outputs.get(index) else {
                continue;
            };
            if !config.visible {
                continue;
            }
            match config.pane() {
                Pane::Overlay => {
                    draw_overlay(canvas.cr, view, config, output, index);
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
    cr: &cairo::Context,
    view: SeriesView<'_>,
    config: &IndicatorConfig,
    output: &Output,
    index: usize,
) {
    let layout = view.layout;
    let base = indicator_color(config, index);
    let _ = cr.save();
    cr.rectangle(layout.plot.x, layout.plot.y, layout.plot.w, layout.plot.h);
    cr.clip();
    for line in &output.lines {
        let (color, alpha, width) = match line.role {
            LineRole::Middle | LineRole::Plot(0) => (base, 1.0, config.width),
            LineRole::Upper | LineRole::Lower => (base, 0.45, config.width.max(1.0)),
            LineRole::Plot(plot) => (script_color(base, index, plot), 1.0, config.width),
            _ => (base, 1.0, config.width),
        };
        draw_values(cr, view, &line.values, color, alpha, width, |value| {
            layout.price_to_y(value)
        });
    }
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
    let layout = view.layout;
    let (lo, hi) = pane_range(output, view.start, layout.bar_count, config);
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

    for line in &output.lines {
        match line.role {
            LineRole::Histogram => draw_histogram(cr, view, &line.values, map),
            LineRole::Signal => draw_values(
                cr,
                view,
                &line.values,
                theme::rgb(Token::Warning),
                1.0,
                config.width,
                map,
            ),
            LineRole::Plot(0) => draw_values(cr, view, &line.values, base, 1.0, config.width, map),
            LineRole::Plot(plot) => draw_values(
                cr,
                view,
                &line.values,
                script_color(base, index, plot),
                1.0,
                config.width,
                map,
            ),
            _ => draw_values(cr, view, &line.values, base, 1.0, config.width, map),
        }
    }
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

fn pane_range(
    output: &Output,
    start: usize,
    visible: usize,
    config: &IndicatorConfig,
) -> (f64, f64) {
    if let Some((lo, hi)) = output.range {
        return (lo, hi);
    }
    let end = (start + visible).min(output.lines.first().map_or(0, |line| line.values.len()));
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for line in &output.lines {
        for value in line.values[start.min(end)..end].iter().flatten() {
            lo = lo.min(*value);
            hi = hi.max(*value);
        }
    }
    if config.params.kind() == alpa_indicators::IndicatorKind::Macd {
        lo = lo.min(0.0);
        hi = hi.max(0.0);
    }
    if !lo.is_finite() || !hi.is_finite() {
        return (0.0, 1.0);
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
    for local in 0..view.layout.bar_count {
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

fn draw_histogram(
    cr: &cairo::Context,
    view: SeriesView<'_>,
    values: &[Option<f64>],
    map: impl Fn(f64) -> f64,
) {
    let zero = map(0.0);
    let width = (view.layout.candle_width * 0.7).clamp(1.0, 12.0);
    for local in 0..view.layout.bar_count {
        let global = view.start + local;
        let Some(value) = values.get(global).copied().flatten() else {
            continue;
        };
        let x = view.x(local);
        let y = map(value);
        let (r, g, b) = if value >= 0.0 { up() } else { down() };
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
    let index = hover
        .filter(|index| *index < view.layout.bar_count)
        .unwrap_or(view.layout.bar_count.saturating_sub(1));
    let global = view.start + index;
    let mut values = Vec::new();
    for line in &output.lines {
        if matches!(line.role, LineRole::Histogram) {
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
        alpa_indicators::IndicatorKind::Macd => format!("{value:.2}"),
        alpa_indicators::IndicatorKind::Script => format_price(value),
        _ => format_price(value),
    }
}

fn script_color(base: (f64, f64, f64), index: usize, plot: u8) -> (f64, f64, f64) {
    if plot == 0 {
        return base;
    }
    alpa_theme::Color::parse(&theme::series_hex(index + plot as usize))
        .map(|color| color.rgb())
        .unwrap_or(base)
}

fn indicator_color(config: &IndicatorConfig, index: usize) -> (f64, f64, f64) {
    let hex = config
        .color
        .clone()
        .unwrap_or_else(|| theme::series_hex(index));
    alpa_theme::Color::parse(&hex)
        .map(|color| color.rgb())
        .unwrap_or_else(|_| theme::rgb(Token::Accent))
}
