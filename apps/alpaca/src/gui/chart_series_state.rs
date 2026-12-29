//! The chart's loaded series and quotes: bars per symbol/timeframe, the
//! history request state, the quote book, and the keys that need a redraw or
//! are currently served by a fallback provider.

use crate::gui::app::QuoteState;
use crate::gui::history::HistoryLoad;
use alpa_domain::{Bar, Timeframe};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub struct ChartSeriesState {
    pub bars: HashMap<(String, Timeframe), Vec<Bar>>,
    pub history: HashMap<(String, Timeframe), HistoryLoad>,
    pub quotes: HashMap<String, QuoteState>,
    /// Quote keys whose rendered values changed since the last frame.
    pub dirty: HashSet<String>,
    /// Keys drawn from a fallback provider, so live merges stay out.
    pub fallback: HashSet<(String, Timeframe)>,
}
