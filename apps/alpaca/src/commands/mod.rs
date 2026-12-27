//! CLI command implementations.

mod news;
mod read;
mod research;
mod screen;
mod tv;
mod verify;
mod watch;
mod webull;

pub use crate::tv_login::{
    handle_deeplink as tv_handle, login as tv_login, logout as tv_logout,
    restore_handler_command as tv_restore_handler, status as tv_status,
};
pub use news::news;
pub use read::{account, bars, clock, doctor, orders, positions, BarsRequest};
pub use research::{research, ResearchCliRequest};
pub use screen::{screen, ScreenRequest};
pub use tv::{
    history as tv_history, quote as tv_quote, resolve as tv_resolve, search as tv_search,
    stream as tv_stream,
};
pub use verify::verify;
pub use watch::watch;
mod webull_cli;
pub use webull::{
    bars as webull_bars, calendar as webull_calendar, dividends as webull_dividends,
    lookup as webull_lookup, movers as webull_movers, quote as webull_quote,
    screen as webull_screen, screen_request as webull_screen_request, search as webull_search,
    splits as webull_splits,
};
pub use webull_cli::WebullCommand;

use alpa_client::{AlpacaClient, Auth, Error, ResolveOptions};
use chrono::{DateTime, NaiveDate, Utc};

pub(super) fn parse_timestamp(value: &str, name: &str) -> Result<DateTime<Utc>, Error> {
    if let Ok(timestamp) = DateTime::parse_from_rfc3339(value) {
        return Ok(timestamp.with_timezone(&Utc));
    }
    if let Ok(date) = NaiveDate::parse_from_str(value, "%Y-%m-%d") {
        let time = if name == "end" {
            date.and_hms_opt(23, 59, 59)
        } else {
            date.and_hms_opt(0, 0, 0)
        };
        return Ok(time.expect("valid time of day").and_utc());
    }
    Err(Error::Config(format!(
        "invalid {name} {value:?}; use RFC3339 or YYYY-MM-DD"
    )))
}

async fn client(options: &ResolveOptions) -> Result<AlpacaClient, Error> {
    let auth = Auth::resolve(options)?;
    for warning in &auth.warnings {
        eprintln!("warning: {warning}");
    }
    if auth.live {
        eprintln!("! LIVE account ({})", auth.base_url);
    }
    AlpacaClient::new(auth)
}
