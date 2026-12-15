//! Finnhub key storage and fundamentals loading shared by the CLI and GUI.

use alpa_client::{Error, NamedSecrets, Paths, ResolveOptions};
use alpa_domain::{FundamentalsMap, FundamentalsSource};
use alpa_finnhub::Service;

pub const SECRET_NAME: &str = "finnhub";
pub const ENV_KEY: &str = "FINNHUB_API_KEY";

/// Open the named-secret store used for the Finnhub key.
pub fn store(options: &ResolveOptions) -> Result<NamedSecrets, Error> {
    let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
    let (store, warning) = NamedSecrets::discover(&paths, options.effective_backend())
        .map_err(|error| Error::Secret(error.to_string()))?;
    if let Some(warning) = warning {
        tracing::debug!(%warning, "Finnhub key store");
    }
    Ok(store)
}

/// The environment wins over the stored key, so headless runs and tests can
/// supply a key without touching the keyring.
pub fn load_key(options: &ResolveOptions) -> Result<Option<String>, Error> {
    if let Ok(raw) = std::env::var(ENV_KEY) {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return Ok(Some(trimmed.to_string()));
        }
    }
    store(options)?
        .load(SECRET_NAME)
        .map_err(|error| Error::Secret(error.to_string()))
}

#[cfg(feature = "gui")]
pub fn save_key(options: &ResolveOptions, key: &str) -> Result<(), Error> {
    let key = validate_key(key)?;
    store(options)?
        .save(SECRET_NAME, key)
        .map_err(|error| Error::Secret(error.to_string()))
}

#[cfg(feature = "gui")]
pub fn clear_key(options: &ResolveOptions) -> Result<(), Error> {
    store(options)?
        .delete(SECRET_NAME)
        .map_err(|error| Error::Secret(error.to_string()))
}

#[cfg(feature = "gui")]
pub fn validate_key(key: &str) -> Result<&str, Error> {
    let key = key.trim();
    if key.len() < 8
        || key.len() > 128
        || !key
            .chars()
            .all(|character| character.is_ascii_alphanumeric())
    {
        return Err(Error::Config(
            "Finnhub API keys are 8-128 letters and digits".to_string(),
        ));
    }
    Ok(key)
}

#[cfg(feature = "gui")]
/// A short description for the Settings row and CLI messages.
pub fn status(options: &ResolveOptions) -> String {
    if std::env::var(ENV_KEY)
        .map(|value| !value.trim().is_empty())
        .unwrap_or(false)
    {
        return "Using FINNHUB_API_KEY from the environment".to_string();
    }
    match store(options) {
        Ok(store) => {
            let backend = store.backend_label().to_string();
            match store.load(SECRET_NAME) {
                Ok(Some(_)) => format!("Saved in {backend}"),
                Ok(None) => "No key saved".to_string(),
                Err(error) => format!("Key store error: {error}"),
            }
        }
        Err(_) => "Key store unavailable".to_string(),
    }
}

/// Fetch fundamentals for a local scan from the selected source.
///
/// The error is a human-readable message: callers turn it into a scan notice
/// and still return bar-derived rows.
pub async fn fetch(
    source: FundamentalsSource,
    symbols: &[String],
    options: &ResolveOptions,
) -> Result<FundamentalsMap, String> {
    if symbols.is_empty() || !source.is_enabled() {
        return Ok(FundamentalsMap::new());
    }
    match source {
        FundamentalsSource::None => Ok(FundamentalsMap::new()),
        FundamentalsSource::TradingView => alpa_tradingview::fundamentals_for(symbols)
            .await
            .map_err(|error| error.to_string()),
        FundamentalsSource::Finnhub => {
            let key = load_key(options)
                .map_err(|error| error.to_string())?
                .ok_or_else(|| {
                    "Finnhub API key is not set; add it in Settings → Screener fundamentals or set FINNHUB_API_KEY"
                        .to_string()
                })?;
            let service = Service::discover(key).map_err(|error| error.to_string())?;
            service
                .fundamentals(symbols)
                .await
                .map_err(|error| error.to_string())
        }
    }
}
