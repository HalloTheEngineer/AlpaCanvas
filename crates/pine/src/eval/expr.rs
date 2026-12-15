//! Expression evaluation for the sequential runtime.

use super::value::{binary, equal, named_color, unary};
use super::{Context, Value};
use crate::ast::{BinaryOp, Expr};
use crate::builtins::{decimal, finite};
use crate::diagnostics::{Diagnostic, Result};

impl<'a> Context<'a> {
    pub(super) fn eval(&mut self, expr: &Expr) -> Result<Value> {
        match expr {
            Expr::Number(value) => Ok(Value::Number(*value)),
            Expr::String { value, .. } => Ok(Value::String(value.clone())),
            Expr::Color(value) => Ok(Value::Color(*value)),
            Expr::Bool(value) => Ok(Value::Bool(*value)),
            Expr::Na => Ok(Value::Na),
            Expr::Ident { name, line, column } => self.identifier(name, *line, *column),
            Expr::Unary {
                op,
                expr,
                line,
                column,
            } => {
                let value = self.eval(expr)?;
                self.tick(1, *line, *column)?;
                unary(*op, &value, *line, *column)
            }
            Expr::Binary {
                op,
                left,
                right,
                line,
                column,
            } => self.binary(*op, left, right, *line, *column),
            Expr::Ternary {
                condition,
                when_true,
                when_false,
                line,
                column,
            } => {
                self.tick(1, *line, *column)?;
                match self.eval(condition)?.truth() {
                    Some(true) => self.eval(when_true),
                    Some(false) => self.eval(when_false),
                    None => Ok(Value::Na),
                }
            }
            Expr::Switch {
                subject,
                arms,
                default,
                line,
                column,
            } => self.switch(subject.as_deref(), arms, default.as_deref(), *line, *column),
            Expr::Call {
                id,
                name,
                args,
                line,
                column,
            } => self.call(*id, name, args, *line, *column),
            Expr::Index {
                series,
                offset,
                line,
                column,
            } => self.index(series, offset, *line, *column),
        }
    }

    fn binary(
        &mut self,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
        line: usize,
        column: usize,
    ) -> Result<Value> {
        self.tick(1, line, column)?;
        if matches!(op, BinaryOp::And | BinaryOp::Or) {
            let left = self.eval(left)?;
            let is_and = op == BinaryOp::And;
            match left.truth() {
                Some(value) if value != is_and => Ok(Value::Bool(value)),
                Some(_) => Ok(self.eval(right)?.truth().map_or(Value::Na, Value::Bool)),
                None => {
                    let right = self.eval(right)?;
                    match right.truth() {
                        Some(value) if value != is_and => Ok(Value::Bool(value)),
                        _ => Ok(Value::Na),
                    }
                }
            }
        } else {
            let left = self.eval(left)?;
            let right = self.eval(right)?;
            binary(op, &left, &right, line, column)
        }
    }

    fn switch(
        &mut self,
        subject: Option<&Expr>,
        arms: &[(Expr, Expr)],
        default: Option<&Expr>,
        line: usize,
        column: usize,
    ) -> Result<Value> {
        self.tick(1, line, column)?;
        let subject = subject.map(|expr| self.eval(expr)).transpose()?;
        for (case, value) in arms {
            let matched = match &subject {
                Some(subject) => equal(subject, &self.eval(case)?).flatten().unwrap_or(false),
                None => self.eval(case)?.truth().unwrap_or(false),
            };
            if matched {
                return self.eval(value);
            }
        }
        match default {
            Some(default) => self.eval(default),
            None => Ok(Value::Na),
        }
    }

    fn index(&mut self, series: &Expr, offset: &Expr, line: usize, column: usize) -> Result<Value> {
        self.tick(1, line, column)?;
        let offset = match self.eval(offset)? {
            Value::Na => {
                return Err(Diagnostic::new(
                    "history offset must be a whole number",
                    line,
                    column,
                ));
            }
            value => value.number().ok_or_else(|| {
                Diagnostic::new("history offset must be a whole number", line, column)
            })?,
        };
        if !offset.is_finite() || offset.fract().abs() > 1e-9 || !(0.0..=5000.0).contains(&offset) {
            return Err(Diagnostic::new(
                "history offset must be a whole number from 0 to 5000",
                line,
                column,
            ));
        }
        let offset = offset as usize;
        let Expr::Ident {
            name,
            line: ident_line,
            column: ident_column,
        } = series
        else {
            return Err(Diagnostic::new(
                "history indexing is only supported on variables and bar fields",
                line,
                column,
            ));
        };
        self.history_value(name, offset, *ident_line, *ident_column)
    }

