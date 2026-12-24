use crate::{LlmError, Result};
use std::{fmt, time::Duration};
use zeroize::Zeroize;

/// A zeroized credential whose debug representation is always redacted.
#[derive(Clone)]
pub struct ApiKey(String);

impl ApiKey {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for ApiKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("[REDACTED]")
    }
}

impl Drop for ApiKey {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

#[derive(Clone)]
pub struct OpenAiConfig {
    /// Base URL such as <https://provider.example/v1>.
    pub base_url: String,
    pub model: String,
    pub api_key: ApiKey,
    pub timeout: Duration,
}

impl fmt::Debug for OpenAiConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("OpenAiConfig")
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("api_key", &self.api_key)
            .field("timeout", &self.timeout)
            .finish()
    }
}

impl OpenAiConfig {
    pub fn new(
        base_url: impl Into<String>,
        model: impl Into<String>,
        api_key: impl Into<String>,
    ) -> Result<Self> {
        let model = model.into();
        let api_key = api_key.into();
        if model.trim().is_empty() || api_key.trim().is_empty() {
            return Err(LlmError::Config(
                "base URL, model, and API key are required".to_string(),
            ));
        }
        Self::new_with_optional_key(base_url, model, Some(api_key))
    }

    /// Build a transport configuration for providers that optionally allow
    /// unauthenticated local access. An empty model is permitted here so the
    /// same configuration can be used for `/models` discovery.
    pub fn new_with_optional_key(
        base_url: impl Into<String>,
        model: impl Into<String>,
        api_key: Option<String>,
    ) -> Result<Self> {
        let base_url = base_url.into().trim().trim_end_matches('/').to_string();
        let model = model.into().trim().to_string();
        let api_key = api_key.unwrap_or_default().trim().to_string();
        if base_url.is_empty() {
            return Err(LlmError::Config("base URL is required".to_string()));
        }
        reqwest::Url::parse(&base_url)
            .map_err(|error| LlmError::Config(format!("invalid base URL: {error}")))?;
        Ok(Self {
            base_url,
            model,
            api_key: ApiKey::new(api_key),
            timeout: Duration::from_secs(120),
        })
    }

    pub fn has_api_key(&self) -> bool {
        !self.api_key.expose().is_empty()
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Read standard OpenAI-compatible settings without printing the key.
    /// ALPA_LLM_* variables take precedence over OPENAI_* variables.
    pub fn from_env() -> Result<Option<Self>> {
        let read = |primary: &str, fallback: &str| {
            std::env::var(primary)
                .ok()
                .filter(|value| !value.trim().is_empty())
                .or_else(|| {
                    std::env::var(fallback)
                        .ok()
                        .filter(|value| !value.trim().is_empty())
                })
        };
        let base_url = read("ALPA_LLM_BASE_URL", "OPENAI_BASE_URL");
        let model = read("ALPA_LLM_MODEL", "OPENAI_MODEL");
        let api_key = read("ALPA_LLM_API_KEY", "OPENAI_API_KEY");
        match (base_url, model, api_key) {
            (Some(base_url), Some(model), Some(api_key)) => {
                Self::new(base_url, model, api_key).map(Some)
            }
            (None, None, None) => Ok(None),
            _ => Err(LlmError::Config(
                "set ALPA_LLM_BASE_URL, ALPA_LLM_MODEL, and ALPA_LLM_API_KEY together".to_string(),
            )),
        }
    }
}
