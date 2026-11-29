//! Credential resolution, mirroring Alpaca's official CLI precedence.
//!
//! Credentials resolve as an atomic bundle; fields are never mixed:
//!   1. ALPACA_API_KEY + ALPACA_SECRET_KEY (both required)
//!   2. profile OAuth token
//!   3. profile API key + secret (both required)
//!
//! Paper is the default. Only an explicit `live = true` in the profile, or
//! ALPACA_LIVE_TRADE with the exact value "true", selects the live API.

use crate::{
    config::{env_nonempty, Paths, ProfileMeta, DATA_URL, DEFAULT_PROFILE, LIVE_URL, PAPER_URL},
    error::{Error, Result},
    secrets::{make_store, Backend, SecretString},
};
use alpa_domain::{Feed, Market};
use reqwest::Url;
use serde_json::{json, Value};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthSource {
    EnvApiKey,
    ProfileApiKey,
    ProfileOAuth,
}

impl AuthSource {
    pub const fn is_profile(self) -> bool {
        matches!(self, Self::ProfileApiKey | Self::ProfileOAuth)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::EnvApiKey => "environment API keys",
            Self::ProfileApiKey => "profile API keys",
            Self::ProfileOAuth => "profile OAuth token",
        }
    }
}

#[derive(Debug, Clone)]
pub enum Credentials {
    ApiKey {
        key: SecretString,
        secret: SecretString,
    },
    OAuth {
        token: SecretString,
        scopes: Option<String>,
    },
}

/// Process environment captured once, so tests never touch global state.
#[derive(Debug, Clone, Default)]
pub struct EnvSnapshot {
    pub api_key: Option<String>,
    pub api_secret: Option<String>,
    pub profile: Option<String>,
    pub live_trade: Option<String>,
    pub base_url: Option<String>,
    pub data_url: Option<String>,
    pub config_dir: Option<String>,
    pub secret_backend: Option<String>,
    pub stream_url: Option<String>,
}

impl EnvSnapshot {
    pub fn from_process() -> Self {
        Self {
            api_key: env_nonempty("ALPACA_API_KEY"),
            api_secret: env_nonempty("ALPACA_SECRET_KEY"),
            profile: env_nonempty("ALPACA_PROFILE"),
            live_trade: env_nonempty("ALPACA_LIVE_TRADE"),
            base_url: env_nonempty("ALPACA_BASE_URL"),
            data_url: env_nonempty("ALPACA_DATA_URL"),
            config_dir: env_nonempty("ALPA_CONFIG_DIR")
                .or_else(|| env_nonempty("ALPACA_CONFIG_DIR")),
            secret_backend: env_nonempty("ALPA_SECRET_BACKEND"),
            stream_url: env_nonempty("ALPA_STREAM_URL")
                .or_else(|| env_nonempty("ALPACA_STREAM_URL")),
        }
    }

