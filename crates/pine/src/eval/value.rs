//! Typed runtime values and operators.

use crate::ast::{BinaryOp, UnaryOp, VarType};
use crate::diagnostics::{Diagnostic, Result};

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Value {
    Number(f64),
    Bool(bool),
    String(String),
    Color(u32),
    /// Handle to a script line, label, or box drawing object.
    Line(u32),
    Label(u32),
    Box(u32),
    Na,
}

impl Value {
    /// Numeric projection used by plots and arithmetic. Booleans read as 1/0.
    pub(crate) fn number(&self) -> Option<f64> {
        match self {
            Self::Number(value) => Some(*value),
            Self::Bool(value) => Some(if *value { 1.0 } else { 0.0 }),
            Self::Na => None,
            Self::String(_) | Self::Color(_) | Self::Line(_) | Self::Label(_) | Self::Box(_) => {
                None
            }
        }
    }

    /// Three-valued truthiness: `None` means `na`.
    pub(crate) fn truth(&self) -> Option<bool> {
        match self {
            Self::Bool(value) => Some(*value),
            Self::Number(value) => Some(*value != 0.0),
            Self::Na => None,
            Self::String(_) | Self::Color(_) | Self::Line(_) | Self::Label(_) | Self::Box(_) => {
                None
            }
        }
    }

    pub(crate) fn fits(&self, var_type: VarType) -> bool {
        match self {
            Self::Na => true,
            Self::Bool(_) => var_type == VarType::Bool,
            Self::Number(value) => match var_type {
                VarType::Int => value.fract().abs() < 1e-9,
                VarType::Float => true,
                _ => false,
            },
            Self::String(_) => var_type == VarType::String,
            Self::Color(_) => var_type == VarType::Color,
            Self::Line(_) => var_type == VarType::Line,
            Self::Label(_) => var_type == VarType::Label,
            Self::Box(_) => var_type == VarType::Box,
        }
    }

    pub(crate) fn describe(&self) -> &'static str {
        match self {
            Self::Number(_) => "a number",
            Self::Bool(_) => "a boolean",
            Self::String(_) => "a string",
            Self::Color(_) => "a colour",
            Self::Line(_) => "a line",
            Self::Label(_) => "a label",
            Self::Box(_) => "a box",
            Self::Na => "na",
        }
    }

    pub(crate) fn is_na(&self) -> bool {
        match self {
            Self::Na => true,
            Self::Number(value) => !value.is_finite(),
            _ => false,
        }
    }
}

pub(crate) fn check_type(var_type: Option<VarType>, value: &Value, line: usize) -> Result<()> {
    if let Some(var_type) = var_type {
        if !value.fits(var_type) {
            return Err(Diagnostic::new(
                format!(
                    "expected {} for this variable, found {}",
                    var_type.label(),
                    value.describe()
                ),
                line,
                1,
            ));
        }
    }
    Ok(())
}

pub(crate) fn unary(op: UnaryOp, value: &Value, line: usize, column: usize) -> Result<Value> {
    match op {
        UnaryOp::Not => Ok(value.truth().map_or(Value::Na, |value| Value::Bool(!value))),
        UnaryOp::Negate => match value {
            Value::Na => Ok(Value::Na),
            Value::Number(value) => Ok(Value::Number(-value)),
            Value::Bool(value) => Ok(Value::Number(if *value { -1.0 } else { -0.0 })),
            other => Err(Diagnostic::new(
                format!("cannot negate {}", other.describe()),
                line,
                column,
            )),
        },
    }
}

