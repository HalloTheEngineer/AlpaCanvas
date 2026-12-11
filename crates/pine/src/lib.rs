//! A small, sandboxed Pine-like script engine for chart indicators.
//!
//! The engine is deliberately not a Pine interpreter. It supports a
//! side-effect-free, vectorized subset: assignments, arithmetic, ternaries,
//! series history, common technical functions, and drawing statements. Plots
//! can carry per-line colors and styles, markers can be placed above or below
//! price bars, and bands and horizontal levels can be filled or drawn. There
//! are no loops, arrays, account calls, security requests, or I/O.

mod ast;
mod builtins;
mod diagnostics;
mod eval;
mod input;
mod lexer;
mod parser;

pub use ast::Meta;
pub use diagnostics::Diagnostic;
pub use eval::{evaluate, evaluate_with_inputs};
pub use input::{reconcile_inputs, InputDef, InputKind, INPUT_SOURCES, MAX_SCRIPT_INPUTS};

use alpa_domain::Bar;
use alpa_indicators::{IndicatorConfig, IndicatorParams, Output, ScriptInputValue};
use std::collections::BTreeMap;

/// Maximum source size accepted by the engine and the indicator config.
pub const MAX_SOURCE_BYTES: usize = alpa_indicators::MAX_SCRIPT_BYTES;
/// Maximum number of plot(), plotshape(), hline(), fill(), and bgcolor()
/// drawings per script.
pub const MAX_SCRIPT_PLOTS: usize = 4;
/// Maximum number of expression nodes in one script.
pub const MAX_AST_NODES: usize = 500;
/// Approximate ceiling on series values touched during one evaluation.
const MAX_OPERATIONS: u64 = 50_000_000;

pub(crate) type Series = Vec<Option<f64>>;

#[derive(Clone, Debug)]
pub struct Program {
    pub meta: Meta,
    pub inputs: Vec<InputDef>,
    pub(crate) statements: Vec<ast::Stmt>,
}

impl Program {
    /// Number of plot() statements.
    pub fn plot_count(&self) -> usize {
        self.statements
            .iter()
            .filter(|statement| matches!(statement, ast::Stmt::Plot { .. }))
            .count()
    }

    /// Number of plot(), plotshape(), hline(), fill(), and bgcolor() drawings.
    pub fn drawing_count(&self) -> usize {
        self.statements
            .iter()
            .filter(|statement| {
                matches!(
                    statement,
                    ast::Stmt::Plot { .. }
                        | ast::Stmt::PlotShape { .. }
                        | ast::Stmt::HLine { .. }
                        | ast::Stmt::Fill { .. }
                        | ast::Stmt::BgColor { .. }
                )
            })
            .count()
    }
}

/// Compile a script into a reusable program.
pub fn compile(source: &str) -> std::result::Result<Program, Diagnostic> {
    let source = source.trim();
    if source.is_empty() {
        return Err(Diagnostic::new("script is empty", 1, 1));
    }
    if source.len() > MAX_SOURCE_BYTES {
        return Err(Diagnostic::new(
            format!("script is larger than {MAX_SOURCE_BYTES} bytes"),
            1,
            1,
        ));
    }
    let tokens = lexer::lex(source)?;
    let script = parser::parse(tokens)?;
    let inputs = script
        .statements
        .iter()
        .filter_map(|statement| match statement {
            ast::Stmt::Input { def, .. } => Some(def.clone()),
            _ => None,
        })
        .collect();
    Ok(Program {
        meta: script.meta,
        inputs,
        statements: script.statements,
    })
}

/// Compile and evaluate a script against chart bars.
pub fn run(source: &str, bars: &[Bar]) -> std::result::Result<Output, Diagnostic> {
    let program = compile(source)?;
    evaluate(&program, bars)
}

/// Compile and evaluate a script with persisted input values.
pub fn run_with_inputs(
    source: &str,
    bars: &[Bar],
    inputs: &BTreeMap<String, ScriptInputValue>,
) -> std::result::Result<Output, Diagnostic> {
    let program = compile(source)?;
    evaluate_with_inputs(&program, bars, inputs)
}

/// Drop scripts that no longer compile and synchronize their pane preference
/// and title with the source. Native indicators are left untouched.
pub fn sanitize(indicators: &mut Vec<IndicatorConfig>) -> Vec<String> {
    let mut warnings = Vec::new();
    indicators.retain_mut(|config| {
        let source = match &config.params {
            IndicatorParams::Script { source, .. } => source.clone(),
            _ => return true,
        };
        match compile(&source) {
            Ok(program) => {
                let label = config.label();
                if let IndicatorParams::Script { overlay, .. } = &mut config.params {
                    *overlay = program.meta.overlay;
                }
                if config
                    .label
                    .as_deref()
                    .is_none_or(|label| label.trim().is_empty())
                {
                    config.label = program.meta.title.clone();
                }
                if let IndicatorParams::Script { inputs, .. } = &mut config.params {
                    for warning in reconcile_inputs(&program, inputs) {
                        warnings.push(format!("script '{label}': {warning}"));
                    }
                }
                true
            }
            Err(error) => {
                warnings.push(format!("ignoring script '{}': {error}", config.label()));
                false
            }
        }
    });
    warnings
}

pub fn validate_meta(source: &str) -> std::result::Result<Meta, Diagnostic> {
    compile(source).map(|program| program.meta)
}

#[cfg(test)]
mod tests;
