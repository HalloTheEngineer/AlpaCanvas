//! Series evaluator for the supported Pine subset.

use crate::ast::{Arg, BinaryOp, Expr, Stmt, UnaryOp};
use crate::builtins;
use crate::diagnostics::{Diagnostic, Result};
use crate::{Program, Series, MAX_OPERATIONS};
use alpa_domain::Bar;
use alpa_indicators::{
    FillValues, LineRole, LineStyle, LineValues, MarkerLocation, Output, Pane, ScriptInputValue,
};
use std::collections::{BTreeMap, HashMap};

pub fn evaluate(program: &Program, bars: &[Bar]) -> Result<Output> {
    evaluate_with_inputs(program, bars, &BTreeMap::new())
}

pub fn evaluate_with_inputs(
    program: &Program,
    bars: &[Bar],
    inputs: &BTreeMap<String, ScriptInputValue>,
) -> Result<Output> {
    let mut context = Context::new(bars, inputs);
    let mut plots = Vec::new();
    let mut shapes = Vec::new();
    let mut levels = Vec::new();
    let mut fills = Vec::new();
    let mut backgrounds = Vec::new();
    let mut backgrounds_out: Vec<FillValues> = Vec::new();
    for statement in &program.statements {
        match statement {
            Stmt::Indicator { .. } => {}
            Stmt::Assign { name, expr, line } => {
                let series = context.eval(expr)?;
                if context.variables.contains_key(name) {
                    return Err(Diagnostic::new(
                        format!("variable '{name}' is already defined"),
                        *line,
                        1,
                    ));
                }
                context.variables.insert(name.clone(), series);
            }
            Stmt::Input { def, line } => {
                let value = def.resolve(context.inputs);
                let series = match &value {
                    ScriptInputValue::Int(value) => context.broadcast(*value as f64),
                    ScriptInputValue::Float(value) => context.broadcast(*value),
                    ScriptInputValue::Bool(value) => {
                        context.broadcast(if *value { 1.0 } else { 0.0 })
                    }
                    ScriptInputValue::Source(name) => context.identifier(name, *line, 1)?,
                };
                if context.variables.contains_key(&def.name) {
                    return Err(Diagnostic::new(
                        format!("variable '{}' is already defined", def.name),
                        *line,
                        1,
                    ));
                }
                context.variables.insert(def.name.clone(), series);
            }
            Stmt::Plot {
                series,
                options,
                line,
                ..
            } => {
                let values = context.eval(series)?;
                if values.len() != bars.len() {
                    return Err(Diagnostic::new(
                        "plot series is not aligned with the chart bars",
                        *line,
                        1,
                    ));
                }
                plots.push((
                    shift_series(values, options.offset),
                    options.style,
                    options.color,
                    options.width,
                ));
            }
            Stmt::PlotShape {
                series,
                shape,
                location,
                color,
                offset,
                line,
                ..
            } => {
                let values = context.eval(series)?;
                if values.len() != bars.len() {
                    return Err(Diagnostic::new(
                        "plotshape condition is not aligned with the chart bars",
                        *line,
                        1,
                    ));
                }
                shapes.push((shift_series(values, *offset), *shape, *location, *color));
            }
            Stmt::HLine {
                price,
                style,
                color,
                width,
                ..
            } => {
                levels.push((*price, *style, *color, *width));
            }
            Stmt::Fill {
                upper,
                lower,
                color,
                line,
            } => {
                let upper_values = context.eval(upper)?;
                let lower_values = context.eval(lower)?;
                if upper_values.len() != bars.len() || lower_values.len() != bars.len() {
                    return Err(Diagnostic::new(
                        "fill series is not aligned with the chart bars",
                        *line,
                        1,
                    ));
                }
                fills.push(FillValues {
                    upper: upper_values,
                    lower: lower_values,
                    color: *color,
                });
            }
            Stmt::BgColor {
                series,
                color,
                offset,
                line,
            } => {
                if !program.meta.overlay {
                    return Err(Diagnostic::new(
                        "bgcolor() is only supported when overlay=true",
                        *line,
                        1,
                    ));
                }
                let values = context.eval(series)?;
                if values.len() != bars.len() {
                    return Err(Diagnostic::new(
                        "bgcolor series is not aligned with the chart bars",
                        *line,
                        1,
                    ));
                }
                backgrounds.push((shift_series(values, *offset), *color));
            }
        }
    }
    if plots.is_empty()
        && shapes.is_empty()
        && levels.is_empty()
        && fills.is_empty()
        && backgrounds.is_empty()
    {
        return Err(Diagnostic::new(
            "script must contain at least one plot(), plotshape(), hline(), fill(), or bgcolor()",
            1,
            1,
        ));
    }
    let mut lines = Vec::with_capacity(plots.len() + shapes.len() + levels.len());
    for (index, (values, style, color, width)) in plots.into_iter().enumerate() {
        lines.push(LineValues {
            role: LineRole::Plot(index as u8),
            values,
            style: LineStyle::Plot(style),
            color,
            width,
            location: MarkerLocation::AboveBar,
        });
    }
    for (index, (values, shape, location, color)) in shapes.into_iter().enumerate() {
        lines.push(LineValues {
            role: LineRole::Shape(index as u8),
            values,
            style: LineStyle::Shape(shape),
            color,
            width: None,
            location,
        });
    }
    for (values, color) in backgrounds {
        let lower = background_levels(values, bars);
        let upper = vec![Some(background_top(bars)); bars.len()];
        backgrounds_out.push(FillValues {
            upper,
            lower,
            color,
        });
    }
    for (index, (price, style, color, width)) in levels.into_iter().enumerate() {
        lines.push(LineValues {
            role: LineRole::Level(index as u8),
            values: vec![Some(price); bars.len()],
            style: LineStyle::Level(style),
            color,
            width,
            location: MarkerLocation::AboveBar,
        });
    }
    Ok(Output {
        pane: if program.meta.overlay {
            Pane::Overlay
        } else {
            Pane::Separate
        },
        range: None,
        lines,
        fills: fills.into_iter().chain(backgrounds_out).collect(),
    })
}

