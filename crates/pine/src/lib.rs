//! A small, sandboxed Pine-like script engine for chart indicators.
//!
//! The engine is deliberately not a Pine interpreter. It supports a
//! side-effect-free, vectorized subset: assignments, arithmetic, ternaries,
//! series history, common technical functions, and plot statements. There are
//! no loops, arrays, account calls, security requests, or I/O.

mod ast;
mod builtins;
mod diagnostics;
mod eval;
mod lexer;
mod parser;

pub use ast::Meta;
pub use diagnostics::Diagnostic;
pub use eval::evaluate;

use alpa_domain::Bar;
use alpa_indicators::Output;
use alpa_indicators::{IndicatorConfig, IndicatorParams};

/// Maximum source size accepted by the engine and the indicator config.
pub const MAX_SOURCE_BYTES: usize = alpa_indicators::MAX_SCRIPT_BYTES;
/// Maximum number of plot() statements in one script.
pub const MAX_SCRIPT_PLOTS: usize = 4;
/// Maximum number of expression nodes in one script.
pub const MAX_AST_NODES: usize = 500;
/// Approximate ceiling on series values touched during one evaluation.
const MAX_OPERATIONS: u64 = 50_000_000;

pub(crate) type Series = Vec<Option<f64>>;

#[derive(Clone, Debug)]
pub struct Program {
    pub meta: Meta,
    pub(crate) statements: Vec<ast::Stmt>,
}

impl Program {
    pub fn plot_count(&self) -> usize {
        self.statements
            .iter()
            .filter(|statement| matches!(statement, ast::Stmt::Plot { .. }))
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
    Ok(Program {
        meta: script.meta,
        statements: script.statements,
    })
}

/// Compile and evaluate a script against chart bars.
pub fn run(source: &str, bars: &[Bar]) -> std::result::Result<Output, Diagnostic> {
    let program = compile(source)?;
    evaluate(&program, bars)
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
