//! Parsing for plot(), plotshape(), hline(), fill(), and bgcolor() statements.

use super::input::find_input_call;
use super::plot_args::{
    hline_style_arg, marker_location_arg, offset_arg, plot_color_arg, plot_style_arg,
    plot_width_arg, price_arg, shape_style_arg,
};
use super::{string_arg, Parser};
use crate::ast::{PlotOptions, Stmt};
use crate::diagnostics::{Diagnostic, Result};
use crate::MAX_SCRIPT_PLOTS;
use alpa_indicators::{HLineStyle, MarkerLocation, PlotColor, PlotStyle, ShapeStyle};

impl Parser {
    pub(super) fn plot_statement(&mut self) -> Result<Stmt> {
        let token = self.advance();
        let args = self.arguments()?;
        let mut series = None;
        let mut title = None;
        let mut style = PlotStyle::Line;
        let mut color = PlotColor::Theme;
        let mut width = None;
        let mut offset = 0;
        let mut positional = 0usize;
        for arg in args {
            match arg.name.as_deref() {
                Some("series") => series = Some(arg.value),
                Some("title") => title = Some(string_arg(arg.value, token.line)?),
                Some("style") => {
                    style = plot_style_arg(&arg.value, token.line, token.column)?;
                }
                Some("color") => {
                    color = plot_color_arg(&arg.value, token.line, token.column)?;
                }
                Some("width") => {
                    width = Some(plot_width_arg(&arg.value, token.line, token.column)?);
                }
                Some("offset") => {
                    offset = offset_arg(&arg.value, token.line, token.column)?;
                }
                Some(other) => {
                    return Err(Diagnostic::new(
                        format!("plot() does not support the '{other}' argument"),
                        token.line,
                        token.column,
                    ));
                }
                None => {
                    if positional == 0 {
                        series = Some(arg.value);
                    } else {
                        return Err(Diagnostic::new(
                            "plot() accepts only one positional series",
                            token.line,
                            token.column,
                        ));
                    }
                    positional += 1;
                }
            }
        }
        let Some(series) = series else {
            return Err(Diagnostic::new(
                "plot() needs a series argument",
                token.line,
                token.column,
            ));
        };
        if let Some((line, column)) = find_input_call(&series) {
            return Err(Diagnostic::new(
                "input.* declarations must be assigned at the top level",
                line,
                column,
            ));
        }
        self.count_drawing(token.line, token.column)?;
        let id = self.drawing_id();
        Ok(Stmt::Plot {
            id,
            series,
            title,
            options: PlotOptions {
                style,
                color,
                width,
                offset,
            },
            line: token.line,
        })
    }

    pub(super) fn plotshape_statement(&mut self) -> Result<Stmt> {
        let token = self.advance();
        let args = self.arguments()?;
        let mut series = None;
        let mut title = None;
        let mut shape = ShapeStyle::Circle;
        let mut location = MarkerLocation::AboveBar;
        let mut color = PlotColor::Theme;
        let mut offset = 0;
        let mut positional = 0usize;
        for arg in args {
            match arg.name.as_deref() {
                Some("series") => series = Some(arg.value),
                Some("title") => title = Some(string_arg(arg.value, token.line)?),
                Some("style") => {
                    shape = shape_style_arg(&arg.value, token.line, token.column)?;
                }
                Some("location") => {
                    location = marker_location_arg(&arg.value, token.line, token.column)?;
                }
                Some("color") => {
                    color = plot_color_arg(&arg.value, token.line, token.column)?;
                }
                Some("offset") => {
                    offset = offset_arg(&arg.value, token.line, token.column)?;
                }
                Some(other) => {
                    return Err(Diagnostic::new(
                        format!("plotshape() does not support the '{other}' argument"),
                        token.line,
                        token.column,
                    ));
                }
                None => {
                    if positional == 0 {
                        series = Some(arg.value);
                    } else {
                        return Err(Diagnostic::new(
                            "plotshape() accepts only one positional series",
                            token.line,
                            token.column,
                        ));
                    }
                    positional += 1;
                }
            }
        }
        let Some(series) = series else {
            return Err(Diagnostic::new(
                "plotshape() needs a condition",
                token.line,
                token.column,
            ));
        };
        if let Some((line, column)) = find_input_call(&series) {
            return Err(Diagnostic::new(
                "input.* declarations must be assigned at the top level",
                line,
                column,
            ));
        }
        self.count_drawing(token.line, token.column)?;
        let id = self.drawing_id();
        if self.shape_line.is_none() {
            self.shape_line = Some((token.line, token.column));
        }
        Ok(Stmt::PlotShape {
            id,
            series,
            title,
            shape,
            location,
            color,
            offset,
            line: token.line,
        })
    }

