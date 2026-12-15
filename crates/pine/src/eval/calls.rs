//! Function calls for the sequential evaluator.

use super::state::BuiltinState;
use super::{Context, Value};
use crate::ast::{Arg, Expr};
use crate::diagnostics::{Diagnostic, Result};

impl<'a> Context<'a> {
    pub(super) fn call(
        &mut self,
        id: u32,
        name: &str,
        args: &[Arg],
        line: usize,
        column: usize,
    ) -> Result<Value> {
        if name.starts_with("input.") {
            return Err(Diagnostic::new(
                "input.* declarations must be assigned at the top level",
                line,
                column,
            ));
        }
        if let Some(result) = self.object_call(name, args, line, column) {
            return result;
        }
        let name = name
            .strip_prefix("ta.")
            .or_else(|| name.strip_prefix("math."))
            .unwrap_or(name);
        self.tick(1, line, column)?;
        let value = match name {
            "sma" | "sum" => {
                reject_unknown(args, &["source", "length"], name, line, column)?;
                let source = self.number_arg(args, 0, "source", name, line, column)?;
                let period = self.length_arg(args, 1, name, line, column)?;
                self.ensure_period(id, period, line, column)?;
                let total = name == "sum";
                number(self.apply_state(id, || BuiltinState::rolling(period, total), source, None))
            }
            "ema" | "rma" => {
                reject_unknown(args, &["source", "length"], name, line, column)?;
                let source = self.number_arg(args, 0, "source", name, line, column)?;
                let period = self.length_arg(args, 1, name, line, column)?;
                self.ensure_period(id, period, line, column)?;
                let alpha = if name == "ema" {
                    2.0 / (period as f64 + 1.0)
                } else {
                    1.0 / period as f64
                };
                number(self.apply_state(
                    id,
                    || BuiltinState::exponential(period, alpha),
                    source,
                    None,
                ))
            }
            "wma" => {
                reject_unknown(args, &["source", "length"], name, line, column)?;
                let source = self.number_arg(args, 0, "source", name, line, column)?;
                let period = self.length_arg(args, 1, name, line, column)?;
                self.ensure_period(id, period, line, column)?;
                number(self.apply_state(id, || BuiltinState::wma(period), source, None))
            }
            "rsi" => {
                reject_unknown(args, &["source", "length"], name, line, column)?;
                let source = self.number_arg(args, 0, "source", name, line, column)?;
                let period = self.length_arg(args, 1, name, line, column)?;
                self.ensure_period(id, period, line, column)?;
                number(self.apply_state(id, || BuiltinState::rsi(period), source, None))
            }
            "highest" | "lowest" => {
                reject_unknown(args, &["source", "length"], name, line, column)?;
                let source = self.number_arg(args, 0, "source", name, line, column)?;
                let period = self.length_arg(args, 1, name, line, column)?;
                self.ensure_period(id, period, line, column)?;
                let high = name == "highest";
                number(self.apply_state(id, || BuiltinState::extremum(period, high), source, None))
            }
            "atr" => {
                reject_unknown(args, &["length"], name, line, column)?;
                let period = self.length_arg(args, 0, name, line, column)?;
                self.ensure_period(id, period, line, column)?;
                number(self.apply_state(id, || BuiltinState::atr(period), None, None))
            }
            "tr" => {
                reject_unknown(args, &[], name, line, column)?;
                number(self.apply_state(id, BuiltinState::tr, None, None))
            }
            "change" => {
                reject_unknown(args, &["source", "length"], name, line, column)?;
                let source = self.number_arg(args, 0, "source", name, line, column)?;
                let period = if arg(args, 1, "length").is_some() {
                    self.length_arg(args, 1, name, line, column)?
                } else {
                    1
                };
                self.ensure_period(id, period, line, column)?;
                number(self.apply_state(id, || BuiltinState::change(period), source, None))
            }
            "stdev" => {
                reject_unknown(args, &["source", "length"], name, line, column)?;
                let source = self.number_arg(args, 0, "source", name, line, column)?;
                let period = self.length_arg(args, 1, name, line, column)?;
                self.ensure_period(id, period, line, column)?;
                number(self.apply_state(id, || BuiltinState::stdev(period), source, None))
            }
            "barssince" => {
                reject_unknown(args, &["condition"], name, line, column)?;
                let condition = self.number_arg(args, 0, "condition", name, line, column)?;
                number(self.apply_state(id, BuiltinState::barssince, condition, None))
            }
            "valuewhen" => {
                reject_unknown(
                    args,
                    &["condition", "source", "occurrence"],
                    name,
                    line,
                    column,
                )?;
                let condition = self.number_arg(args, 0, "condition", name, line, column)?;
                let source = self.number_arg(args, 1, "source", name, line, column)?;
                let occurrence = if arg(args, 2, "occurrence").is_some() {
                    self.whole_arg(args, 2, "occurrence", 0, 10, name, line, column)?
                } else {
                    0
                };
                number(self.apply_state(
                    id,
                    || BuiltinState::valuewhen(occurrence),
                    condition,
                    source,
                ))
            }
            "rising" | "falling" => {
                reject_unknown(args, &["source", "length"], name, line, column)?;
                let source = self.number_arg(args, 0, "source", name, line, column)?;
                let period = self.length_arg(args, 1, name, line, column)?;
                self.ensure_period(id, period, line, column)?;
                let rising = name == "rising";
                number(self.apply_state(
                    id,
                    || BuiltinState::direction(period, rising),
                    source,
                    None,
                ))
            }
            "crossover" | "crossunder" => {
                reject_unknown(args, &["a", "b"], name, line, column)?;
                let left = self.number_arg(args, 0, "a", name, line, column)?;
                let right = self.number_arg(args, 1, "b", name, line, column)?;
                let over = name == "crossover";
                number(self.apply_state(id, || BuiltinState::cross(over), left, right))
            }
            "nz" => {
                reject_unknown(args, &["source", "replacement"], name, line, column)?;
                let source = self.value_arg(args, 0, "source", name, line, column)?;
                if !source.is_na() {
                    return Ok(source);
                }
                if arg(args, 1, "replacement").is_some() {
                    self.value_arg(args, 1, "replacement", name, line, column)?
                } else {
                    Value::Number(0.0)
                }
            }
            "na" => {
                reject_unknown(args, &["source"], name, line, column)?;
                let source = self.value_arg(args, 0, "source", name, line, column)?;
                return Ok(Value::Bool(source.is_na()));
            }
            "abs" | "sqrt" | "log" | "round" | "floor" | "ceil" => {
                reject_unknown(args, &["source"], name, line, column)?;
                let source = self.number_arg(args, 0, "source", name, line, column)?;
                match source {
                    None => Value::Na,
                    Some(value) => {
                        let result = match name {
                            "abs" => value.abs(),
                            "sqrt" => value.sqrt(),
                            "log" => value.ln(),
                            "round" => value.round(),
                            "floor" => value.floor(),
                            _ => value.ceil(),
                        };
                        if result.is_finite() {
                            Value::Number(result)
                        } else {
                            Value::Na
                        }
                    }
                }
            }
            "min" | "max" | "pow" => {
                reject_unknown(args, &["a", "b"], name, line, column)?;
                let left = self.number_arg(args, 0, "a", name, line, column)?;
                let right = self.number_arg(args, 1, "b", name, line, column)?;
                match (left, right) {
                    (Some(left), Some(right)) => {
                        let result = match name {
                            "min" => left.min(right),
                            "max" => left.max(right),
                            _ => left.powf(right),
                        };
                        if result.is_finite() {
                            Value::Number(result)
                        } else {
                            Value::Na
                        }
                    }
                    _ => Value::Na,
                }
            }
            "color.new" => {
                reject_unknown(args, &["color", "transp"], name, line, column)?;
                let base = self.value_arg(args, 0, "color", name, line, column)?;
                let transparency = if arg(args, 1, "transp").is_some() {
                    self.number_arg(args, 1, "transp", name, line, column)?
                        .unwrap_or(0.0)
                        .clamp(0.0, 100.0)
                } else {
                    0.0
                };
                match base {
                    Value::Na => Value::Na,
                    Value::Color(rgba) => {
                        let alpha = (255.0 * (1.0 - transparency / 100.0)).round() as u32;
                        Value::Color((rgba & 0xffff_ff00) | alpha.min(255))
                    }
                    other => {
                        return Err(Diagnostic::new(
                            format!("color.new() needs a colour, found {}", other.describe()),
                            line,
                            column,
                        ));
                    }
                }
            }
            _ => {
                return Err(Diagnostic::new(
                    format!("unknown function '{name}'"),
                    line,
                    column,
                ));
            }
        };
        Ok(value)
    }

