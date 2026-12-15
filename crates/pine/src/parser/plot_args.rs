//! Compile-time constant parsing for plot and plotshape arguments.

use crate::ast::{Expr, UnaryOp};
use crate::diagnostics::{Diagnostic, Result};
use alpa_indicators::{HLineStyle, LabelStyle, MarkerLocation, PlotColor, PlotStyle, ShapeStyle};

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

/// Line and box border styles for drawing objects.
pub(crate) fn line_style_expr(
    expr: &Expr,
    function: &str,
    line: usize,
    column: usize,
) -> Result<HLineStyle> {
    let Expr::Ident { name, line, column } = expr else {
        return Err(Diagnostic::new(
            format!("{function}() style must be a constant such as line.style_solid"),
            line,
            column,
        ));
    };
    match name.as_str() {
        "line.style_solid" => Ok(HLineStyle::Solid),
        "line.style_dashed" => Ok(HLineStyle::Dashed),
        "line.style_dotted" => Ok(HLineStyle::Dotted),
        _ => Err(Diagnostic::new(
            format!(
                "unsupported {function}() style '{name}'; use line.style_solid, line.style_dashed, or line.style_dotted"
            ),
            *line,
            *column,
        )),
    }
}

/// Label styles for label.new().
pub(crate) fn label_style_expr(
    expr: &Expr,
    function: &str,
    line: usize,
    column: usize,
) -> Result<LabelStyle> {
    let Expr::Ident { name, line, column } = expr else {
        return Err(Diagnostic::new(
            format!("{function}() style must be a constant such as label.style_label_up"),
            line,
            column,
        ));
    };
    match name.as_str() {
        "label.style_none" => Ok(LabelStyle::None),
        "label.style_label_up" => Ok(LabelStyle::LabelUp),
        "label.style_label_down" => Ok(LabelStyle::LabelDown),
        "label.style_label_left" => Ok(LabelStyle::LabelLeft),
        "label.style_label_right" => Ok(LabelStyle::LabelRight),
        "label.style_label_center" => Ok(LabelStyle::LabelCenter),
        _ => Err(Diagnostic::new(
            format!(
                "unsupported {function}() style '{name}'; use label.style_none, label.style_label_up, label.style_label_down, label.style_label_left, label.style_label_right, or label.style_label_center"
            ),
            *line,
            *column,
        )),
    }
}

pub(super) fn hline_style_arg(expr: &Expr, line: usize, column: usize) -> Result<HLineStyle> {
    let Expr::Ident { name, line, column } = expr else {
        return Err(Diagnostic::new(
            "hline style must be a constant such as hline.style_solid",
            line,
            column,
        ));
    };
    if !name.starts_with("hline.style_") {
        return Err(Diagnostic::new(
            "hline style must be a constant such as hline.style_solid",
            *line,
            *column,
        ));
    }
    match name.as_str() {
        "hline.style_solid" => Ok(HLineStyle::Solid),
        "hline.style_dashed" => Ok(HLineStyle::Dashed),
        "hline.style_dotted" => Ok(HLineStyle::Dotted),
        _ => Err(Diagnostic::new(
            format!(
                "unsupported hline style '{name}'; use hline.style_solid, hline.style_dashed, or hline.style_dotted"
            ),
            *line,
            *column,
        )),
    }
}

pub(super) fn price_arg(expr: &Expr, line: usize, column: usize) -> Result<f64> {
    let value = match expr {
        Expr::Number(value) => *value,
        Expr::Unary {
            op: UnaryOp::Negate,
            expr,
            ..
        } => match expr.as_ref() {
            Expr::Number(value) => -*value,
            _ => {
                return Err(Diagnostic::new(
                    "hline price must be a constant number",
                    line,
                    column,
                ));
            }
        },
        _ => {
            return Err(Diagnostic::new(
                "hline price must be a constant number",
                line,
                column,
            ));
        }
    };
    if !value.is_finite() {
        return Err(Diagnostic::new(
            "hline price must be a finite number",
            line,
            column,
        ));
    }
    Ok(value)
}

pub(super) fn offset_arg(expr: &Expr, line: usize, column: usize) -> Result<i32> {
    let value = match expr {
        Expr::Number(value) => *value,
        Expr::Unary {
            op: UnaryOp::Negate,
            expr,
            ..
        } => match expr.as_ref() {
            Expr::Number(value) => -*value,
            _ => {
                return Err(Diagnostic::new(
                    "offset must be a whole number between -500 and 500",
                    line,
                    column,
                ));
            }
        },
        _ => {
            return Err(Diagnostic::new(
                "offset must be a whole number between -500 and 500",
                line,
                column,
            ));
        }
    };
    if !value.is_finite() || value.fract() != 0.0 || !(-500.0..=500.0).contains(&value) {
        return Err(Diagnostic::new(
            "offset must be a whole number between -500 and 500",
            line,
            column,
        ));
    }
    Ok(value as i32)
}
