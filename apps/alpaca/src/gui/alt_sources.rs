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

/// Whether a release slot has already passed for today, exchange-local. A row
/// whose slot is over is a report that happened, not one to look forward to.
pub(crate) fn slot_passed(hour: &str, now: chrono::DateTime<chrono::Utc>) -> bool {
    let clock = alpa_chart::et_clock(now).time();
    match hour.trim().to_ascii_lowercase().as_str() {
        "bmo" => clock >= chrono::NaiveTime::from_hms_opt(9, 30, 0).expect("time"),
        "amc" => clock >= chrono::NaiveTime::from_hms_opt(20, 0, 0).expect("time"),
        "dmh" => clock >= chrono::NaiveTime::from_hms_opt(16, 0, 0).expect("time"),
        _ => false,
    }
}

/// The release slot a Finnhub `hour` names, as a label rather than a claim
/// about the minute. A row that names no slot gets no suffix: "time not
/// confirmed" on every line is noise, not information.
pub(crate) fn slot_label(hour: &str) -> Option<&'static str> {
    match hour.trim().to_ascii_lowercase().as_str() {
        "bmo" => Some("before open"),
        "amc" => Some("after close"),
        "dmh" => Some("during hours"),
        _ => None,
    }
}
