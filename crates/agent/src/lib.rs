//! Bounded, provider-independent agent execution.

mod error;
mod registry;
mod runner;
mod types;

pub use error::{AgentError, Result};
pub use registry::{AgentTool, ToolRegistry};
pub use runner::{AgentRunner, EventSink};
pub use types::{
    AgentEvent, AgentOutcome, AgentRequest, AgentRun, EventKind, DEFAULT_MAX_DURATION,
    DEFAULT_MAX_STEPS, DEFAULT_MAX_TOOL_CALLS,
};
