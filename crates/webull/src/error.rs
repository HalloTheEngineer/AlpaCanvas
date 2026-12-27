//! Webull guest request and data errors. Messages never include credentials.

use thiserror::Error;

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, Error)]
pub enum Error {
    #[error("Webull rejected the request")]
    Auth,
    #[error("Webull rate limit reached; try again shortly")]
    RateLimit,
    #[error("Webull request failed: {0}")]
    Http(String),
    #[error("Webull returned an invalid response: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Webull data is incomplete: {0}")]
    Data(String),
    #[error("Webull cache error: {0}")]
    Cache(String),
}
