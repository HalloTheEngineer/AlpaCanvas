//! Error type shared by auth, HTTP, and streaming.

use std::time::Duration;
use thiserror::Error;

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, Error)]
pub enum Error {
    #[error("authentication required for profile {profile:?}")]
    NoCredentials { profile: String },

    #[error("{0}")]
    Config(String),

    #[error("{0}")]
    Secret(String),

    #[error("OAuth tokens cannot authenticate market-data streams; use API keys")]
    OAuthStream,

    #[error("HTTP {status}: {message}")]
    Api {
        status: u16,
        message: String,
        hint: Option<String>,
        retry_after: Option<Duration>,
    },

    #[error("network error: {0}")]
    Network(#[from] reqwest::Error),

    #[error("could not decode response: {0}")]
    Decode(#[from] serde_json::Error),

    #[error("websocket error: {0}")]
    Ws(String),

    #[error("{0}")]
    Stream(String),
}

impl Error {
    pub fn hint(&self) -> Option<&str> {
        match self {
            Self::NoCredentials { .. } => Some(
                "Sign in from the desktop app, run `alpa login`, or export \
                 ALPACA_API_KEY and ALPACA_SECRET_KEY.",
            ),
            Self::OAuthStream => {
                Some("Streaming requires API keys. Create them in the Alpaca dashboard.")
            }
            Self::Api { hint, .. } => hint.as_deref(),
            _ => None,
        }
    }

    pub fn is_auth(&self) -> bool {
        match self {
            Self::NoCredentials { .. } => true,
            Self::Api { status, .. } => *status == 401 || *status == 403,
            _ => false,
        }
    }

    pub fn status(&self) -> Option<u16> {
        match self {
            Self::Api { status, .. } => Some(*status),
            _ => None,
        }
    }

    /// True when the API rejected the instrument itself rather than the
    /// connection or credentials.
    pub fn is_symbol_not_found(&self) -> bool {
        match self {
            Self::Api {
                status, message, ..
            } => {
                if *status == 404 {
                    return true;
                }
                if *status != 422 {
                    return false;
                }
                let message = message.to_ascii_lowercase();
                message.contains("symbol")
                    || message.contains("not found")
                    || message.contains("no bars")
            }
            _ => false,
        }
    }
}

pub(crate) fn api_error(status: u16, body: &[u8], retry_after: Option<Duration>) -> Error {
    let parsed: serde_json::Value = serde_json::from_slice(body).unwrap_or_default();
    let mut message = parsed
        .get("message")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| String::from_utf8_lossy(body).trim().to_string());
    if message.is_empty() {
        message = format!("request failed with status {status}");
    }
    Error::Api {
        status,
        message,
        hint: hint_for(status).map(str::to_string),
        retry_after,
    }
}

fn hint_for(status: u16) -> Option<&'static str> {
    match status {
        401 => Some(
            "Check the API key and secret (or sign in again with OAuth), and make sure the paper/live mode matches the account.",
        ),
        403 => Some(
            "Forbidden: check account permissions, market-data subscription, or paper/live mode.",
        ),
        404 => Some("Not found: check the symbol or endpoint."),
        422 => Some("Validation error: check quantity, price, symbol, and order type."),
        429 => Some("Rate limited: the client retries briefly; slow down if this persists."),
        _ => None,
    }
}
