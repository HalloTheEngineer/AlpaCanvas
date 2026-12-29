//! What the chart is showing: the symbol, its exact listing, and the
//! timeframe. Every read of these belongs to the chart selection, not to the
//! whole application.

use alpa_domain::Timeframe;
use std::collections::HashMap;

pub struct ChartSelectionState {
    pub symbol: String,
    /// The Webull listing the series was built for. Two venues can share a
    /// symbol, so the symbol alone does not identify a series.
    pub listing: Option<u64>,
    /// Exact listings last used by the chart, including symbols it has left.
    pub listings: HashMap<String, u64>,
    /// Pushed when the selection changes so in-flight reads can be cancelled.
    pub generation: tokio::sync::watch::Sender<u64>,
    pub timeframe: Timeframe,
}
