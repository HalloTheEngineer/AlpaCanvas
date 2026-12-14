//! Parsing for typed input declarations.

use crate::ast::{Arg, Expr, UnaryOp};

use crate::diagnostics::{Diagnostic, Result};

use crate::input::{InputDef, InputKind, INPUT_SOURCES};

use alpa_indicators::ScriptInputValue;

pub(super) fn find_input_call(expr: &Expr) -> Option<(usize, usize)> {
    match expr {
        Expr::Call {
            name,
            args,
            line,
            column,
            ..
        } => {
            if name.starts_with("input.") {
                return Some((*line, *column));
            }
            args.iter().find_map(|arg| find_input_call(&arg.value))
        }
        Expr::Unary { expr, .. } => find_input_call(expr),
        Expr::Binary { left, right, .. } => {
            find_input_call(left).or_else(|| find_input_call(right))
        }
        Expr::Ternary {
            condition,
            when_true,
            when_false,
            ..
        } => find_input_call(condition)
            .or_else(|| find_input_call(when_true))
            .or_else(|| find_input_call(when_false)),
        Expr::Switch {
            subject,
            arms,
            default,
            ..
        } => subject
            .as_deref()
            .and_then(find_input_call)
            .or_else(|| {
                arms.iter().find_map(|(case, value)| {
                    find_input_call(case).or_else(|| find_input_call(value))
                })
            })
            .or_else(|| default.as_deref().and_then(find_input_call)),
        Expr::Index { series, offset, .. } => {
            find_input_call(series).or_else(|| find_input_call(offset))
        }
        _ => None,
    }
}

pub(super) fn input_definition(
    name: &str,
    function: &str,
    args: &[Arg],
    line: usize,
    column: usize,
) -> Result<InputDef> {
    let kind = match function {
        "input.int" => InputKind::Int,
        "input.float" => InputKind::Float,
        "input.bool" => InputKind::Bool,
        "input.source" => InputKind::Source,
        _ => {
            return Err(Diagnostic::new(
                format!("unknown input function '{function}'"),
                line,
                column,
            ))
        }
    };

    let mut default = None;
    let mut title = None;
    let mut minval = None;
    let mut maxval = None;
    let mut step = None;
    for (position, arg) in args.iter().enumerate() {
        match arg.name.as_deref() {
            Some("defval") => {
                set_input_expr(&mut default, &arg.value, "defval", function, line, column)?
            }
            Some("title") => set_input_title(&mut title, &arg.value, function, line, column)?,
            Some("minval") => {
                set_input_expr(&mut minval, &arg.value, "minval", function, line, column)?
            }
            Some("maxval") => {
                set_input_expr(&mut maxval, &arg.value, "maxval", function, line, column)?
            }
            Some("step") => set_input_expr(&mut step, &arg.value, "step", function, line, column)?,
            Some(other) => {
                return Err(Diagnostic::new(
                    format!("{function}() does not support the '{other}' argument"),
                    line,
                    column,
                ))
            }
            None => match position {
                0 => set_input_expr(
                    &mut default,
                    &arg.value,
                    "default value",
                    function,
                    line,
                    column,
                )?,
                1 => set_input_title(&mut title, &arg.value, function, line, column)?,
                _ => {
                    return Err(Diagnostic::new(
                        format!("{function}() accepts at most one default and one title"),
                        line,
                        column,
                    ))
                }
            },
        }
    }

    let Some(default) = default else {
        return Err(Diagnostic::new(
            format!("{function}() needs a default value"),
            line,
            column,
        ));
    };
    let title = title
        .filter(|title| !title.trim().is_empty())
        .map(|title| title.trim().to_string())
        .unwrap_or_else(|| name.to_string());
    if title.chars().count() > 60 {
        return Err(Diagnostic::new(
            "input title must be 60 characters or fewer",
            line,
            column,
        ));
    }

    if matches!(kind, InputKind::Bool | InputKind::Source)
        && (minval.is_some() || maxval.is_some() || step.is_some())
    {
        return Err(Diagnostic::new(
            format!("{function}() does not support minval, maxval, or step"),
            line,
            column,
        ));
    }

    let (default, min, max, step) = match kind {
        InputKind::Int => {
            let default = int_literal(default, "input.int default", line, column)?;
            let min = minval
                .map(|expr| int_literal(expr, "input.int minval", line, column))
                .transpose()?;
            let max = maxval
                .map(|expr| int_literal(expr, "input.int maxval", line, column))
                .transpose()?;
            let step = step
                .map(|expr| int_literal(expr, "input.int step", line, column))
                .transpose()?;
            if step.is_some_and(|step| step <= 0) {
                return Err(Diagnostic::new("input step must be positive", line, column));
            }
            check_range(
                default as f64,
                min.map(|v| v as f64),
                max.map(|v| v as f64),
                line,
                column,
            )?;
            (
                ScriptInputValue::Int(default),
                min.map(|v| v as f64),
                max.map(|v| v as f64),
                step.map(|v| v as f64),
            )
        }
        InputKind::Float => {
            let default = float_literal(default, "input.float default", line, column)?;
            let min = minval
                .map(|expr| float_literal(expr, "input.float minval", line, column))
                .transpose()?;
            let max = maxval
                .map(|expr| float_literal(expr, "input.float maxval", line, column))
                .transpose()?;
            let step = step
                .map(|expr| float_literal(expr, "input.float step", line, column))
                .transpose()?;
            if step.is_some_and(|step| step <= 0.0) {
                return Err(Diagnostic::new("input step must be positive", line, column));
            }
            check_range(default, min, max, line, column)?;
            (ScriptInputValue::Float(default), min, max, step)
        }
        InputKind::Bool => (
            ScriptInputValue::Bool(bool_literal(default, line, column)?),
            None,
            None,
            None,
        ),
        InputKind::Source => (
            ScriptInputValue::Source(source_literal(default, line, column)?),
            None,
            None,
            None,
        ),
    };

    Ok(InputDef {
        name: name.to_string(),
        kind,
        title,
        default,
        min,
        max,
        step,
    })
}

