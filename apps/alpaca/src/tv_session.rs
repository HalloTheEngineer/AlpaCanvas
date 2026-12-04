//! Persisted TradingView account sessions shared by the CLI and the GUI.

use alpa_client::{Error, NamedSecrets, Paths, ResolveOptions};
use alpa_tradingview::Session;

pub const SECRET_NAME: &str = "tradingview-session";

pub fn store(options: &ResolveOptions) -> Result<NamedSecrets, Error> {
    let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
    let (store, warning) = NamedSecrets::discover(&paths, options.effective_backend())
        .map_err(|error| Error::Secret(error.to_string()))?;
    if let Some(warning) = warning {
        tracing::debug!(%warning, "TradingView session store");
    }
    Ok(store)
}

pub fn load(options: &ResolveOptions) -> Result<Option<Session>, Error> {
    let store = store(options)?;
    let Some(raw) = store
        .load(SECRET_NAME)
        .map_err(|error| Error::Secret(error.to_string()))?
    else {
        return Ok(None);
    };
    let session = serde_json::from_str(&raw)
        .map_err(|error| Error::Config(format!("TradingView session is invalid: {error}")))?;
    Ok(Some(session))
}

pub fn save(options: &ResolveOptions, session: &Session) -> Result<(), Error> {
    let raw = serde_json::to_string(session)
        .map_err(|error| Error::Config(format!("TradingView session encode failed: {error}")))?;
    store(options)?
        .save(SECRET_NAME, &raw)
        .map_err(|error| Error::Secret(error.to_string()))
}

pub fn clear(options: &ResolveOptions) -> Result<bool, Error> {
    let store = store(options)?;
    let existed = store
        .load(SECRET_NAME)
        .map_err(|error| Error::Secret(error.to_string()))?
        .is_some();
    store
        .delete(SECRET_NAME)
        .map_err(|error| Error::Secret(error.to_string()))?;
    Ok(existed)
}

pub fn backend_label(options: &ResolveOptions) -> String {
    store(options)
        .map(|store| store.backend_label().to_string())
        .unwrap_or_else(|_| "unavailable".to_string())
}
