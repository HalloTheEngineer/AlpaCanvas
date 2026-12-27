//! The documented providers behind a Webull-free build.
//!
//! Earnings dates come from Finnhub's calendar endpoint, and corporate actions
//! from Alpaca's. Both are documented APIs, so they run whether or not the
//! opt-in guest capability is enabled. Nothing here is inferred: a provider
//! that is missing reports why.

use alpa_client::{AlpacaClient, Auth, NetworkMonitor, NetworkTap, ResolveOptions};
use std::sync::Arc;

/// A Finnhub service for the configured key.
pub(crate) fn finnhub(options: &ResolveOptions) -> Result<alpa_finnhub::Service, String> {
    let key = crate::fundamentals::load_key(options)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| {
            "Finnhub API key is not set; add it in Settings → Screener fundamentals or set FINNHUB_API_KEY"
                .to_string()
        })?;
    alpa_finnhub::Service::discover(key).map_err(|error| error.to_string())
}

/// The key is configured without saying what it is.
pub(crate) fn finnhub_configured(options: &ResolveOptions) -> bool {
    crate::fundamentals::load_key(options)
        .ok()
        .flatten()
        .is_some()
}

/// An Alpaca client for the resolved credentials.
pub(crate) fn alpaca(
    options: &ResolveOptions,
    monitor: &Arc<NetworkMonitor>,
) -> Result<AlpacaClient, String> {
    let auth = Auth::resolve(options).map_err(|error| {
        let mut message = error.to_string();
        if let Some(hint) = error.hint() {
            message.push_str(" — ");
            message.push_str(hint);
        }
        message
    })?;
    AlpacaClient::with_network(auth, NetworkTap::new(monitor)).map_err(|error| error.to_string())
}

/// The window a calendar read asks for, in days around today.
pub(crate) fn window(
    today: chrono::NaiveDate,
    back: u64,
    ahead: u64,
) -> (chrono::NaiveDate, chrono::NaiveDate) {
    (
        today
            .checked_sub_days(chrono::Days::new(back))
            .unwrap_or(today),
        today
            .checked_add_days(chrono::Days::new(ahead))
            .unwrap_or(today),
    )
}

/// The release slot a Finnhub `hour` names, as a label rather than a claim
/// about the minute.
pub(crate) fn slot_label(hour: &str) -> &'static str {
    match hour.trim().to_ascii_lowercase().as_str() {
        "bmo" => "before open",
        "amc" => "after close",
        "dmh" => "during hours",
        _ => "time not confirmed",
    }
}
