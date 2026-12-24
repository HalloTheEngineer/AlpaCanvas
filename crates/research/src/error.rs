use alpa_agent::AgentError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ResearchError {
    #[error("research configuration error: {0}")]
    Config(String),
    #[error("research data error: {0}")]
    Data(String),
    #[error("web search error: {0}")]
    Web(String),
    #[error("research store error: {0}")]
    Store(String),
    #[error("research protocol error: {0}")]
    Protocol(String),
    #[error("research run cancelled")]
    Cancelled,
    #[error("research run exceeded its deadline")]
    DeadlineExceeded,
    #[error(transparent)]
    Agent(#[from] AgentError),
}

pub type Result<T> = std::result::Result<T, ResearchError>;
