//! Finnhub request errors. Messages never include the API key.

use thiserror::Error;

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, Error)]
pub enum Error {
    #[error("Finnhub rejected the API key")]
    Auth,
    #[error("Finnhub rate limit reached; try again shortly")]
    RateLimit,
    #[error("Finnhub request failed: {0}")]
    Http(String),
    #[error("Finnhub returned an invalid response: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Finnhub protocol error: {0}")]
    Protocol(String),
    #[error("fundamentals cache error: {0}")]
    Cache(String),
}