    fn ensure_period(&self, id: u32, period: usize, line: usize, column: usize) -> Result<()> {
        if let Some(state) = self.states.get(&id) {
            if state.period() != Some(period) {
                return Err(Diagnostic::new("length must be constant", line, column));
            }
        }
        Ok(())
    }

    fn apply_state(
        &mut self,
        id: u32,
        create: impl FnOnce() -> BuiltinState,
        first: Option<f64>,
        second: Option<f64>,
    ) -> Option<f64> {
        let bar = self.bars.get(self.bar).cloned()?;
        let state = self.states.entry(id).or_insert_with(create);
        state.step(&bar, first, second)
    }

    fn value_arg(
        &mut self,
        args: &[Arg],
        index: usize,
        name: &str,
        function: &str,
        line: usize,
        column: usize,
    ) -> Result<Value> {
        let Some(expr) = arg(args, index, name) else {
            return Err(Diagnostic::new(
                format!("{function}() needs a {name} argument"),
                line,
                column,
            ));
        };
        self.eval(expr)
    }

    fn number_arg(
        &mut self,
        args: &[Arg],
        index: usize,
        name: &str,
        function: &str,
        line: usize,
        column: usize,
    ) -> Result<Option<f64>> {
        let value = self.value_arg(args, index, name, function, line, column)?;
        if value.is_na() {
            return Ok(None);
        }
        match value.number() {
            Some(value) => Ok(Some(value)),
            None => Err(Diagnostic::new(
                format!(
                    "{function}() needs a numeric {name}, found {}",
                    value.describe()
                ),
                line,
                column,
            )),
        }
    }

    fn length_arg(
        &mut self,
        args: &[Arg],
        index: usize,
        function: &str,
        line: usize,
        column: usize,
    ) -> Result<usize> {
        self.whole_arg(args, index, "length", 1, 5000, function, line, column)
    }

    #[allow(clippy::too_many_arguments)]
    fn whole_arg(
        &mut self,
        args: &[Arg],
        index: usize,
        name: &str,
        minimum: usize,
        maximum: usize,
        function: &str,
        line: usize,
        column: usize,
    ) -> Result<usize> {
        let Some(value) = self.number_arg(args, index, name, function, line, column)? else {
            return Err(Diagnostic::new(
                format!("{name} must be a whole number"),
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
        let value = value as usize;
        if value < minimum || value > maximum {
            return Err(Diagnostic::new(
                format!("{name} must be between {minimum} and {maximum}"),
                line,
                column,
            ));
        }
        Ok(value)
    }
}

fn number(value: Option<f64>) -> Value {
    value.map(Value::Number).unwrap_or(Value::Na)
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
