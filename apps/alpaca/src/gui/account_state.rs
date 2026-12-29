//! Broker data: assets, positions, orders, the account equity curve and its
//! benchmark, and the two market streams that feed them.

use crate::gui::engine::StreamState;
use alpa_domain::{Asset, BenchmarkSeries, Order, PortfolioHistory, Position};

pub struct AccountState {
    pub assets: Vec<Asset>,
    pub positions: Vec<Position>,
    pub orders: Vec<Order>,
    pub positions_visible: bool,
    pub tv_account: Option<String>,
    pub crypto_stream: StreamState,
    pub equity: Option<PortfolioHistory>,
    pub benchmark: Option<BenchmarkSeries>,
    pub benchmark_loading: bool,
    pub benchmark_error: Option<String>,
}

impl Default for AccountState {
    fn default() -> Self {
        Self {
            assets: Vec::new(),
            positions: Vec::new(),
            orders: Vec::new(),
            positions_visible: true,
            tv_account: None,
            crypto_stream: StreamState::Connecting,
            equity: None,
            benchmark: None,
            benchmark_loading: false,
            benchmark_error: None,
        }
    }
}
