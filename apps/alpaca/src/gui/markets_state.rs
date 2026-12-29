//! The screener, the movers ranking, and saved screens: the market-scanning
//! features that are not the watchlist or the chart.

use crate::gui::movers::MoversState;
use crate::gui::screener::ScreenerState;
use alpa_domain::SavedScreen;

#[derive(Default)]
pub struct MarketsState {
    pub screener: ScreenerState,
    pub movers: MoversState,
    /// Screens the user saved from the screener.
    pub screens: Vec<SavedScreen>,
}
