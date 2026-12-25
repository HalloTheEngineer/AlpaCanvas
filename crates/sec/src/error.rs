//! SEC request and data errors. Messages never include credentials.

use thiserror::Error;

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, Error)]
pub enum Error {
    #[error(
        "SEC rejected the request; EDGAR requires a contact User-Agent, so set ALPA_DATA_USER_AGENT to \"Your Name you@example.com\""
    )]
    Auth,
    #[error("SEC rate limit reached; try again shortly")]
    RateLimit,
    #[error("SEC request failed: {0}")]
    Http(String),
    #[error("SEC returned an invalid response: {0}")]
    Json(#[from] serde_json::Error),
    #[error("SEC data is incomplete: {0}")]
    Data(String),
    #[error("SEC cache error: {0}")]
    Cache(String),
}
