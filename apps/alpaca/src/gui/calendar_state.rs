//! Per-view state for the Calendar tab.
//!
//! Keeping the five views in one struct is the first step of giving each
//! feature its own store: the calendar code can later take a
//! `&mut CalendarState` instead of borrowing the whole application.

use crate::gui::{
    calendar_dividends, calendar_splits, calendar_us, watch_dividends, watch_earnings,
};

#[derive(Default)]
pub struct CalendarState {
    /// Next scheduled earnings per watchlist symbol.
    pub watch_earnings: watch_earnings::EarningsState,
    /// Next dividend ex-date per watchlist symbol.
    pub watch_dividends: watch_dividends::DividendState,
    /// Opt-in U.S.-wide earnings window.
    pub us: calendar_us::CalendarUsState,
    /// Opt-in U.S.-wide split window.
    pub splits: calendar_splits::SplitsState,
    /// Opt-in U.S.-wide dividend window.
    pub dividends: calendar_dividends::DividendsState,
}
