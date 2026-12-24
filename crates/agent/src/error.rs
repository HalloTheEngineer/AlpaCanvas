use alpa_llm::LlmError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AgentError {
    #[error(transparent)]
    Llm(#[from] LlmError),
    #[error("agent run cancelled")]
    Cancelled,
    #[error("agent run exceeded its deadline")]
    DeadlineExceeded,
    #[error("agent run exceeded the {0}-step limit")]
    StepLimit(usize),
    #[error("agent run exceeded the {0}-tool-call limit")]
    ToolLimit(usize),
    #[error("agent tool error: {0}")]
    Tool(String),
    #[error("agent event error: {0}")]
    Event(String),
}

pub type Result<T> = std::result::Result<T, AgentError>;
