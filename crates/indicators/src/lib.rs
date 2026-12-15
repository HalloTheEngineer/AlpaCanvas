//! Pure technical-indicator calculations and configuration.
//!
//! The crate has no GTK or rendering dependencies. It returns aligned value
//! series (one entry per input bar, `None` during warm-up) so the chart shell
//! only has to map values to pixels.

pub mod calc;
pub mod config;
pub mod input;

mod ultimate;

pub use calc::{
    compute, FillValues, HLineStyle, Incremental, LabelStyle, LineRole, LineStyle, LineValues,
    MarkerLocation, Output, PlotColor, PlotStyle, ScriptBox, ScriptLabel, ScriptLine,
    ScriptObjects, ShapeStyle,
};
pub use config::{valid_hex, IndicatorConfig, IndicatorKind, IndicatorParams, Pane, PlotConfig};

/// Default line styles for an indicator family, in plot order.
///
/// The editor uses this to show each plot's real default color and width
/// instead of the instance color. Scripts choose their styles in code and
/// return no rows. Values are empty; only roles and styles matter here.
pub fn default_plot_lines(params: &IndicatorParams) -> Vec<LineValues> {
    if matches!(params, IndicatorParams::Script { .. }) {
        return Vec::new();
    }
    compute(params, &[]).plot_lines().cloned().collect()
}
pub use input::ScriptInputValue;

use std::collections::BTreeSet;

/// Upper bound on a script indicator's source size.
pub const MAX_SCRIPT_BYTES: usize = 128 * 1024;
/// More than four stacked oscillator panes would leave no room for price.
pub const MAX_PANE_INDICATORS: usize = 4;
/// Hard cap on configured instances, including overlays.
pub const MAX_INDICATORS: usize = 16;

#[derive(Debug, Default)]
pub struct NormalizeResult {
    pub indicators: Vec<IndicatorConfig>,
    pub warnings: Vec<String>,
}

/// Validate persisted indicators, drop unusable entries, assign unique IDs,
/// and enforce the pane/total caps. Order is preserved.
pub fn normalize(configs: Vec<IndicatorConfig>) -> NormalizeResult {
    let mut output = Vec::new();
    let mut warnings = Vec::new();
    let mut used_ids = BTreeSet::new();
    let mut pane_count = 0;
    for mut config in configs {
        if output.len() >= MAX_INDICATORS {
            warnings.push(format!(
                "ignoring indicators past the {MAX_INDICATORS} limit"
            ));
            break;
        }
        if let Err(error) = config.validate() {
            warnings.push(format!("ignoring invalid indicator: {error}"));
            continue;
        }
        if config.visible && config.pane() == Pane::Separate {
            if pane_count >= MAX_PANE_INDICATORS {
                warnings.push(format!(
                    "ignoring {}: at most {MAX_PANE_INDICATORS} separate panes",
                    config.label()
                ));
                continue;
            }
            pane_count += 1;
        }
        config.ensure_id(&mut used_ids);
        output.push(config);
    }
    NormalizeResult {
        indicators: output,
        warnings,
    }
}

#[cfg(test)]
mod tests;