    pub(super) fn hline_statement(&mut self) -> Result<Stmt> {
        let token = self.advance();
        let args = self.arguments()?;
        let mut price = None;
        let mut title = None;
        let mut style = HLineStyle::Solid;
        let mut color = PlotColor::Theme;
        let mut width = None;
        let mut positional = 0usize;
        for arg in args {
            match arg.name.as_deref() {
                Some("price") => price = Some(arg.value),
                Some("title") => title = Some(string_arg(arg.value, token.line)?),
                Some("style") => {
                    style = hline_style_arg(&arg.value, token.line, token.column)?;
                }
                Some("color") => {
                    color = plot_color_arg(&arg.value, token.line, token.column)?;
                }
                Some("width") => {
                    width = Some(plot_width_arg(&arg.value, token.line, token.column)?);
                }
                Some(other) => {
                    return Err(Diagnostic::new(
                        format!("hline() does not support the '{other}' argument"),
                        token.line,
                        token.column,
                    ));
                }
                None => {
                    if positional == 0 {
                        price = Some(arg.value);
                    } else {
                        return Err(Diagnostic::new(
                            "hline() accepts only one positional price",
                            token.line,
                            token.column,
                        ));
                    }
                    positional += 1;
                }
            }
        }
        let Some(price) = price else {
            return Err(Diagnostic::new(
                "hline() needs a constant price",
                token.line,
                token.column,
            ));
        };
        let price = price_arg(&price, token.line, token.column)?;
        self.count_drawing(token.line, token.column)?;
        let id = self.drawing_id();
        Ok(Stmt::HLine {
            id,
            price,
            title,
            style,
            color,
            width,
            line: token.line,
        })
    }

    pub(super) fn fill_statement(&mut self) -> Result<Stmt> {
        let token = self.advance();
        let args = self.arguments()?;
        let mut upper = None;
        let mut lower = None;
        let mut color = PlotColor::Theme;
        let mut positional = 0usize;
        for arg in args {
            match arg.name.as_deref() {
                Some("upper") => upper = Some(arg.value),
                Some("lower") => lower = Some(arg.value),
                Some("color") => {
                    color = plot_color_arg(&arg.value, token.line, token.column)?;
                }
                Some(other) => {
                    return Err(Diagnostic::new(
                        format!("fill() does not support the '{other}' argument"),
                        token.line,
                        token.column,
                    ));
                }
                None => {
                    match positional {
                        0 => upper = Some(arg.value),
                        1 => lower = Some(arg.value),
                        _ => {
                            return Err(Diagnostic::new(
                                "fill() accepts only two positional series",
                                token.line,
                                token.column,
                            ));
                        }
                    }
                    positional += 1;
                }
            }
        }
        let Some(upper) = upper else {
            return Err(Diagnostic::new(
                "fill() needs an upper series",
                token.line,
                token.column,
            ));
        };
        let Some(lower) = lower else {
            return Err(Diagnostic::new(
                "fill() needs a lower series",
                token.line,
                token.column,
            ));
        };
        for series in [&upper, &lower] {
            if let Some((line, column)) = find_input_call(series) {
                return Err(Diagnostic::new(
                    "input.* declarations must be assigned at the top level",
                    line,
                    column,
                ));
            }
        }
        self.count_drawing(token.line, token.column)?;
        let id = self.drawing_id();
        Ok(Stmt::Fill {
            id,
            upper,
            lower,
            color,
            line: token.line,
        })
    }

    pub(super) fn bgcolor_statement(&mut self) -> Result<Stmt> {
        let token = self.advance();
        let args = self.arguments()?;
        let mut series = None;
        let mut color = PlotColor::Theme;
        let mut offset = 0;
        for arg in args {
            match arg.name.as_deref() {
                Some("color") => {
                    color = plot_color_arg(&arg.value, token.line, token.column)?;
                }
                Some("offset") => {
                    offset = offset_arg(&arg.value, token.line, token.column)?;
                }
                Some(other) => {
                    return Err(Diagnostic::new(
                        format!("bgcolor() does not support the '{other}' argument"),
                        token.line,
                        token.column,
                    ));
                }
                None => {
                    if series.is_some() {
                        return Err(Diagnostic::new(
                            "bgcolor() takes one conditional series",
                            token.line,
                            token.column,
                        ));
                    }
                    series = Some(arg.value);
                }
            }
        }
        let Some(series) = series else {
            return Err(Diagnostic::new(
                "bgcolor() needs a condition or series",
                token.line,
                token.column,
            ));
        };
        self.bg_line.get_or_insert((token.line, token.column));
        if let Some((line, column)) = find_input_call(&series) {
            return Err(Diagnostic::new(
                "input.* declarations must be assigned at the top level",
                line,
                column,
            ));
        }
        self.count_drawing(token.line, token.column)?;
        let id = self.drawing_id();
        Ok(Stmt::BgColor {
            id,
            series,
            color,
            offset,
            line: token.line,
        })
    }

    fn count_drawing(&mut self, line: usize, column: usize) -> Result<()> {
        self.plots += 1;
        if self.plots > MAX_SCRIPT_PLOTS {
            return Err(Diagnostic::new(
                format!(
                    "at most {MAX_SCRIPT_PLOTS} plot(), plotshape(), hline(), fill(), or bgcolor() calls are supported"
                ),
                line,
                column,
            ));
        }
        Ok(())
    }
}