    pub(super) fn identifier(&mut self, name: &str, line: usize, column: usize) -> Result<Value> {
        if let Some(value) = self.variables.get(name) {
            return Ok(value.value.clone());
        }
        if let Some(color) = named_color(name) {
            return Ok(Value::Color(color));
        }
        if name == "ta.tr" {
            return Ok(self.true_range_at(self.bar));
        }
        if let Some(value) = self.bar_state(name) {
            return Ok(value);
        }
        if is_bar_field(name) {
            return Ok(self.bar_value(name, self.bar));
        }
        Err(Diagnostic::new(
            format!("unknown identifier '{name}'"),
            line,
            column,
        ))
    }

    fn history_value(
        &mut self,
        name: &str,
        offset: usize,
        line: usize,
        column: usize,
    ) -> Result<Value> {
        if let Some(variable) = self.variables.get(name) {
            let Some(index) = self.bar.checked_sub(offset) else {
                return Ok(Value::Na);
            };
            return Ok(variable.history.get(index).cloned().unwrap_or(Value::Na));
        }
        if name == "ta.tr" {
            let Some(index) = self.bar.checked_sub(offset) else {
                return Ok(Value::Na);
            };
            return Ok(self.true_range_at(index));
        }
        if self.bar_state(name).is_some() {
            return Err(Diagnostic::new(
                "barstate.* values cannot be indexed",
                line,
                column,
            ));
        }
        if is_bar_field(name) {
            let Some(index) = self.bar.checked_sub(offset) else {
                return Ok(Value::Na);
            };
            return Ok(self.bar_value(name, index));
        }
        Err(Diagnostic::new(
            format!("unknown identifier '{name}'"),
            line,
            column,
        ))
    }

    /// barstate.* values describe the bar being evaluated, so they have no
    /// history and are rejected by history indexing.
    fn bar_state(&self, name: &str) -> Option<Value> {
        match name {
            "barstate.islast" => Some(Value::Bool(self.bar + 1 == self.bars.len())),
            "barstate.isfirst" => Some(Value::Bool(self.bar == 0)),
            "barstate.isnew" => Some(Value::Bool(true)),
            _ => None,
        }
    }

    fn bar_value(&self, name: &str, index: usize) -> Value {
        let Some(bar) = self.bars.get(index) else {
            return Value::Na;
        };
        let number = match name {
            "open" => decimal(bar.open),
            "high" => decimal(bar.high),
            "low" => decimal(bar.low),
            "close" => decimal(bar.close),
            "volume" => Some(bar.volume as f64),
            "hl2" => average(&[bar.high, bar.low]),
            "hlc3" => average(&[bar.high, bar.low, bar.close]),
            "ohlc4" => average(&[bar.open, bar.high, bar.low, bar.close]),
            "bar_index" => return Value::Number(index as f64),
            _ => return Value::Na,
        };
        number.map(Value::Number).unwrap_or(Value::Na)
    }

    fn true_range_at(&self, index: usize) -> Value {
        let Some(bar) = self.bars.get(index) else {
            return Value::Na;
        };
        let Some(previous) = index.checked_sub(1).and_then(|index| self.bars.get(index)) else {
            return Value::Na;
        };
        let (Some(high), Some(low), Some(previous_close)) =
            (decimal(bar.high), decimal(bar.low), decimal(previous.close))
        else {
            return Value::Na;
        };
        let range = (high - low)
            .max((high - previous_close).abs())
            .max((low - previous_close).abs());
        finite(Some(range)).map(Value::Number).unwrap_or(Value::Na)
    }
}

fn is_bar_field(name: &str) -> bool {
    matches!(
        name,
        "open" | "high" | "low" | "close" | "volume" | "hl2" | "hlc3" | "ohlc4" | "bar_index"
    )
}

fn average(values: &[rust_decimal::Decimal]) -> Option<f64> {
    let mut total = 0.0;
    for value in values {
        total += decimal(*value)?;
    }
    finite(Some(total / values.len() as f64))
}
