//! Shared, non-secret AI provider configuration and credential resolution.

use alpa_client::{AiConfig, Error, NamedSecrets, Paths, ResolveOptions};
use alpa_llm::OpenAiConfig;
#[cfg(feature = "gui")]
use alpa_llm::{LlmProvider, OpenAiProvider};
use std::collections::BTreeSet;
#[cfg(feature = "gui")]
use tokio_util::sync::CancellationToken;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AiProvider {
    OpenAi,
    OpenRouter,
    Ollama,
    Custom,
}

impl AiProvider {
    #[cfg(feature = "gui")]
    pub const ALL: [Self; 4] = [Self::OpenAi, Self::OpenRouter, Self::Ollama, Self::Custom];

    pub const fn id(self) -> &'static str {
        match self {
            Self::OpenAi => "openai",
            Self::OpenRouter => "openrouter",
            Self::Ollama => "ollama",
            Self::Custom => "custom",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::OpenAi => "OpenAI",
            Self::OpenRouter => "OpenRouter",
            Self::Ollama => "Ollama (local)",
            Self::Custom => "Custom OpenAI-compatible",
        }
    }

    pub const fn default_base_url(self) -> &'static str {
        match self {
            Self::OpenAi => "https://api.openai.com/v1",
            Self::OpenRouter => "https://openrouter.ai/api/v1",
            Self::Ollama => "http://127.0.0.1:11434/v1",
            Self::Custom => "",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "openai" | "open-ai" => Some(Self::OpenAi),
            "openrouter" | "open-router" => Some(Self::OpenRouter),
            "ollama" | "local" => Some(Self::Ollama),
            "custom" | "openai-compatible" | "compatible" => Some(Self::Custom),
            _ => None,
        }
    }

    pub fn infer(base_url: &str) -> Self {
        let base = base_url.trim().trim_end_matches('/');
        if base == Self::OpenAi.default_base_url() {
            Self::OpenAi
        } else if base == Self::OpenRouter.default_base_url() {
            Self::OpenRouter
        } else if base == Self::Ollama.default_base_url() {
            Self::Ollama
        } else {
            Self::Custom
        }
    }

    pub fn requires_api_key(self, base_url: &str) -> bool {
        match self {
            Self::Ollama | Self::Custom => !is_loopback_url(base_url),
            Self::OpenAi | Self::OpenRouter => true,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct AiSettings {
    pub provider: AiProvider,
    pub base_url: String,
    pub model: String,
    pub models: Vec<String>,
    configured: bool,
}

impl std::fmt::Debug for AiSettings {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AiSettings")
            .field("provider", &self.provider)
            .field("base_url", &display_base_url(&self.base_url))
            .field("model", &self.model)
            .field("models", &self.models)
            .field("configured", &self.configured)
            .finish()
    }
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            provider: AiProvider::OpenAi,
            base_url: AiProvider::OpenAi.default_base_url().to_string(),
            model: String::new(),
            models: Vec::new(),
            configured: false,
        }
    }
}

impl AiSettings {
    pub fn load(options: &ResolveOptions) -> Result<Self, Error> {
        let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
        let global = paths.load_global()?;
        match global.ai {
            Some(config) => Self::from_config(config),
            None => Ok(Self::default()),
        }
    }

    /// Load the values shown by interactive selectors. Environment endpoint
    /// and model overrides are visible here, while credentials remain separate.
    #[cfg(any(feature = "gui", test))]
    pub fn load_effective(options: &ResolveOptions) -> Result<Self, Error> {
        let settings = Self::load(options)?;
        let env = AiEnvironment::from_process()?;
        let has_environment = env.has_any();
        Ok(settings.apply_environment(env.base_url, env.model, env.provider, has_environment))
    }

