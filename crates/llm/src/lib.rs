//! Provider-independent language-model contracts and OpenAI-compatible transport.
//!
//! The crate deliberately has no GTK or market-data dependencies. Credentials
//! are accepted by the transport, never included in messages or debug output.

mod config;
mod error;
mod mock;
mod openai;
mod provider;
mod types;

pub use config::{ApiKey, OpenAiConfig};
pub use error::{LlmError, Result};
pub use mock::MockProvider;
pub use openai::OpenAiProvider;
pub use provider::{LlmProvider, UnavailableProvider};
pub use types::{
    LlmRequest, LlmResponse, Message, ModelInfo, ResponseMetrics, Role, StreamEvent, ToolCall,
    ToolSpec, Usage,
};