/// Converts a bgcolor() series into drawable band values. A boolean series
/// paints the full pane height, using the pane's lowest price as the band
/// base; any other series is treated as a price and drawn from that price to
/// the top of the pane. `na` leaves the bar unshaded.
/// Upper edge of a background band, just above the pane's highest price.
fn background_top(bars: &[Bar]) -> f64 {
    bars.iter()
        .filter_map(|bar| builtins::decimal(bar.high))
        .fold(f64::NEG_INFINITY, f64::max)
}

fn background_levels(values: Series, bars: &[Bar]) -> Series {
    let boolean = values
        .iter()
        .flatten()
        .all(|value| *value == 0.0 || *value == 1.0);
    if boolean {
        let floor = bars
            .iter()
            .filter_map(|bar| builtins::decimal(bar.low))
            .fold(f64::INFINITY, f64::min);
        let floor = if floor.is_finite() { floor } else { 0.0 };
        return values
            .into_iter()
            .map(|value| match value {
                Some(flag) if flag != 0.0 => Some(floor),
                _ => None,
            })
            .collect();
    }
    values
}

fn shift_series(values: Series, offset: i32) -> Series {
    if offset == 0 {
        return values;
    }
    let length = values.len();
    let mut shifted = vec![None; length];
    for (index, value) in values.into_iter().enumerate() {
        let target = index as i64 + i64::from(offset);
        if target >= 0 && target < length as i64 {
            shifted[target as usize] = value;
        }
    }
    shifted
}

struct Context<'a> {
    bars: &'a [Bar],
    inputs: &'a BTreeMap<String, ScriptInputValue>,
    variables: HashMap<String, Series>,
    operations: u64,
}

impl<'a> Context<'a> {
    fn new(bars: &'a [Bar], inputs: &'a BTreeMap<String, ScriptInputValue>) -> Self {
        Self {
            bars,
            inputs,
            variables: HashMap::new(),
            operations: 0,
        }
    }