    fn api_key_pair(&self) -> Option<(&str, &str)> {
        match (self.api_key.as_deref(), self.api_secret.as_deref()) {
            (Some(key), Some(secret)) => Some((key, secret)),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ResolveOptions {
    pub profile: Option<String>,
    pub config_dir: Option<PathBuf>,
    pub backend: Backend,
    pub env: EnvSnapshot,
}

impl ResolveOptions {
    pub fn from_env() -> Self {
        Self {
            profile: None,
            config_dir: None,
            backend: Backend::Auto,
            env: EnvSnapshot::from_process(),
        }
    }

    /// Explicit flag wins; otherwise honor the backend recorded in the profile,
    /// then the environment, then auto-detection.
    pub fn backend_for(&self, meta: &ProfileMeta) -> Backend {
        match self.backend {
            Backend::Auto => meta
                .secret_backend
                .unwrap_or_else(|| self.effective_backend()),
            explicit => explicit,
        }
    }

    pub fn effective_backend(&self) -> Backend {
        if self.backend != Backend::Auto {
            return self.backend;
        }
        self.env
            .secret_backend
            .as_deref()
            .and_then(|raw| raw.parse::<Backend>().ok())
            .unwrap_or(Backend::Auto)
    }
}

#[derive(Debug, Clone)]
pub struct Auth {
    pub credentials: Credentials,
    pub source: AuthSource,
    pub profile: String,
    pub base_url: Url,
    pub data_url: Url,
    pub live: bool,
    pub secret_backend: &'static str,
    pub warnings: Vec<String>,
    pub ws_url_override: Option<String>,
}

impl Auth {
    pub fn resolve(options: &ResolveOptions) -> Result<Self> {
        let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
        let global = paths.load_global()?;

        let profile = options
            .profile
            .clone()
            .or_else(|| options.env.profile.clone())
            .or(global.default_profile)
            .unwrap_or_else(|| DEFAULT_PROFILE.to_string());
        Paths::validate_profile_name(&profile)?;

        let meta = paths.load_profile(&profile)?.unwrap_or_default();
        let (store, store_warning) = make_store(&paths, options.backend_for(&meta))
            .map_err(|e| Error::Secret(e.to_string()))?;
        let bundle = store
            .load(&profile)
            .map_err(|e| Error::Secret(e.to_string()))?;
        let backend_label = store.backend();

        let (credentials, source) = if let Some((key, secret)) = options.env.api_key_pair() {
            (
                Credentials::ApiKey {
                    key: SecretString::new(key),
                    secret: SecretString::new(secret),
                },
                AuthSource::EnvApiKey,
            )
        } else if let Some(token) = bundle.oauth_token.as_ref().filter(|v| !v.is_empty()) {
            (
                Credentials::OAuth {
                    token: SecretString::new(token.clone()),
                    scopes: meta.scopes.clone(),
                },
                AuthSource::ProfileOAuth,
            )
        } else if bundle.has_api_key_pair() {
            (
                Credentials::ApiKey {
                    key: SecretString::new(bundle.api_key.unwrap_or_default()),
                    secret: SecretString::new(bundle.api_secret.unwrap_or_default()),
                },
                AuthSource::ProfileApiKey,
            )
        } else {
            return Err(Error::NoCredentials { profile });
        };

        let live = resolve_live(options, source, &meta);
        let base_url = resolve_url(
            options.env.base_url.as_deref(),
            if live { LIVE_URL } else { PAPER_URL },
            "ALPACA_BASE_URL",
        )?;
        let data_url = resolve_url(options.env.data_url.as_deref(), DATA_URL, "ALPACA_DATA_URL")?;

        let mut warnings = Vec::new();
        if let Some(warning) = store_warning {
            warnings.push(warning);
        }
        if source.is_profile()
            && options.env.api_key_pair().is_none()
            && (options.env.api_key.is_some() || options.env.api_secret.is_some())
        {
            warnings.push(
                concat!(
                    "only one of ALPACA_API_KEY / ALPACA_SECRET_KEY is set; both ",
                    "are required to override the profile"
                )
                .to_string(),
            );
        }
        if matches!(source, AuthSource::EnvApiKey) && paths.load_profile(&profile)?.is_some() {
            warnings.push(format!(
                "ALPACA_API_KEY is set and overrides profile {profile:?} on every command"
            ));
        }

        Ok(Self {
            credentials,
            source,
            profile,
            base_url,
            data_url,
            live,
            secret_backend: backend_label,
            warnings,
            ws_url_override: options.env.stream_url.clone(),
        })
    }

    pub fn from_credentials(
        profile: impl Into<String>,
        live: bool,
        credentials: Credentials,
        source: AuthSource,
        env: &EnvSnapshot,
    ) -> Result<Self> {
        let base_url = resolve_url(
            env.base_url.as_deref(),
            if live { LIVE_URL } else { PAPER_URL },
            "ALPACA_BASE_URL",
        )?;
        let data_url = resolve_url(env.data_url.as_deref(), DATA_URL, "ALPACA_DATA_URL")?;
        Ok(Self {
            credentials,
            source,
            profile: profile.into(),
            base_url,
            data_url,
            live,
            secret_backend: "n/a",
            warnings: Vec::new(),
            ws_url_override: env.stream_url.clone(),
        })
    }

    /// Apply the correct auth scheme to a request.
    pub fn apply(&self, builder: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match &self.credentials {
            Credentials::ApiKey { key, secret } => builder
                .header("APCA-API-KEY-ID", key.expose())
                .header("APCA-API-SECRET-KEY", secret.expose()),
            Credentials::OAuth { token, .. } => builder.bearer_auth(token.expose()),
        }
    }

    pub fn is_oauth(&self) -> bool {
        matches!(self.credentials, Credentials::OAuth { .. })
    }

    /// Market-data WebSockets accept API keys only. OAuth profiles can still
    /// read REST and historical bars.
    pub fn can_stream(&self) -> bool {
        matches!(self.credentials, Credentials::ApiKey { .. })
    }

    pub fn mode_label(&self) -> &'static str {
        if self.live {
            "LIVE"
        } else {
            "paper"
        }
    }

    /// Compact credential source for the desktop title bar.
    pub fn describe_source_short(&self) -> String {
        match self.source {
            AuthSource::EnvApiKey => "environment keys".to_string(),
            AuthSource::ProfileApiKey => format!("profile {:?}", self.profile),
            AuthSource::ProfileOAuth => format!("profile {:?} · OAuth", self.profile),
        }
    }

    pub fn describe_source(&self) -> String {
        match self.source {
            AuthSource::EnvApiKey => "environment (ALPACA_API_KEY / ALPACA_SECRET_KEY)".to_string(),
            AuthSource::ProfileApiKey => format!("profile {:?} (API keys)", self.profile),
            AuthSource::ProfileOAuth => format!("profile {:?} (OAuth token)", self.profile),
        }
    }

    pub fn market_data_ws_url(&self, feed: Feed) -> String {
        self.market_data_ws_url_for(Market::Equity, feed)
    }

    pub fn market_data_ws_url_for(&self, market: Market, feed: Feed) -> String {
        let base = self
            .ws_url_override
            .as_deref()
            .unwrap_or("wss://stream.data.alpaca.markets");
        let base = base.trim_end_matches('/');
        match market {
            Market::Equity => format!("{base}/v2/{}", feed.as_api()),
            Market::Crypto => format!("{base}/v1beta3/crypto/us"),
        }
    }

    /// Market-data websockets accept API keys only; OAuth is not supported by
    /// Alpaca for streaming.
    pub fn market_auth_message(&self) -> Result<Value> {
        match &self.credentials {
            Credentials::ApiKey { key, secret } => Ok(json!({
                "action": "auth",
                "key": key.expose(),
                "secret": secret.expose(),
            })),
            Credentials::OAuth { .. } => Err(Error::OAuthStream),
        }
    }
}

fn resolve_live(options: &ResolveOptions, source: AuthSource, meta: &ProfileMeta) -> bool {
    if let Some(value) = options.env.live_trade.as_deref() {
        return value.trim().eq_ignore_ascii_case("true");
    }
    source.is_profile() && meta.live
}

fn resolve_url(override_value: Option<&str>, fallback: &str, name: &str) -> Result<Url> {
    let raw = override_value.unwrap_or(fallback);
    Url::parse(raw).map_err(|e| Error::Config(format!("invalid {name} {raw:?}: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::CredentialKind;
    use crate::secrets::{FileStore, SecretBundle, SecretStore};

    fn seed(dir: &std::path::Path, meta: ProfileMeta, bundle: SecretBundle) {
        let paths = Paths::discover(Some(dir.to_path_buf()), None);
        paths.ensure().unwrap();
        paths.save_profile("paper", &meta).unwrap();
        FileStore::new(paths.profiles_dir())
            .save("paper", &bundle)
            .unwrap();
    }

    fn options(dir: &std::path::Path, env: EnvSnapshot) -> ResolveOptions {
        ResolveOptions {
            profile: Some("paper".into()),
            config_dir: Some(dir.to_path_buf()),
            backend: Backend::File,
            env,
        }
    }

    #[test]
    fn profile_api_keys_default_to_paper() {
        let dir = tempfile::tempdir().unwrap();
        seed(
            dir.path(),
            ProfileMeta::new(false, CredentialKind::ApiKey),
            SecretBundle::api_key_pair("PK", "SECRET"),
        );
        let auth = Auth::resolve(&options(dir.path(), EnvSnapshot::default())).unwrap();
        assert_eq!(auth.source, AuthSource::ProfileApiKey);
        assert!(!auth.live);
        assert!(auth.can_stream());
        assert_eq!(auth.base_url.host_str(), Some("paper-api.alpaca.markets"));
    }

    #[test]
    fn env_keys_win_over_profile() {
        let dir = tempfile::tempdir().unwrap();
        seed(
            dir.path(),
            ProfileMeta::new(false, CredentialKind::ApiKey),
            SecretBundle::api_key_pair("PK", "SECRET"),
        );
        let env = EnvSnapshot {
            api_key: Some("ENV_KEY".into()),
            api_secret: Some("ENV_SECRET".into()),
            ..Default::default()
        };
        let auth = Auth::resolve(&options(dir.path(), env)).unwrap();
        assert_eq!(auth.source, AuthSource::EnvApiKey);
    }

    #[test]
    fn partial_env_falls_back_to_profile() {
        let dir = tempfile::tempdir().unwrap();
        seed(
            dir.path(),
            ProfileMeta::new(false, CredentialKind::ApiKey),
            SecretBundle::api_key_pair("PK", "SECRET"),
        );
        let env = EnvSnapshot {
            api_key: Some("ONLY_KEY".into()),
            ..Default::default()
        };
        let auth = Auth::resolve(&options(dir.path(), env)).unwrap();
        assert_eq!(auth.source, AuthSource::ProfileApiKey);
    }

    #[test]
    fn live_requires_exact_true() {
        let dir = tempfile::tempdir().unwrap();
        seed(
            dir.path(),
            ProfileMeta::new(false, CredentialKind::ApiKey),
            SecretBundle::api_key_pair("PK", "SECRET"),
        );

        for (raw, expect_live) in [("true", true), ("TRUE", true), ("yes", false), ("1", false)] {
            let env = EnvSnapshot {
                live_trade: Some(raw.into()),
                ..Default::default()
            };
            let auth = Auth::resolve(&options(dir.path(), env)).unwrap();
            assert_eq!(auth.live, expect_live, "value {raw:?}");
            let host = if expect_live {
                "api.alpaca.markets"
            } else {
                "paper-api.alpaca.markets"
            };
            assert_eq!(auth.base_url.host_str(), Some(host));
        }
    }

    #[test]
    fn profile_live_flag_selects_live_url() {
        let dir = tempfile::tempdir().unwrap();
        seed(
            dir.path(),
            ProfileMeta::new(true, CredentialKind::ApiKey),
            SecretBundle::api_key_pair("PK", "SECRET"),
        );
        let auth = Auth::resolve(&options(dir.path(), EnvSnapshot::default())).unwrap();
        assert!(auth.live);
        assert_eq!(auth.base_url.host_str(), Some("api.alpaca.markets"));
    }

    #[test]
    fn stream_url_can_be_overridden_for_tests() {
        let dir = tempfile::tempdir().unwrap();
        seed(
            dir.path(),
            ProfileMeta::new(false, CredentialKind::ApiKey),
            SecretBundle::api_key_pair("PK", "SECRET"),
        );
        let env = EnvSnapshot {
            stream_url: Some("ws://127.0.0.1:9999".into()),
            ..Default::default()
        };
        let auth = Auth::resolve(&options(dir.path(), env)).unwrap();
        assert_eq!(
            auth.market_data_ws_url(Feed::Iex),
            "ws://127.0.0.1:9999/v2/iex"
        );
        assert_eq!(
            auth.market_data_ws_url_for(Market::Crypto, Feed::Iex),
            "ws://127.0.0.1:9999/v1beta3/crypto/us"
        );
    }

    #[test]
    fn recorded_secret_backend_wins_over_auto_detection() {
        let dir = tempfile::tempdir().unwrap();
        let mut meta = ProfileMeta::new(false, CredentialKind::ApiKey);
        meta.secret_backend = Some(Backend::File);
        seed(dir.path(), meta, SecretBundle::api_key_pair("PK", "SECRET"));

        let mut opts = options(dir.path(), EnvSnapshot::default());
        opts.backend = Backend::Auto;
        let auth = Auth::resolve(&opts).unwrap();
        assert_eq!(auth.source, AuthSource::ProfileApiKey);
    }

    #[test]
    fn oauth_profile_cannot_open_streams() {
        let dir = tempfile::tempdir().unwrap();
        seed(
            dir.path(),
            ProfileMeta::new(false, CredentialKind::OAuth),
            SecretBundle::oauth("token"),
        );
        let auth = Auth::resolve(&options(dir.path(), EnvSnapshot::default())).unwrap();
        assert!(auth.is_oauth());
        assert!(!auth.can_stream());
        assert!(matches!(
            auth.market_auth_message(),
            Err(Error::OAuthStream)
        ));
    }

    #[test]
    fn missing_credentials_is_an_auth_error() {
        let dir = tempfile::tempdir().unwrap();
        let err = Auth::resolve(&options(dir.path(), EnvSnapshot::default())).unwrap_err();
        assert!(err.is_auth());
    }
}
