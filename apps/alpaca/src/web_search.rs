//! Brave Search configuration and credential resolution.
//!
//! The key never enters prompts, evidence, logs, or non-secret config. The
//! provider is only constructed when both a provider and a key are present.

use alpa_client::{Error, NamedSecrets, Paths, ResolveOptions};
use alpa_research::{BraveSearch, WebSearchProvider};
use std::sync::Arc;

pub const PROVIDER: &str = "brave";
const SECRET_NAME: &str = "web-search";
const ENV_PROVIDER: &str = "ALPA_WEB_SEARCH_PROVIDER";
const ENV_KEYS: [&str; 2] = ["ALPA_WEB_SEARCH_API_KEY", "BRAVE_SEARCH_API_KEY"];

/// Provider name when a usable key is available.
pub fn configured(options: &ResolveOptions) -> Result<Option<&'static str>, Error> {
    let selected = env_value(ENV_PROVIDER).or_else(|| {
        Paths::discover(options.config_dir.clone(), options.env.config_dir.clone())
            .load_global()
            .ok()
            .and_then(|global| global.research)
            .and_then(|research| research.web_search_provider)
    });
    let key_available = load_key(options)?.is_some();
    match selected {
        Some(name) if name.eq_ignore_ascii_case(PROVIDER) && key_available => Ok(Some(PROVIDER)),
        Some(_) => Ok(None),
        None if key_available => Ok(Some(PROVIDER)),
        None => Ok(None),
    }
}

pub fn provider(options: &ResolveOptions) -> Result<Option<Arc<dyn WebSearchProvider>>, Error> {
    if configured(options)?.is_none() {
        return Ok(None);
    }
    let key = load_key(options)?.ok_or_else(|| {
        Error::Config("Brave Search is selected but no API key is stored".to_string())
    })?;
    let provider = BraveSearch::new(key).map_err(|error| Error::Config(error.to_string()))?;
    Ok(Some(Arc::new(provider)))
}

pub fn load_key(options: &ResolveOptions) -> Result<Option<String>, Error> {
    for name in ENV_KEYS {
        if let Some(value) = env_value(name) {
            return Ok(Some(value));
        }
    }
    secret_store(options)?
        .load(SECRET_NAME)
        .map(|key| {
            key.map(|key| key.trim().to_string())
                .filter(|key| !key.is_empty())
        })
        .map_err(|error| Error::Secret(error.to_string()))
}

#[cfg(feature = "gui")]
pub fn save_key(options: &ResolveOptions, key: &str) -> Result<(), Error> {
    let key = key.trim();
    if key.is_empty() || key.len() > 512 || key.chars().any(char::is_control) {
        return Err(Error::Config(
            "Brave Search keys must be 1-512 printable characters".to_string(),
        ));
    }
    secret_store(options)?
        .save(SECRET_NAME, key)
        .map_err(|error| Error::Secret(error.to_string()))?;
    save_provider(options, Some(PROVIDER))
}

#[cfg(feature = "gui")]
pub fn clear_key(options: &ResolveOptions) -> Result<(), Error> {
    secret_store(options)?
        .delete(SECRET_NAME)
        .map_err(|error| Error::Secret(error.to_string()))?;
    save_provider(options, None)
}

#[cfg(feature = "gui")]
pub fn key_status(options: &ResolveOptions) -> String {
    if ENV_KEYS.iter().any(|name| env_value(name).is_some()) {
        return "Using a web-search key from the environment".to_string();
    }
    match secret_store(options) {
        Ok(store) => {
            let backend = store.backend_label().to_string();
            match store.load(SECRET_NAME) {
                Ok(Some(_)) => format!("Saved in {backend}"),
                Ok(None) => "No key saved".to_string(),
                Err(error) => format!("Key store error: {error}"),
            }
        }
        Err(error) => format!("Key store error: {error}"),
    }
}

#[cfg(feature = "gui")]
fn save_provider(options: &ResolveOptions, provider: Option<&str>) -> Result<(), Error> {
    let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
    let mut global = paths.load_global()?;
    let mut research = global.research.take().unwrap_or_default();
    research.web_search_provider = provider.map(ToString::to_string);
    global.research = Some(research);
    paths.save_global(&global)?;
    Ok(())
}

fn secret_store(options: &ResolveOptions) -> Result<NamedSecrets, Error> {
    let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
    let (store, warning) = NamedSecrets::discover(&paths, options.effective_backend())
        .map_err(|error| Error::Secret(error.to_string()))?;
    if let Some(warning) = warning {
        tracing::debug!(%warning, "web-search credential store");
    }
    Ok(store)
}

fn env_value(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_id_is_stable() {
        assert_eq!(PROVIDER, "brave");
    }
}
