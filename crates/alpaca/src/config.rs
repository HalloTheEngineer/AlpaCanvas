//! Non-secret configuration and profile storage.
//!
//! Layout (mode 0700 dirs, 0600 files):
//!   ~/.config/alpa/config.toml
//!   ~/.config/alpa/profiles/paper.toml
//!   ~/.config/alpa/profiles/paper.secrets.toml   (only with the file backend)
//!
//! Secrets are kept separately so a profile file can be copied or inspected
//! without leaking keys.

use crate::error::{Error, Result};
use crate::secrets::Backend;
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

pub const PAPER_URL: &str = "https://paper-api.alpaca.markets";
pub const LIVE_URL: &str = "https://api.alpaca.markets";
pub const DATA_URL: &str = "https://data.alpaca.markets";
pub const DEFAULT_PROFILE: &str = "paper";

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("config i/o at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("invalid TOML in {path}: {source}")]
    Parse {
        path: PathBuf,
        #[source]
        source: toml::de::Error,
    },
    #[error("could not serialize configuration: {0}")]
    Serialize(#[from] toml::ser::Error),
    #[error(
        "invalid profile name {0:?}: use letters, digits, '.', '-' or '_' (max 64 characters)"
    )]
    InvalidProfile(String),
}

impl ConfigError {
    fn io(path: &Path, source: io::Error) -> Self {
        Self::Io {
            path: path.to_path_buf(),
            source,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResearchPrefs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub web_search_provider: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GlobalConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_profile: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai: Option<AiConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub research: Option<ResearchPrefs>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CredentialKind {
    #[default]
    ApiKey,
    #[serde(rename = "oauth")]
    OAuth,
}

impl CredentialKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::ApiKey => "API keys",
            Self::OAuth => "OAuth token",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProfileMeta {
    /// Explicit opt-in to the live API. Missing/false always means paper.
    #[serde(default)]
    pub live: bool,
    #[serde(default)]
    pub kind: CredentialKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scopes: Option<String>,
    /// Where this profile's secrets live. Recorded at login so later
    /// `auto` invocations read the same store.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret_backend: Option<Backend>,
}

impl ProfileMeta {
    pub fn new(live: bool, kind: CredentialKind) -> Self {
        Self {
            live,
            kind,
            scopes: None,
            secret_backend: None,
        }
    }
}

/// Filesystem locations for configuration. All paths are absolute.
#[derive(Debug, Clone)]
pub struct Paths {
    root: PathBuf,
}

impl Paths {
    /// Profile names become file names and keyring labels, so reject anything
    /// that could escape the profiles directory or collide with secret files.
    pub fn validate_profile_name(name: &str) -> Result<(), ConfigError> {
        let mut chars = name.chars();
        let starts_ok = chars.next().is_some_and(|c| c.is_ascii_alphanumeric());
        let body_ok = name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
        let valid = starts_ok
            && body_ok
            && name.len() <= 64
            && !name.contains("..")
            && !name.ends_with('.')
            && !name.ends_with(".toml")
            && !name.ends_with(".secrets");
        if valid {
            Ok(())
        } else {
            Err(ConfigError::InvalidProfile(name.to_string()))
        }
    }

    pub fn discover(explicit: Option<PathBuf>, env_dir: Option<String>) -> Self {
        let root = explicit
            .or_else(|| env_dir.map(PathBuf::from))
            .or_else(|| env_nonempty("ALPA_CONFIG_DIR").map(PathBuf::from))
            .or_else(|| env_nonempty("ALPACA_CONFIG_DIR").map(PathBuf::from))
            .unwrap_or_else(default_config_root);
        Self { root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn config_file(&self) -> PathBuf {
        self.root.join("config.toml")
    }

    pub fn profiles_dir(&self) -> PathBuf {
        self.root.join("profiles")
    }

    pub fn profile_file(&self, name: &str) -> PathBuf {
        self.profiles_dir().join(format!("{name}.toml"))
    }

    pub fn secrets_file(&self, name: &str) -> PathBuf {
        self.profiles_dir().join(format!("{name}.secrets.toml"))
    }

    /// Create the config root with owner-only permissions.
    pub fn ensure(&self) -> Result<(), ConfigError> {
        fs::create_dir_all(&self.root).map_err(|e| ConfigError::io(&self.root, e))?;
        set_dir_private(&self.root).map_err(|e| ConfigError::io(&self.root, e))?;
        let profiles = self.profiles_dir();
        fs::create_dir_all(&profiles).map_err(|e| ConfigError::io(&profiles, e))?;
        set_dir_private(&profiles).map_err(|e| ConfigError::io(&profiles, e))?;
        Ok(())
    }

    pub fn load_global(&self) -> Result<GlobalConfig, ConfigError> {
        let path = self.config_file();
        match fs::read_to_string(&path) {
            Ok(raw) => toml::from_str(&raw).map_err(|source| ConfigError::Parse { path, source }),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(GlobalConfig::default()),
            Err(e) => Err(ConfigError::io(&path, e)),
        }
    }

    pub fn save_global(&self, cfg: &GlobalConfig) -> Result<(), ConfigError> {
        self.ensure()?;
        let body = toml::to_string_pretty(cfg)?;
        write_private(&self.config_file(), body.as_bytes())
            .map_err(|e| ConfigError::io(&self.config_file(), e))
    }

    pub fn load_profile(&self, name: &str) -> Result<Option<ProfileMeta>, ConfigError> {
        Self::validate_profile_name(name)?;
        let path = self.profile_file(name);
        match fs::read_to_string(&path) {
            Ok(raw) => toml::from_str(&raw)
                .map(Some)
                .map_err(|source| ConfigError::Parse { path, source }),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(ConfigError::io(&path, e)),
        }
    }

    pub fn save_profile(&self, name: &str, meta: &ProfileMeta) -> Result<(), ConfigError> {
        Self::validate_profile_name(name)?;
        self.ensure()?;
        let body = toml::to_string_pretty(meta)?;
        let path = self.profile_file(name);
        write_private(&path, body.as_bytes()).map_err(|e| ConfigError::io(&path, e))
    }

    pub fn delete_profile(&self, name: &str) -> Result<(), ConfigError> {
        Self::validate_profile_name(name)?;
        let path = self.profile_file(name);
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(ConfigError::io(&path, e)),
        }
    }

    pub fn list_profiles(&self) -> Vec<String> {
        let Ok(entries) = fs::read_dir(self.profiles_dir()) else {
            return Vec::new();
        };
        let mut names: Vec<String> = entries
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                if path.extension()?.to_str()? != "toml" {
                    return None;
                }
                let stem = path.file_stem()?.to_str()?;
                if stem.ends_with(".secrets") {
                    return None;
                }
                Some(stem.to_string())
            })
            .collect();
        names.sort();
        names
    }

    pub fn active_profile(&self) -> String {
        self.load_global()
            .ok()
            .and_then(|cfg| cfg.default_profile)
            .unwrap_or_else(|| DEFAULT_PROFILE.to_string())
    }
}

/// Inside Flatpak, XDG_CONFIG_HOME is redirected into the sandbox. Use the
/// host's ~/.config/alpa so profiles are shared with the alpa CLI, matching
/// the filesystem permission in the manifest.
fn default_config_root() -> PathBuf {
    if env_nonempty("FLATPAK_ID").is_some() {
        if let Some(home) = dirs::home_dir() {
            return home.join(".config").join("alpa");
        }
    }
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("alpa")
}

pub(crate) fn env_nonempty(key: &str) -> Option<String> {
    env::var(key).ok().filter(|v| !v.trim().is_empty())
}

pub(crate) fn set_dir_private(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Write a file that only the owner can read or write.
pub(crate) fn write_private(path: &Path, data: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
        set_dir_private(parent)?;
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        file.write_all(data)?;
        file.sync_all()?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }

    #[cfg(not(unix))]
    {
        let mut file = fs::File::create(path)?;
        file.write_all(data)?;
        file.sync_all()?;
    }

    Ok(())
}

/// Convert config errors into the crate-wide error.
impl From<ConfigError> for Error {
    fn from(value: ConfigError) -> Self {
        Error::Config(value.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_profile_file_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::discover(Some(dir.path().to_path_buf()), None);
        paths.ensure().unwrap();

        let meta = ProfileMeta::new(true, CredentialKind::ApiKey);
        paths.save_profile("prod", &meta).unwrap();

        let loaded = paths.load_profile("prod").unwrap().unwrap();
        assert!(loaded.live);
        assert_eq!(loaded.kind, CredentialKind::ApiKey);
        assert_eq!(paths.list_profiles(), vec!["prod".to_string()]);
    }

    #[test]
    fn profile_names_reject_path_traversal_and_reserved_suffixes() {
        for name in ["paper", "my.paper-2", "A_1"] {
            assert!(Paths::validate_profile_name(name).is_ok(), "{name:?}");
        }
        for name in [
            "",
            "../escape",
            "nested/name",
            "two..dots",
            ".hidden",
            "trailing.",
            "secret.secrets",
            "profile.toml",
            "with space",
        ] {
            assert!(
                Paths::validate_profile_name(name).is_err(),
                "{name:?} should be rejected"
            );
        }
        assert!(Paths::validate_profile_name(&"a".repeat(65)).is_err());
    }

    #[test]
    fn saving_an_invalid_profile_fails_before_writing() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::discover(Some(dir.path().to_path_buf()), None);
        let error = paths
            .save_profile("../escape", &ProfileMeta::default())
            .unwrap_err();
        assert!(matches!(error, ConfigError::InvalidProfile(_)));
        assert!(!dir.path().join("escape.toml").exists());
    }

    #[cfg(unix)]
    #[test]
    fn profile_files_are_owner_only() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::discover(Some(dir.path().to_path_buf()), None);
        paths.ensure().unwrap();
        paths
            .save_profile("paper", &ProfileMeta::default())
            .unwrap();

        let mode = fs::metadata(paths.profile_file("paper"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }
}
