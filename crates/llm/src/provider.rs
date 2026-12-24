use crate::{LlmError, LlmRequest, LlmResponse, ModelInfo, Result, StreamEvent};
use async_trait::async_trait;
use tokio_util::sync::CancellationToken;

#[async_trait]
pub trait LlmProvider: Send + Sync {
    fn name(&self) -> &str;

    async fn complete(&self, request: LlmRequest, cancel: CancellationToken)
        -> Result<LlmResponse>;

    /// Stream a response while retaining an aggregated result for the agent.
    /// Providers with native streaming override this method; the default is a
    /// compatibility fallback for simple providers and mocks.
    async fn stream(
        &self,
        mut request: LlmRequest,
        cancel: CancellationToken,
        events: async_channel::Sender<StreamEvent>,
    ) -> Result<LlmResponse> {
        request.stream = false;
        let response = self.complete(request, cancel).await?;
        if !response.content.is_empty() {
            let _ = events
                .send(StreamEvent::Delta {
                    text: response.content.clone(),
                })
                .await;
        }
        for call in &response.tool_calls {
            let _ = events
                .send(StreamEvent::ToolCall { call: call.clone() })
                .await;
        }
        let _ = events
            .send(StreamEvent::Usage {
                usage: response.usage.clone(),
            })
            .await;
        let _ = events.send(StreamEvent::Done).await;
        Ok(response)
    }

    async fn list_models(&self, _cancel: CancellationToken) -> Result<Vec<ModelInfo>> {
        Err(LlmError::Unsupported("model listing".to_string()))
    }
}

/// A provider used when no cloud configuration is available. It fails
/// explicitly; research can still return a partial, deterministic report.
#[derive(Debug, Default)]
pub struct UnavailableProvider;

#[async_trait]
impl LlmProvider for UnavailableProvider {
    fn name(&self) -> &str {
        "unavailable"
    }

    async fn complete(
        &self,
        _request: LlmRequest,
        _cancel: CancellationToken,
    ) -> Result<LlmResponse> {
        Err(LlmError::Config(
            "no LLM provider is configured; set ALPA_LLM_BASE_URL, ALPA_LLM_MODEL, and ALPA_LLM_API_KEY".to_string(),
        ))
    }
}