    fn eval(&mut self, expr: &Expr) -> Result<Series> {
        match expr {
            Expr::Number(value) => Ok(self.broadcast(*value)),
            Expr::String { line, column, .. } => Err(Diagnostic::new(
                "strings can only be used as indicator or plot titles",
                *line,
                *column,
            )),
            Expr::Bool(value) => Ok(self.broadcast(if *value { 1.0 } else { 0.0 })),
            Expr::Na => Ok(vec![None; self.bars.len()]),
            Expr::Ident { name, line, column } => self.identifier(name, *line, *column),
            Expr::Unary {
                op,
                expr,
                line,
                column,
            } => {
                let source = self.eval(expr)?;
                self.tick(source.len(), *line, *column)?;
                let output = match op {
                    UnaryOp::Negate => builtins::map_unary(&source, |value| -value),
                    UnaryOp::Not => source
                        .iter()
                        .map(|value| value.map(|value| if value == 0.0 { 1.0 } else { 0.0 }))
                        .collect(),
                };
                Ok(output)
            }
            Expr::Binary {
                op,
                left,
                right,
                line,
                column,
            } => {
                let left = self.eval(left)?;
                let right = self.eval(right)?;
                self.tick(left.len().max(right.len()), *line, *column)?;
                Ok(binary(op, &left, &right))
            }
            Expr::Ternary {
                condition,
                when_true,
                when_false,
                line,
                column,
            } => {
                let condition = self.eval(condition)?;
                let when_true = self.eval(when_true)?;
                let when_false = self.eval(when_false)?;
                self.tick(condition.len(), *line, *column)?;
                Ok(condition
                    .iter()
                    .enumerate()
                    .map(|(index, condition)| match condition {
                        Some(value) if *value != 0.0 => when_true.get(index).copied().flatten(),
                        Some(_) => when_false.get(index).copied().flatten(),
                        None => None,
                    })
                    .collect())
            }
            Expr::Call {
                name,
                args,
                line,
                column,
            } => self.call(name, args, *line, *column),
            Expr::Index {
                series,
                offset,
                line,
                column,
            } => {
                let series = self.eval(series)?;
                let offset =
                    self.constant_usize(offset, "history offset", 0, series.len(), *line, *column)?;
                self.tick(series.len(), *line, *column)?;
                let mut output = vec![None; series.len()];
                output[offset..].copy_from_slice(&series[..series.len() - offset]);
                Ok(output)
            }
        }
    }

    fn identifier(&mut self, name: &str, line: usize, column: usize) -> Result<Series> {
        let series = match name {
            "open" => self
                .bars
                .iter()
                .map(|bar| builtins::decimal(bar.open))
                .collect(),
            "high" => self
                .bars
                .iter()
                .map(|bar| builtins::decimal(bar.high))
                .collect(),
            "low" => self
                .bars
                .iter()
                .map(|bar| builtins::decimal(bar.low))
                .collect(),
            "close" => self
                .bars
                .iter()
                .map(|bar| builtins::decimal(bar.close))
                .collect(),
            "volume" => self
                .bars
                .iter()
                .map(|bar| Some(bar.volume as f64))
                .collect(),
            "hl2" => self.average(&["high", "low"], 2.0)?,
            "hlc3" => self.average(&["high", "low", "close"], 3.0)?,
            "ohlc4" => self.average(&["open", "high", "low", "close"], 4.0)?,
            "bar_index" => (0..self.bars.len())
                .map(|index| Some(index as f64))
                .collect(),
            _ => {
                let Some(series) = self.variables.get(name) else {
                    return Err(Diagnostic::new(
                        format!("unknown identifier '{name}'"),
                        line,
                        column,
                    ));
                };
                series.clone()
            }
        };
        self.tick(series.len(), line, column)?;
        Ok(series)
    }