    #[cfg(any(feature = "gui", test))]
    fn apply_environment(
        mut self,
        base_url: Option<String>,
        model: Option<String>,
        provider: Option<AiProvider>,
        has_environment: bool,
    ) -> Self {
        let infer_provider = base_url.is_some() && !self.configured && provider.is_none();
        if let Some(provider) = provider {
            self.provider = provider;
        }
        if let Some(base_url) = base_url {
            self.base_url = base_url;
        }
        if infer_provider {
            self.provider = AiProvider::infer(&self.base_url);
        }
        if let Some(model) = model {
            self.model = model;
        }
        if has_environment {
            self.configured = true;
        }
        self
    }

    #[cfg(any(feature = "gui", test))]
    pub fn save(&self, options: &ResolveOptions) -> Result<(), Error> {
        self.validate_for_save()?;
        let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
        let mut global = paths.load_global()?;
        global.ai = Some(self.to_config());
        paths.save_global(&global)?;
        Ok(())
    }

    #[cfg(any(feature = "gui", test))]
    pub const fn configured(&self) -> bool {
        self.configured
    }

    #[cfg(feature = "gui")]
    pub fn mark_configured(&mut self) {
        self.configured = true;
    }

    #[cfg(any(feature = "gui", test))]
    pub fn select_provider(&mut self, provider: AiProvider) {
        self.provider = provider;
        self.base_url = provider.default_base_url().to_string();
        self.model.clear();
        self.models.clear();
        self.configured = true;
    }

    #[cfg(any(feature = "gui", test))]
    pub fn validate_for_save(&self) -> Result<(), Error> {
        if !self.base_url.trim().is_empty() {
            validate_base_url(&self.base_url)?;
        }
        if !self.model.trim().is_empty() {
            validate_model(&self.model)?;
        }
        Ok(())
    }

    fn from_config(config: AiConfig) -> Result<Self, Error> {
        let provider = match config.provider.as_deref() {
            Some(value) => AiProvider::parse(value).ok_or_else(|| {
                Error::Config(format!(
                    "unknown saved AI provider {value:?}; use OpenAI, OpenRouter, Ollama, or Custom"
                ))
            })?,
            None => AiProvider::infer(config.base_url.as_deref().unwrap_or_default()),
        };
        let base_url = config
            .base_url
            .unwrap_or_else(|| provider.default_base_url().to_string());
        Ok(Self {
            provider,
            base_url: base_url.trim().trim_end_matches('/').to_string(),
            model: config.model.unwrap_or_default().trim().to_string(),
            models: clean_models(config.models),
            configured: true,
        })
    }

    #[cfg(any(feature = "gui", test))]
    fn to_config(&self) -> AiConfig {
        AiConfig {
            provider: Some(self.provider.id().to_string()),
            base_url: Some(self.base_url.trim().trim_end_matches('/').to_string()),
            model: Some(self.model.trim().to_string()),
            models: clean_models(self.models.clone()),
        }
    }
}

pub struct ResolvedAi {
    pub provider: AiProvider,
    pub base_url: String,
    pub model: String,
    api_key: Option<String>,
}

impl ResolvedAi {
    pub fn openai_config(&self) -> Result<OpenAiConfig, Error> {
        OpenAiConfig::new_with_optional_key(
            self.base_url.clone(),
            self.model.clone(),
            self.api_key.clone(),
        )
        .map_err(|error| Error::Config(error.to_string()))
    }
}

#[derive(Default)]
struct AiEnvironment {
    base_url: Option<String>,
    model: Option<String>,
    api_key: Option<String>,
    provider: Option<AiProvider>,
}

impl AiEnvironment {
    fn from_process() -> Result<Self, Error> {
        let provider = read_env_value("ALPA_LLM_PROVIDER")
            .as_deref()
            .map(|value| {
                AiProvider::parse(value).ok_or_else(|| {
                    Error::Config(format!(
                        "unknown AI provider {value:?}; use OpenAI, OpenRouter, Ollama, or Custom"
                    ))
                })
            })
            .transpose()?;
        Ok(Self {
            base_url: read_env("ALPA_LLM_BASE_URL", "OPENAI_BASE_URL"),
            model: read_env("ALPA_LLM_MODEL", "OPENAI_MODEL"),
            api_key: read_env("ALPA_LLM_API_KEY", "OPENAI_API_KEY"),
            provider,
        })
    }

