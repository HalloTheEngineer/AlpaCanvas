//! Compile-time constant parsing for plot and plotshape arguments.

use crate::ast::Expr;
use crate::diagnostics::{Diagnostic, Result};
use alpa_indicators::{MarkerLocation, PlotColor, PlotStyle, ShapeStyle};

pub(super) fn plot_style_arg(expr: &Expr, line: usize, column: usize) -> Result<PlotStyle> {
    let Expr::Ident { name, line, column } = expr else {
        return Err(Diagnostic::new(
            "plot style must be a constant such as plot.style_line",
            line,
            column,
        ));
    };
    if !name.starts_with("plot.style_") {
        return Err(Diagnostic::new(
            "plot style must be a constant such as plot.style_line",
            *line,
            *column,
        ));
    }
    match name.as_str() {
        "plot.style_line" => Ok(PlotStyle::Line),
        "plot.style_stepline" => Ok(PlotStyle::StepLine),
        "plot.style_histogram" => Ok(PlotStyle::Histogram),
        "plot.style_cross" => Ok(PlotStyle::Cross),
        "plot.style_circles" => Ok(PlotStyle::Circles),
        _ => Err(Diagnostic::new(
            format!(
                "unsupported plot style '{name}'; use plot.style_line, plot.style_stepline, plot.style_histogram, plot.style_cross, or plot.style_circles"
            ),
            *line,
            *column,
        )),
    }
}

pub(super) fn plot_color_arg(expr: &Expr, line: usize, column: usize) -> Result<PlotColor> {
    let Expr::Ident { name, line, column } = expr else {
        return Err(Diagnostic::new(
            "plot color must be a constant such as color.red",
            line,
            column,
        ));
    };
    if !name.starts_with("color.") {
        return Err(Diagnostic::new(
            "plot color must be a constant such as color.red",
            *line,
            *column,
        ));
    }
    match name.as_str() {
        "color.red" => Ok(PlotColor::Red),
        "color.green" => Ok(PlotColor::Green),
        "color.blue" => Ok(PlotColor::Blue),
        "color.orange" => Ok(PlotColor::Orange),
        "color.yellow" => Ok(PlotColor::Yellow),
        "color.purple" => Ok(PlotColor::Purple),
        "color.gray" => Ok(PlotColor::Gray),
        "color.teal" => Ok(PlotColor::Teal),
        "color.white" => Ok(PlotColor::White),
        _ => Err(Diagnostic::new(
            format!(
                "unsupported plot color '{name}'; use color.red, color.green, color.blue, color.orange, color.yellow, color.purple, color.gray, color.teal, or color.white"
            ),
            *line,
            *column,
        )),
    }
}

pub(super) fn plot_width_arg(expr: &Expr, line: usize, column: usize) -> Result<f64> {
    let Expr::Number(value) = expr else {
        return Err(Diagnostic::new(
            "plot width must be a number between 0.5 and 4.0",
            line,
            column,
        ));
    };
    if !(0.5..=4.0).contains(value) {
        return Err(Diagnostic::new(
            "plot width must be between 0.5 and 4.0",
            line,
            column,
        ));
    }
    Ok(*value)
}

pub(super) fn shape_style_arg(expr: &Expr, line: usize, column: usize) -> Result<ShapeStyle> {
    let Expr::Ident { name, line, column } = expr else {
        return Err(Diagnostic::new(
            "plotshape style must be a constant such as shape.circle",
            line,
            column,
        ));
    };
    if !name.starts_with("shape.") {
        return Err(Diagnostic::new(
            "plotshape style must be a constant such as shape.circle",
            *line,
            *column,
        ));
    }
    match name.as_str() {
        "shape.circle" => Ok(ShapeStyle::Circle),
        "shape.square" => Ok(ShapeStyle::Square),
        "shape.triangleup" => Ok(ShapeStyle::TriangleUp),
        "shape.triangledown" => Ok(ShapeStyle::TriangleDown),
        "shape.cross" => Ok(ShapeStyle::Cross),
        _ => Err(Diagnostic::new(
            format!(
                "unsupported plotshape style '{name}'; use shape.circle, shape.square, shape.triangleup, shape.triangledown, or shape.cross"
            ),
            *line,
            *column,
        )),
    }
}

pub(super) fn marker_location_arg(
    expr: &Expr,
    line: usize,
    column: usize,
) -> Result<MarkerLocation> {
    let Expr::Ident { name, line, column } = expr else {
        return Err(Diagnostic::new(
            "plotshape location must be location.abovebar or location.belowbar",
            line,
            column,
        ));
    };
    if !name.starts_with("location.") {
        return Err(Diagnostic::new(
            "plotshape location must be location.abovebar or location.belowbar",
            *line,
            *column,
        ));
    }
    match name.as_str() {
        "location.abovebar" => Ok(MarkerLocation::AboveBar),
        "location.belowbar" => Ok(MarkerLocation::BelowBar),
        _ => Err(Diagnostic::new(
            format!(
                "unsupported plotshape location '{name}'; use location.abovebar or location.belowbar"
            ),
            *line,
            *column,
        )),
    }
}
