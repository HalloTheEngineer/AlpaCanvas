use crate::{
    LlmError, LlmProvider, LlmRequest, LlmResponse, ModelInfo, ResponseMetrics, Result, Usage,
};
use async_trait::async_trait;
use std::{collections::VecDeque, sync::Mutex};
use tokio_util::sync::CancellationToken;

/// Scriptable provider for deterministic agent and protocol tests.
#[derive(Debug)]
pub struct MockProvider {
    name: String,
    responses: Mutex<VecDeque<Result<LlmResponse>>>,
    models: Vec<ModelInfo>,
}

impl MockProvider {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            responses: Mutex::new(VecDeque::new()),
            models: Vec::new(),
        }
    }

    pub fn with_models(mut self, models: Vec<ModelInfo>) -> Self {
        self.models = models;
        self
    }

    pub fn push_response(&self, response: LlmResponse) {
        self.responses
            .lock()
            .expect("mock responses")
            .push_back(Ok(response));
    }

    pub fn push_error(&self, error: LlmError) {
        self.responses
            .lock()
            .expect("mock responses")
            .push_back(Err(error));
    }

    pub fn response(content: impl Into<String>) -> LlmResponse {
        LlmResponse {
            content: content.into(),
            usage: Usage {
                prompt_tokens: Some(10),
                completion_tokens: Some(5),
                total_tokens: Some(15),
            },
            metrics: ResponseMetrics {
                duration_ms: 1,
                ttft_ms: Some(1),
                tokens_per_second: Some(5.0),
            },
            ..LlmResponse::default()
        }
    }
}

#[async_trait]
impl LlmProvider for MockProvider {
    fn name(&self) -> &str {
        &self.name
    }

    async fn complete(
        &self,
        _request: LlmRequest,
        cancel: CancellationToken,
    ) -> Result<LlmResponse> {
        if cancel.is_cancelled() {
            return Err(LlmError::Cancelled);
        }
        self.responses
            .lock()
            .expect("mock responses")
            .pop_front()
            .unwrap_or_else(|| Ok(Self::response("mock response")))
    }

    async fn list_models(&self, _cancel: CancellationToken) -> Result<Vec<ModelInfo>> {
        Ok(self.models.clone())
    }
}
