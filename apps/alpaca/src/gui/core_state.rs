//! The handles every feature needs: resolved settings, the network monitor,
//! and the market clock.

use alpa_client::ResolveOptions;
use alpa_domain::Clock;
use std::sync::Arc;

pub struct CoreState {
    /// Resolved paths, profile and environment for background reads.
    pub options: ResolveOptions,
    /// HTTP/WebSocket activity for the developer panel.
    pub network: Arc<alpa_client::NetworkMonitor>,
    /// The exchange clock, once the first read returns.
    pub clock: Option<Clock>,
}
