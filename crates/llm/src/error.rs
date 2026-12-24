use thiserror::Error;

#[derive(Debug, Error)]
pub enum LlmError {
    #[error("LLM configuration error: {0}")]
    Config(String),
    #[error("LLM request cancelled")]
    Cancelled,
    #[error("LLM request timed out")]
    Timeout,
    #[error("LLM HTTP {status}: {message}")]
    Http { status: u16, message: String },
    #[error("LLM transport error: {0}")]
    Transport(String),
    #[error("LLM protocol error: {0}")]
    Protocol(String),
    #[error("LLM feature is not supported: {0}")]
    Unsupported(String),
}

pub type Result<T> = std::result::Result<T, LlmError>;
