//! The watchlist pane's own state.
//!
//! The saved lists, their sort, the metric fetch behind the optional columns,
//! and the Webull snapshot popover belong to one feature, so they live in one
//! store instead of four AppState fields.

use crate::gui::state::Watchlist;
use crate::gui::{watch_snapshots, watch_sort};

#[derive(Default)]
pub struct WatchlistState {
    /// Saved lists, in the order the rail shows them.
    pub lists: Vec<Watchlist>,
    pub sort: watch_sort::WatchSort,
    /// Sort-metric rows for the optional columns.
    pub metrics: watch_sort::WatchMetricState,
    /// Guest snapshot popover state.
    pub snapshots: watch_snapshots::SnapshotsState,
}