    fn average(&self, names: &[&str], divisor: f64) -> Result<Series> {
        let mut total = vec![0.0; self.bars.len()];
        for name in names {
            for (index, bar) in self.bars.iter().enumerate() {
                let value = match *name {
                    "open" => builtins::decimal(bar.open),
                    "high" => builtins::decimal(bar.high),
                    "low" => builtins::decimal(bar.low),
                    "close" => builtins::decimal(bar.close),
                    _ => unreachable!(),
                };
                let Some(value) = value else {
                    return Ok(vec![None; self.bars.len()]);
                };
                total[index] += value;
            }
        }
        Ok(total
            .into_iter()
            .map(|value| builtins::finite(Some(value / divisor)))
            .collect())
    }

    fn call(&mut self, name: &str, args: &[Arg], line: usize, column: usize) -> Result<Series> {
        if name.starts_with("input.") {
            return Err(Diagnostic::new(
                "input.* declarations must be assigned at the top level",
                line,
                column,
            ));
        }
        let name = name
            .strip_prefix("ta.")
            .or_else(|| name.strip_prefix("math."))
            .unwrap_or(name);
        match name {
            "sma" | "ema" | "rma" | "wma" | "rsi" | "highest" | "lowest" | "sum" => {
                reject_unknown(args, &["source", "length"], name, line, column)?;
                let source = self.source_arg(args, name, line, column)?;
                let length = self.length_arg(args, 1, name, line, column)?;
                self.tick(source.len(), line, column)?;
                Ok(match name {
                    "sma" => builtins::sma(&source, length),
                    "ema" => builtins::ema(&source, length),
                    "rma" => builtins::rma(&source, length),
                    "wma" => builtins::wma(&source, length),
                    "rsi" => builtins::rsi(&source, length),
                    "highest" => builtins::highest(&source, length),
                    "lowest" => builtins::lowest(&source, length),
                    "sum" => builtins::sum(&source, length),
                    _ => unreachable!(),
                })
            }
            "atr" => {
                reject_unknown(args, &["length"], name, line, column)?;
                let length = self.length_arg(args, 0, name, line, column)?;
                self.tick(self.bars.len(), line, column)?;
                Ok(builtins::atr(self.bars, length))
            }
            "tr" => {
                reject_unknown(args, &[], name, line, column)?;
                self.tick(self.bars.len(), line, column)?;
                Ok(builtins::true_range(self.bars))
            }
            "change" => {
                reject_unknown(args, &["source", "length"], name, line, column)?;
                let source = self.source_arg(args, name, line, column)?;
                let length = if has_arg(args, 1, "length") {
                    self.length_arg(args, 1, name, line, column)?
                } else {
                    1
                };
                self.tick(source.len(), line, column)?;
                Ok(builtins::change(&source, length))
            }
            "stdev" => {
                reject_unknown(args, &["source", "length"], name, line, column)?;
                let source = self.source_arg(args, name, line, column)?;
                let length = self.length_arg(args, 1, name, line, column)?;
                self.tick(source.len(), line, column)?;
                Ok(builtins::stdev(&source, length))
            }
            "barssince" => {
                reject_unknown(args, &["condition"], name, line, column)?;
                let condition = self.series_arg(args, 0, "condition", name, line, column)?;
                self.tick(condition.len(), line, column)?;
                Ok(builtins::barssince(&condition))
            }
            "valuewhen" => {
                reject_unknown(
                    args,
                    &["condition", "source", "occurrence"],
                    name,
                    line,
                    column,
                )?;
                let condition = self.series_arg(args, 0, "condition", name, line, column)?;
                let source = self.series_arg(args, 1, "source", name, line, column)?;
                let occurrence = if has_arg(args, 2, "occurrence") {
                    let expr = arg(args, 2, "occurrence").expect("checked");
                    self.constant_usize(expr, "occurrence", 0, 10, line, column)?
                } else {
                    0
                };
                self.tick(condition.len().max(source.len()), line, column)?;
                Ok(builtins::valuewhen(&condition, &source, occurrence))
            }
            "rising" | "falling" => {
                reject_unknown(args, &["source", "length"], name, line, column)?;
                let source = self.source_arg(args, name, line, column)?;
                let length = self.length_arg(args, 1, name, line, column)?;
                self.tick(source.len(), line, column)?;
                Ok(if name == "rising" {
                    builtins::rising(&source, length)
                } else {
                    builtins::falling(&source, length)
                })
            }
            "crossover" | "crossunder" => {
                reject_unknown(args, &["a", "b"], name, line, column)?;
                let left = self.series_arg(args, 0, "a", name, line, column)?;
                let right = self.series_arg(args, 1, "b", name, line, column)?;
                self.tick(left.len().max(right.len()), line, column)?;
                Ok(if name == "crossover" {
                    builtins::crossover(&left, &right)
                } else {
                    builtins::crossunder(&left, &right)
                })
            }
            "nz" => {
                reject_unknown(args, &["source", "replacement"], name, line, column)?;
                let source = self.source_arg(args, name, line, column)?;
                let replacement = if has_arg(args, 1, "replacement") {
                    self.eval(arg(args, 1, "replacement").expect("checked"))?
                } else {
                    vec![Some(0.0); self.bars.len()]
                };
                self.tick(source.len(), line, column)?;
                Ok(builtins::nz(&source, &replacement))
            }
            "na" => {
                reject_unknown(args, &["source"], name, line, column)?;
                let source = self.source_arg(args, name, line, column)?;
                self.tick(source.len(), line, column)?;
                Ok(builtins::na(&source))
            }
            "abs" | "sqrt" | "log" | "round" | "floor" | "ceil" => {
                reject_unknown(args, &["source"], name, line, column)?;
                let source = self.source_arg(args, name, line, column)?;
                self.tick(source.len(), line, column)?;
                Ok(builtins::map_unary(&source, |value| match name {
                    "abs" => value.abs(),
                    "sqrt" => value.sqrt(),
                    "log" => value.ln(),
                    "round" => value.round(),
                    "floor" => value.floor(),
                    _ => value.ceil(),
                }))
            }
            "min" | "max" | "pow" => {
                reject_unknown(args, &["a", "b"], name, line, column)?;
                let left = self.series_arg(args, 0, "a", name, line, column)?;
                let right = self.series_arg(args, 1, "b", name, line, column)?;
                self.tick(left.len().max(right.len()), line, column)?;
                Ok(builtins::map_binary(
                    &left,
                    &right,
                    |left, right| match name {
                        "min" => left.min(right),
                        "max" => left.max(right),
                        _ => left.powf(right),
                    },
                ))
            }
            _ => Err(Diagnostic::new(
                format!("unknown function '{name}'"),
                line,
                column,
            )),
        }
    }

