//! TradingView protocol errors.

use thiserror::Error;

pub type Result<T, E = TvError> = std::result::Result<T, E>;

#[derive(Debug, Error)]
pub enum TvError {
    #[error("websocket error: {0}")]
    WebSocket(String),

    #[error("http error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("invalid websocket frame: {0}")]
    Frame(String),

    #[error("decode error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("protocol error: {0}")]
    Protocol(String),

    #[error("symbol not found: {0}")]
    Symbol(String),

    #[error("not entitled: {0}")]
    Entitlement(String),

    #[error("authentication failed: {0}")]
    Auth(String),

    #[error("timed out waiting for {0}")]
    Timeout(&'static str),
}