    fn has_any(&self) -> bool {
        self.base_url.is_some()
            || self.model.is_some()
            || self.api_key.is_some()
            || self.provider.is_some()
    }
}

/// Resolve a research transport. Explicit Research endpoint/model selections
/// win over environment and saved values; otherwise environment values win
/// over saved values. An explicit model override wins over both, and
/// environment credentials always win over saved credentials.
pub fn resolve_research(
    options: &ResolveOptions,
    settings: Option<AiSettings>,
    model_override: Option<String>,
) -> Result<Option<ResolvedAi>, Error> {
    let explicit = settings.is_some();
    let settings = match settings {
        Some(settings) => settings,
        None => AiSettings::load(options)?,
    };
    resolve_inner(options, &settings, explicit, model_override, true)
}

/// Resolve only the endpoint and credential needed for model discovery. A
/// model is deliberately not required for this operation.
#[cfg(feature = "gui")]
pub fn resolve_models(
    options: &ResolveOptions,
    settings: &AiSettings,
) -> Result<ResolvedAi, Error> {
    resolve_inner(options, settings, true, None, false)?
        .ok_or_else(|| Error::Config("AI provider is not configured".to_string()))
}

fn resolve_inner(
    options: &ResolveOptions,
    settings: &AiSettings,
    explicit: bool,
    model_override: Option<String>,
    require_model: bool,
) -> Result<Option<ResolvedAi>, Error> {
    let env = AiEnvironment::from_process()?;
    resolve_inner_with_environment(
        options,
        settings,
        explicit,
        model_override,
        require_model,
        &env,
    )
}

fn resolve_inner_with_environment(
    options: &ResolveOptions,
    settings: &AiSettings,
    explicit: bool,
    model_override: Option<String>,
    require_model: bool,
    env: &AiEnvironment,
) -> Result<Option<ResolvedAi>, Error> {
    let has_environment = env.has_any();
    if !explicit && !settings.configured && !has_environment && model_override.is_none() {
        return Ok(None);
    }

    let base_url = if explicit {
        settings.base_url.clone()
    } else {
        env.base_url
            .clone()
            .unwrap_or_else(|| settings.base_url.clone())
    };
    let provider = if explicit {
        settings.provider
    } else if let Some(provider) = env.provider {
        provider
    } else if env.base_url.is_some() && !settings.configured {
        AiProvider::infer(&base_url)
    } else {
        settings.provider
    };
    let model = model_override
        .or_else(|| if explicit { None } else { env.model.clone() })
        .unwrap_or_else(|| settings.model.clone());
    let has_configuration = explicit
        || settings.configured
        || has_environment
        || !settings.model.trim().is_empty()
        || !settings.models.is_empty();
    if !has_configuration {
        return Ok(None);
    }
    if base_url.trim().is_empty() {
        return Err(Error::Config(
            "AI base URL is not configured; choose a provider in Settings → AI".to_string(),
        ));
    }
    validate_base_url(&base_url)?;
    if require_model && model.trim().is_empty() {
        return Err(Error::Config(
            "AI model is not configured; choose a model in Settings → AI or set ALPA_LLM_MODEL"
                .to_string(),
        ));
    }
    if !model.trim().is_empty() {
        validate_model(&model)?;
    }

    let requires_key = provider.requires_api_key(&base_url);
    let api_key = match env.api_key.clone() {
        Some(key) => Some(key),
        None if requires_key => load_stored_key(options, provider)?,
        None => None,
    };
    if requires_key && api_key.is_none() {
        return Err(Error::Config(
            "AI API key is not configured; add it in Settings → AI or set ALPA_LLM_API_KEY"
                .to_string(),
        ));
    }
    Ok(Some(ResolvedAi {
        provider,
        base_url: base_url.trim().trim_end_matches('/').to_string(),
        model: model.trim().to_string(),
        api_key,
    }))
}