    fn source_arg(
        &mut self,
        args: &[Arg],
        function: &str,
        line: usize,
        column: usize,
    ) -> Result<Series> {
        self.series_arg(args, 0, "source", function, line, column)
    }

    fn series_arg(
        &mut self,
        args: &[Arg],
        index: usize,
        name: &str,
        function: &str,
        line: usize,
        column: usize,
    ) -> Result<Series> {
        let Some(expr) = arg(args, index, name) else {
            return Err(Diagnostic::new(
                format!("{function}() needs a {name} argument"),
                line,
                column,
            ));
        };
        self.eval(expr)
    }

    fn length_arg(
        &mut self,
        args: &[Arg],
        index: usize,
        function: &str,
        line: usize,
        column: usize,
    ) -> Result<usize> {
        let Some(expr) = arg(args, index, "length") else {
            return Err(Diagnostic::new(
                format!("{function}() needs a length argument"),
                line,
                column,
            ));
        };
        self.constant_usize(expr, "length", 1, 5000, line, column)
    }

    fn constant_usize(
        &mut self,
        expr: &Expr,
        name: &str,
        minimum: usize,
        maximum: usize,
        line: usize,
        column: usize,
    ) -> Result<usize> {
        let series = self.eval(expr)?;
        let mut constant = None;
        for value in series {
            let Some(value) = value.filter(|value| value.is_finite()) else {
                return Err(Diagnostic::new(
                    format!("{name} must be a constant number"),
                    line,
                    column,
                ));
            };
            if value.fract().abs() > 1e-9 || value < 0.0 {
                return Err(Diagnostic::new(
                    format!("{name} must be a whole number"),
                    line,
                    column,
                ));
            }
            match constant {
                None => constant = Some(value as usize),
                Some(previous) if previous == value as usize => {}
                Some(_) => {
                    return Err(Diagnostic::new(
                        format!("{name} must be constant"),
                        line,
                        column,
                    ));
                }
            }
        }
        let Some(value) = constant else {
            return Err(Diagnostic::new(
                format!("{name} must be constant"),
                line,
                column,
            ));
        };
        if value < minimum || value > maximum {
            return Err(Diagnostic::new(
                format!("{name} must be between {minimum} and {maximum}"),
                line,
                column,
            ));
        }
        Ok(value)
    }

