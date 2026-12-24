use crate::{AgentError, Result};
use alpa_llm::ToolSpec;
use async_trait::async_trait;
use serde_json::Value;
use std::{collections::BTreeMap, sync::Arc};
use tokio_util::sync::CancellationToken;

#[async_trait]
pub trait AgentTool: Send + Sync {
    fn spec(&self) -> ToolSpec;

    async fn call(&self, arguments: Value, cancel: CancellationToken) -> Result<Value>;
}

/// Only registered tools are visible to the model and executable by the runner.
#[derive(Clone, Default)]
pub struct ToolRegistry {
    tools: BTreeMap<String, Arc<dyn AgentTool>>,
}

impl ToolRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, tool: Arc<dyn AgentTool>) -> Result<()> {
        let spec = tool.spec();
        if spec.name.trim().is_empty() {
            return Err(AgentError::Tool("tool name cannot be empty".to_string()));
        }
        if self.tools.contains_key(&spec.name) {
            return Err(AgentError::Tool(format!("duplicate tool {}", spec.name)));
        }
        self.tools.insert(spec.name, tool);
        Ok(())
    }

    pub fn with_tool(mut self, tool: Arc<dyn AgentTool>) -> Result<Self> {
        self.register(tool)?;
        Ok(self)
    }

    /// Copy this registry without one tool, leaving the original untouched.
    pub fn without(&self, name: &str) -> Self {
        let mut tools = self.tools.clone();
        tools.remove(name);
        Self { tools }
    }

    pub fn get(&self, name: &str) -> Option<Arc<dyn AgentTool>> {
        self.tools.get(name).cloned()
    }

    pub fn definitions(&self) -> Vec<ToolSpec> {
        self.tools.values().map(|tool| tool.spec()).collect()
    }

    pub fn len(&self) -> usize {
        self.tools.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tools.is_empty()
    }
}