#[cfg(feature = "gui")]
pub async fn fetch_models(
    options: &ResolveOptions,
    settings: &AiSettings,
) -> Result<Vec<String>, Error> {
    let resolved = resolve_models(options, settings)?;
    let provider = OpenAiProvider::new(resolved.openai_config()?)
        .map_err(|error| Error::Config(error.to_string()))?;
    let models = provider
        .list_models(CancellationToken::new())
        .await
        .map_err(|error| Error::Stream(error.to_string()))?;
    let models = clean_models(models.into_iter().map(|model| model.id).collect());
    if models.is_empty() {
        return Err(Error::Stream(
            "the provider returned no usable model IDs".to_string(),
        ));
    }
    Ok(models)
}

fn read_env(primary: &str, fallback: &str) -> Option<String> {
    read_env_value(primary).or_else(|| read_env_value(fallback))
}

fn read_env_value(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .map(|value| value.trim().to_string())
}

fn validate_base_url(value: &str) -> Result<(), Error> {
    let value = value.trim();
    let parsed = reqwest::Url::parse(value)
        .map_err(|error| Error::Config(format!("invalid AI base URL: {error}")))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(Error::Config(
            "AI base URL must use HTTP for loopback or HTTPS".to_string(),
        ));
    }
    if !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return Err(Error::Config(
            "AI base URL must not contain credentials, query parameters, or fragments".to_string(),
        ));
    }
    if parsed.scheme() == "http" && !is_loopback_url(value) {
        return Err(Error::Config(
            "remote AI providers must use HTTPS; HTTP is only allowed for loopback".to_string(),
        ));
    }
    Ok(())
}

/// Return an endpoint suitable for diagnostics without echoing userinfo,
/// query credentials, fragments, or malformed input.
pub fn display_base_url(value: &str) -> String {
    let value = value.trim();
    match reqwest::Url::parse(value) {
        Ok(parsed)
            if parsed.username().is_empty()
                && parsed.password().is_none()
                && parsed.query().is_none()
                && parsed.fragment().is_none() =>
        {
            value.trim_end_matches('/').to_string()
        }
        _ => "[endpoint redacted]".to_string(),
    }
}

fn is_loopback_url(value: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(value.trim()) else {
        return false;
    };
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let host = host.trim_matches(&['[', ']'][..]);
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<std::net::IpAddr>()
            .map(|address| address.is_loopback())
            .unwrap_or(false)
}

fn validate_model(value: &str) -> Result<(), Error> {
    let value = value.trim();
    if value.is_empty() || value.len() > 200 || value.chars().any(char::is_control) {
        return Err(Error::Config(
            "AI model IDs must be 1-200 printable characters".to_string(),
        ));
    }
    Ok(())
}

fn clean_models(models: Vec<String>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    models
        .into_iter()
        .map(|model| model.trim().to_string())
        .filter(|model| validate_model(model).is_ok())
        .filter(|model| seen.insert(model.clone()))
        .take(100)
        .collect()
}

fn secret_name(provider: AiProvider) -> String {
    format!("ai-{}", provider.id())
}

fn store(options: &ResolveOptions) -> Result<NamedSecrets, Error> {
    let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
    let (store, warning) = NamedSecrets::discover(&paths, options.effective_backend())
        .map_err(|error| Error::Secret(error.to_string()))?;
    if let Some(warning) = warning {
        tracing::debug!(%warning, "AI credential store");
    }
    Ok(store)
}

fn load_stored_key(
    options: &ResolveOptions,
    provider: AiProvider,
) -> Result<Option<String>, Error> {
    store(options)?
        .load(&secret_name(provider))
        .map(|key| {
            key.map(|key| key.trim().to_string())
                .filter(|key| !key.is_empty())
        })
        .map_err(|error| Error::Secret(error.to_string()))
}

#[cfg(feature = "gui")]
pub fn save_key(options: &ResolveOptions, provider: AiProvider, key: &str) -> Result<(), Error> {
    let key = validate_key(key)?;
    store(options)?
        .save(&secret_name(provider), key)
        .map_err(|error| Error::Secret(error.to_string()))
}