pub(crate) fn binary(
    op: BinaryOp,
    left: &Value,
    right: &Value,
    line: usize,
    column: usize,
) -> Result<Value> {
    match op {
        BinaryOp::And | BinaryOp::Or => {
            return Ok(match (left.truth(), right.truth()) {
                (Some(left), Some(right)) => Value::Bool(if op == BinaryOp::And {
                    left && right
                } else {
                    left || right
                }),
                (Some(false), None) if op == BinaryOp::And => Value::Bool(false),
                (Some(true), None) if op == BinaryOp::Or => Value::Bool(true),
                _ => Value::Na,
            });
        }
        BinaryOp::Equal | BinaryOp::NotEqual => {
            let equal = equal(left, right).ok_or_else(|| {
                Diagnostic::new(
                    format!(
                        "cannot compare {} with {}",
                        left.describe(),
                        right.describe()
                    ),
                    line,
                    column,
                )
            })?;
            let Some(equal) = equal else {
                return Ok(Value::Na);
            };
            return Ok(Value::Bool(if op == BinaryOp::Equal {
                equal
            } else {
                !equal
            }));
        }
        _ => {}
    }

    if let (Value::String(left), Value::String(right)) = (left, right) {
        return match op {
            BinaryOp::Less => Ok(Value::Bool(left < right)),
            BinaryOp::LessEqual => Ok(Value::Bool(left <= right)),
            BinaryOp::Greater => Ok(Value::Bool(left > right)),
            BinaryOp::GreaterEqual => Ok(Value::Bool(left >= right)),
            _ => Err(Diagnostic::new(
                "strings only support comparison and equality",
                line,
                column,
            )),
        };
    }

    let (Some(left), Some(right)) = (left.number(), right.number()) else {
        if left.is_na() || right.is_na() {
            return Ok(Value::Na);
        }
        return Err(Diagnostic::new(
            format!(
                "cannot combine {} with {}",
                left.describe(),
                right.describe()
            ),
            line,
            column,
        ));
    };

    let value = match op {
        BinaryOp::Add => left + right,
        BinaryOp::Subtract => left - right,
        BinaryOp::Multiply => left * right,
        BinaryOp::Divide => {
            if right == 0.0 {
                return Ok(Value::Na);
            }
            left / right
        }
        BinaryOp::Remainder => {
            if right == 0.0 {
                return Ok(Value::Na);
            }
            left % right
        }
        BinaryOp::Less => return Ok(Value::Bool(left < right)),
        BinaryOp::LessEqual => return Ok(Value::Bool(left <= right)),
        BinaryOp::Greater => return Ok(Value::Bool(left > right)),
        BinaryOp::GreaterEqual => return Ok(Value::Bool(left >= right)),
        BinaryOp::Equal | BinaryOp::NotEqual | BinaryOp::And | BinaryOp::Or => unreachable!(),
    };
    Ok(if value.is_finite() {
        Value::Number(value)
    } else {
        Value::Na
    })
}

/// Equality result, or `None` when either side is `na`.
pub(crate) fn equal(left: &Value, right: &Value) -> Option<Option<bool>> {
    match (left, right) {
        (Value::Na, _) | (_, Value::Na) => Some(None),
        (Value::String(left), Value::String(right)) => Some(Some(left == right)),
        (Value::Color(left), Value::Color(right)) => Some(Some(left == right)),
        _ => match (left.number(), right.number()) {
            (Some(left), Some(right)) => Some(Some(left == right)),
            _ => None,
        },
    }
}

pub(crate) fn series_value(value: Value, what: &str, line: usize) -> Result<Option<f64>> {
    match value {
        Value::Number(value) => Ok(Some(value)),
        Value::Bool(value) => Ok(Some(if value { 1.0 } else { 0.0 })),
        Value::Na => Ok(None),
        Value::String(_) => Err(Diagnostic::new(
            format!("strings cannot be plotted; {what} needs a number"),
            line,
            1,
        )),
        Value::Color(_) => Err(Diagnostic::new(
            format!("colours cannot be plotted; {what} needs a number"),
            line,
            1,
        )),
        Value::Line(_) | Value::Label(_) | Value::Box(_) => Err(Diagnostic::new(
            format!("drawing objects cannot be plotted; {what} needs a number"),
            line,
            1,
        )),
    }
}

/// A small named-colour palette shared with the drawing surface.
pub(crate) fn named_color(name: &str) -> Option<u32> {
    let rgb = match name {
        "color.aqua" | "color.cyan" => 0x00ffff,
        "color.black" => 0x000000,
        "color.blue" => 0x0000ff,
        "color.fuchsia" | "color.magenta" => 0xff00ff,
        "color.gray" | "color.grey" => 0x808080,
        "color.green" => 0x008000,
        "color.lime" => 0x00ff00,
        "color.maroon" => 0x800000,
        "color.navy" => 0x000080,
        "color.olive" => 0x808000,
        "color.orange" => 0xffa500,
        "color.purple" => 0x800080,
        "color.red" => 0xff0000,
        "color.silver" => 0xc0c0c0,
        "color.teal" => 0x008080,
        "color.white" => 0xffffff,
        "color.yellow" => 0xffff00,
        _ => return None,
    };
    Some((rgb << 8) | 0xff)
}
