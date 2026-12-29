//! The Account tab's equity view: range, display preferences, stream, and
//! per-request state.

use crate::gui::engine::StreamState;
use crate::gui::EquityRange;

pub struct EquityState {
    pub range: EquityRange,
    pub adjust_cashflows: bool,
    pub extended_hours: bool,
    pub show_stats: bool,
    pub percent_view: bool,
    /// Compare against the SPY benchmark line.
    pub benchmark: bool,
    pub stream: StreamState,
    pub loading: bool,
    pub error: Option<String>,
    /// Crosshair price and value under the pointer.
    pub hover: Option<(f64, f64)>,
}

impl Default for EquityState {
    fn default() -> Self {
        Self {
            range: EquityRange::default(),
            adjust_cashflows: false,
            extended_hours: false,
            show_stats: true,
            percent_view: false,
            benchmark: false,
            stream: StreamState::Connecting,
            loading: false,
            error: None,
            hover: None,
        }
    }
}