fn set_input_expr<'a>(
    slot: &mut Option<&'a Expr>,
    value: &'a Expr,
    argument: &str,
    function: &str,
    line: usize,
    column: usize,
) -> Result<()> {
    if slot.is_some() {
        return Err(Diagnostic::new(
            format!("{function}() received more than one {argument}"),
            line,
            column,
        ));
    }
    *slot = Some(value);
    Ok(())
}

fn set_input_title(
    slot: &mut Option<String>,
    value: &Expr,
    function: &str,
    line: usize,
    column: usize,
) -> Result<()> {
    if slot.is_some() {
        return Err(Diagnostic::new(
            format!("{function}() received more than one title"),
            line,
            column,
        ));
    }
    let Expr::String { value, .. } = value else {
        return Err(Diagnostic::new(
            "expected a string literal for the input title",
            line,
            column,
        ));
    };
    *slot = Some(value.clone());
    Ok(())
}

fn number_literal(expr: &Expr) -> Option<f64> {
    match expr {
        Expr::Number(value) => Some(*value),
        Expr::Unary {
            op: UnaryOp::Negate,
            expr,
            ..
        } => match expr.as_ref() {
            Expr::Number(value) => Some(-value),
            _ => None,
        },
        _ => None,
    }
}

fn int_literal(expr: &Expr, what: &str, line: usize, column: usize) -> Result<i64> {
    let value = number_literal(expr)
        .ok_or_else(|| Diagnostic::new(format!("{what} must be a whole number"), line, column))?;
    if !value.is_finite()
        || value.fract() != 0.0
        || value < i64::MIN as f64
        || value > i64::MAX as f64
    {
        return Err(Diagnostic::new(
            format!("{what} must be a whole number"),
            line,
            column,
        ));
    }
    Ok(value as i64)
}

fn float_literal(expr: &Expr, what: &str, line: usize, column: usize) -> Result<f64> {
    let value = number_literal(expr)
        .ok_or_else(|| Diagnostic::new(format!("{what} must be a number"), line, column))?;
    if !value.is_finite() {
        return Err(Diagnostic::new(
            format!("{what} must be a finite number"),
            line,
            column,
        ));
    }
    Ok(value)
}

fn bool_literal(expr: &Expr, line: usize, column: usize) -> Result<bool> {
    match expr {
        Expr::Bool(value) => Ok(*value),
        _ => Err(Diagnostic::new(
            "expected true or false for the input default",
            line,
            column,
        )),
    }
}

fn source_literal(expr: &Expr, line: usize, column: usize) -> Result<String> {
    let Expr::Ident { name, .. } = expr else {
        return Err(Diagnostic::new(
            "input.source default must be one of close, open, high, low, hl2, hlc3, ohlc4, volume",
            line,
            column,
        ));
    };
    if !INPUT_SOURCES.contains(&name.as_str()) {
        return Err(Diagnostic::new(
            format!(
                "unknown input.source '{}'; use close, open, high, low, hl2, hlc3, ohlc4, or volume",
                name
            ),
            line,
            column,
        ));
    }
    Ok(name.clone())
}

fn check_range(
    default: f64,
    min: Option<f64>,
    max: Option<f64>,
    line: usize,
    column: usize,
) -> Result<()> {
    if let (Some(min), Some(max)) = (min, max) {
        if min > max {
            return Err(Diagnostic::new(
                "input minval must not be greater than maxval",
                line,
                column,
            ));
        }
    }
    if min.is_some_and(|min| default < min) || max.is_some_and(|max| default > max) {
        return Err(Diagnostic::new(
            "input default is outside the minval/maxval range",
            line,
            column,
        ));
    }
    Ok(())
}