    fn broadcast(&mut self, value: f64) -> Series {
        vec![builtins::finite(Some(value)); self.bars.len()]
    }

    fn tick(&mut self, count: usize, line: usize, column: usize) -> Result<()> {
        self.operations = self.operations.saturating_add(count as u64);
        if self.operations > MAX_OPERATIONS {
            return Err(Diagnostic::new(
                "script evaluation is too expensive; simplify the script",
                line,
                column,
            ));
        }
        Ok(())
    }
}

fn binary(op: &BinaryOp, left: &[Option<f64>], right: &[Option<f64>]) -> Series {
    left.iter()
        .zip(right)
        .map(|(left, right)| match (left, right) {
            (Some(left), Some(right)) => match op {
                BinaryOp::Add => builtins::finite(Some(left + right)),
                BinaryOp::Subtract => builtins::finite(Some(left - right)),
                BinaryOp::Multiply => builtins::finite(Some(left * right)),
                BinaryOp::Divide => {
                    if *right == 0.0 {
                        None
                    } else {
                        builtins::finite(Some(left / right))
                    }
                }
                BinaryOp::Remainder => {
                    if *right == 0.0 {
                        None
                    } else {
                        builtins::finite(Some(left % right))
                    }
                }
                BinaryOp::Equal => Some(if left == right { 1.0 } else { 0.0 }),
                BinaryOp::NotEqual => Some(if left != right { 1.0 } else { 0.0 }),
                BinaryOp::Less => Some(if left < right { 1.0 } else { 0.0 }),
                BinaryOp::LessEqual => Some(if left <= right { 1.0 } else { 0.0 }),
                BinaryOp::Greater => Some(if left > right { 1.0 } else { 0.0 }),
                BinaryOp::GreaterEqual => Some(if left >= right { 1.0 } else { 0.0 }),
                BinaryOp::And => Some(if *left != 0.0 && *right != 0.0 {
                    1.0
                } else {
                    0.0
                }),
                BinaryOp::Or => Some(if *left != 0.0 || *right != 0.0 {
                    1.0
                } else {
                    0.0
                }),
            },
            _ => None,
        })
        .collect()
}

fn arg<'a>(args: &'a [Arg], index: usize, name: &str) -> Option<&'a Expr> {
    args.iter()
        .find(|arg| arg.name.as_deref() == Some(name))
        .map(|arg| &arg.value)
        .or_else(|| {
            args.iter()
                .filter(|arg| arg.name.is_none())
                .nth(index)
                .map(|arg| &arg.value)
        })
}

fn has_arg(args: &[Arg], index: usize, name: &str) -> bool {
    arg(args, index, name).is_some()
}

fn reject_unknown(
    args: &[Arg],
    allowed: &[&str],
    function: &str,
    line: usize,
    column: usize,
) -> Result<()> {
    for argument in args {
        if let Some(name) = &argument.name {
            if !allowed.contains(&name.as_str()) {
                return Err(Diagnostic::new(
                    format!("{function}() does not support the '{name}' argument"),
                    line,
                    column,
                ));
            }
        }
    }
    Ok(())
}
