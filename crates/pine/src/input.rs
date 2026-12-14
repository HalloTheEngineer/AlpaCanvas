//! Typed script inputs and persisted override resolution.

use crate::Program;
use alpa_indicators::ScriptInputValue;
use std::collections::BTreeMap;

/// Upper bound on input declarations in one script.
pub const MAX_SCRIPT_INPUTS: usize = 128;

/// Series accepted by `input.source`.
pub const INPUT_SOURCES: [&str; 8] = [
    "close", "open", "high", "low", "hl2", "hlc3", "ohlc4", "volume",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputKind {
    Int,
    Float,
    Bool,
    Source,
}

impl InputKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Int => "Integer",
            Self::Float => "Number",
            Self::Bool => "Boolean",
            Self::Source => "Source",
        }
    }

    pub const fn id(self) -> &'static str {
        match self {
            Self::Int => "int",
            Self::Float => "float",
            Self::Bool => "bool",
            Self::Source => "source",
        }
    }
}

/// One input declared with `input.*`.
#[derive(Clone, Debug, PartialEq)]
pub struct InputDef {
    pub name: String,
    pub kind: InputKind,
    pub title: String,
    pub default: ScriptInputValue,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: Option<f64>,
}

impl InputDef {
    /// Coerce a stored value to this input's type and bounds.
    ///
    /// Whole-number floats are accepted for integer inputs and integers for
    /// float inputs, which keeps hand-written TOML forgiving without changing
    /// the script-facing type.
    pub fn normalize(&self, value: &ScriptInputValue) -> Option<ScriptInputValue> {
        match self.kind {
            InputKind::Int => {
                let value = match value {
                    ScriptInputValue::Int(value) => *value,
                    ScriptInputValue::Float(value)
                        if value.is_finite()
                            && value.fract() == 0.0
                            && *value >= i64::MIN as f64
                            && *value <= i64::MAX as f64 =>
                    {
                        *value as i64
                    }
                    _ => return None,
                };
                if !in_bounds(value as f64, self.min, self.max) {
                    return None;
                }
                Some(ScriptInputValue::Int(value))
            }
            InputKind::Float => {
                let value = match value {
                    ScriptInputValue::Int(value) => *value as f64,
                    ScriptInputValue::Float(value) => *value,
                    _ => return None,
                };
                if !in_bounds(value, self.min, self.max) {
                    return None;
                }
                Some(ScriptInputValue::Float(value))
            }
            InputKind::Bool => match value {
                ScriptInputValue::Bool(value) => Some(ScriptInputValue::Bool(*value)),
                _ => None,
            },
            InputKind::Source => match value {
                ScriptInputValue::Source(value) if INPUT_SOURCES.contains(&value.as_str()) => {
                    Some(ScriptInputValue::Source(value.clone()))
                }
                _ => None,
            },
        }
    }

    pub fn resolve(&self, values: &BTreeMap<String, ScriptInputValue>) -> ScriptInputValue {
        values
            .get(&self.name)
            .and_then(|value| self.normalize(value))
            .unwrap_or_else(|| self.default.clone())
    }
}

fn in_bounds(value: f64, min: Option<f64>, max: Option<f64>) -> bool {
    value.is_finite()
        && min.is_none_or(|minimum| value >= minimum)
        && max.is_none_or(|maximum| value <= maximum)
}

/// Keep only stored values that still match the compiled script.
///
/// Unknown keys, wrong types, and out-of-range values are removed so the
/// evaluator and GUI fall back to the declared default.
pub fn reconcile_inputs(
    program: &Program,
    values: &mut BTreeMap<String, ScriptInputValue>,
) -> Vec<String> {
    let mut warnings = Vec::new();
    values.retain(|name, value| {
        let Some(def) = program.inputs.iter().find(|def| def.name == *name) else {
            warnings.push(format!("ignoring unknown script input '{name}'"));
            return false;
        };
        let Some(normalized) = def.normalize(value) else {
            warnings.push(format!(
                "ignoring invalid value for script input '{name}'; using its default"
            ));
            return false;
        };
        *value = normalized;
        true
    });
    warnings
}