#[cfg(feature = "gui")]
pub fn clear_key(options: &ResolveOptions, provider: AiProvider) -> Result<(), Error> {
    store(options)?
        .delete(&secret_name(provider))
        .map_err(|error| Error::Secret(error.to_string()))
}

#[cfg(feature = "gui")]
fn validate_key(key: &str) -> Result<&str, Error> {
    let key = key.trim();
    if key.is_empty() || key.len() > 512 || key.chars().any(char::is_control) {
        return Err(Error::Config(
            "AI API keys must be 1-512 printable characters".to_string(),
        ));
    }
    Ok(key)
}

#[cfg(feature = "gui")]
pub fn key_status(options: &ResolveOptions, provider: AiProvider, base_url: &str) -> String {
    if read_env("ALPA_LLM_API_KEY", "OPENAI_API_KEY").is_some() {
        return "Using ALPA_LLM_API_KEY or OPENAI_API_KEY from the environment".to_string();
    }
    if !provider.requires_api_key(base_url) {
        return "No API key required for this local provider".to_string();
    }
    match store(options) {
        Ok(store) => {
            let backend = store.backend_label().to_string();
            match store.load(&secret_name(provider)) {
                Ok(Some(_)) => format!("Saved in {backend}"),
                Ok(None) => "No key saved".to_string(),
                Err(error) => format!("Key store error: {error}"),
            }
        }
        Err(_) => "Key store unavailable".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alpa_client::{Backend, EnvSnapshot};

    fn options(directory: &std::path::Path) -> ResolveOptions {
        ResolveOptions {
            profile: None,
            config_dir: Some(directory.to_path_buf()),
            backend: Backend::File,
            env: EnvSnapshot::default(),
        }
    }

    #[test]
    fn provider_presets_and_saved_settings_round_trip() {
        let directory = tempfile::tempdir().unwrap();
        let options = options(directory.path());
        let mut settings = AiSettings::default();
        settings.select_provider(AiProvider::OpenRouter);
        settings.model = "example/model".to_string();
        settings.models = vec!["example/model".to_string(), "example/other".to_string()];
        settings.save(&options).unwrap();
        let loaded = AiSettings::load(&options).unwrap();
        assert_eq!(loaded.provider, AiProvider::OpenRouter);
        assert_eq!(loaded.base_url, AiProvider::OpenRouter.default_base_url());
        assert_eq!(loaded.model, "example/model");
        assert_eq!(loaded.models.len(), 2);
        assert!(loaded.configured());
    }

    #[test]
    fn effective_settings_expose_environment_without_credentials() {
        let settings = AiSettings::default().apply_environment(
            Some("http://127.0.0.1:9999/v1".to_string()),
            Some("environment-model".to_string()),
            None,
            true,
        );
        assert_eq!(settings.provider, AiProvider::Custom);
        assert_eq!(settings.base_url, "http://127.0.0.1:9999/v1");
        assert_eq!(settings.model, "environment-model");
        assert!(settings.configured());

        let mut saved = AiSettings::default();
        saved.select_provider(AiProvider::OpenRouter);
        let settings = saved.apply_environment(
            Some("https://environment.example/v1".to_string()),
            None,
            None,
            true,
        );
        assert_eq!(settings.provider, AiProvider::OpenRouter);
        assert_eq!(settings.base_url, "https://environment.example/v1");
    }

    #[test]
    fn environment_and_explicit_resolution_precedence_is_stable() {
        let directory = tempfile::tempdir().unwrap();
        let options = options(directory.path());
        let env = AiEnvironment {
            base_url: Some("http://127.0.0.1:9999/v1".to_string()),
            model: Some("environment-model".to_string()),
            api_key: None,
            provider: None,
        };
        let resolved = resolve_inner_with_environment(
            &options,
            &AiSettings::default(),
            false,
            None,
            true,
            &env,
        )
        .unwrap()
        .unwrap();
        assert_eq!(resolved.provider, AiProvider::Custom);
        assert_eq!(resolved.base_url, "http://127.0.0.1:9999/v1");
        assert_eq!(resolved.model, "environment-model");

        let mut explicit = AiSettings::default();
        explicit.select_provider(AiProvider::Custom);
        explicit.base_url = "http://127.0.0.1:9998/v1".to_string();
        explicit.model = "explicit-model".to_string();
        let resolved = resolve_inner_with_environment(&options, &explicit, true, None, true, &env)
            .unwrap()
            .unwrap();
        assert_eq!(resolved.base_url, "http://127.0.0.1:9998/v1");
        assert_eq!(resolved.model, "explicit-model");
    }

    #[test]
    fn explicit_local_resolution_honors_model_override() {
        let directory = tempfile::tempdir().unwrap();
        let options = options(directory.path());
        let mut settings = AiSettings::default();
        settings.select_provider(AiProvider::Custom);
        settings.base_url = "http://127.0.0.1:11434/v1".to_string();
        settings.model = "saved-model".to_string();
        let resolved =
            resolve_research(&options, Some(settings), Some("override-model".to_string()))
                .unwrap()
                .unwrap();
        assert_eq!(resolved.provider, AiProvider::Custom);
        assert_eq!(resolved.base_url, "http://127.0.0.1:11434/v1");
        assert_eq!(resolved.model, "override-model");
        assert!(resolved.openai_config().unwrap().model == "override-model");
    }

    #[cfg(feature = "gui")]
    #[test]
    fn diagnostic_endpoints_redact_sensitive_components() {
        assert_eq!(
            display_base_url("https://example.com/v1/"),
            "https://example.com/v1"
        );
        assert_eq!(
            display_base_url("https://user:secret@example.com/v1"),
            "[endpoint redacted]"
        );
        assert_eq!(
            display_base_url("https://example.com/v1?api_key=secret"),
            "[endpoint redacted]"
        );
        assert_eq!(display_base_url("not a URL secret"), "[endpoint redacted]");
        let settings = AiSettings {
            base_url: "https://user:secret@example.com/v1".to_string(),
            ..AiSettings::default()
        };
        assert!(!format!("{settings:?}").contains("secret"));
    }

    #[cfg(feature = "gui")]
    #[test]
    fn credentials_stay_out_of_shared_config() {
        let directory = tempfile::tempdir().unwrap();
        let options = options(directory.path());
        let mut settings = AiSettings::default();
        settings.select_provider(AiProvider::OpenRouter);
        settings.model = "example/model".to_string();
        settings.save(&options).unwrap();
        save_key(&options, AiProvider::OpenRouter, "test-secret-key").unwrap();
        let stored = store(&options).unwrap().load("ai-openrouter").unwrap();
        assert_eq!(stored.as_deref(), Some("test-secret-key"));
        let config =
            std::fs::read_to_string(directory.path().join("config.toml")).unwrap_or_default();
        assert!(!config.contains("test-secret-key"));
        clear_key(&options, AiProvider::OpenRouter).unwrap();
        assert_eq!(
            store(&options).unwrap().load("ai-openrouter").unwrap(),
            None
        );
    }

    #[test]
    fn invalid_urls_and_models_are_rejected() {
        assert!(validate_base_url("https://user:secret@example.com/v1").is_err());
        assert!(validate_base_url("https://example.com/v1?api_key=secret").is_err());
        assert!(validate_base_url("https://example.com/v1#secret").is_err());
        assert!(validate_base_url("http://example.com/v1").is_err());
        assert!(validate_base_url("http://127.0.0.1:11434/v1").is_ok());
        assert!(validate_model("bad\nmodel").is_err());
        assert!(AiProvider::parse("not-a-provider").is_none());
        assert!(AiSettings::from_config(AiConfig {
            provider: Some("not-a-provider".to_string()),
            ..AiConfig::default()
        })
        .is_err());
        assert!(!AiProvider::Ollama.requires_api_key("http://127.0.0.1:11434/v1"));
        assert!(AiProvider::Ollama.requires_api_key("https://ollama.example.com/v1"));
        assert!(!AiProvider::Custom.requires_api_key("http://localhost:11434/v1"));
        assert!(AiProvider::Custom.requires_api_key("https://example.com/v1"));
    }
}
