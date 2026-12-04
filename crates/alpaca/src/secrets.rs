//! Secret storage with an OS keyring backend and an owner-only file fallback.
//!
//! The keyring is preferred. On headless Linux without a Secret Service, we
//! fall back to a 0600 TOML file and surface a warning instead of failing.

use crate::config::{write_private, Paths};
use serde::{Deserialize, Serialize};
use std::{fmt, fs, io, path::PathBuf, str::FromStr};
use zeroize::Zeroize;

pub const KEYRING_SERVICE: &str = "alpa";

#[derive(Debug, thiserror::Error)]
pub enum SecretError {
    #[error("secret store unavailable: {0}")]
    Unavailable(String),
    #[error("secret store error: {0}")]
    Backend(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Backend {
    #[default]
    Auto,
    Keyring,
    File,
}

impl Backend {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Keyring => "keyring",
            Self::File => "file",
        }
    }
}

impl fmt::Display for Backend {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

impl FromStr for Backend {
    type Err = String;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" | "" => Ok(Self::Auto),
            "keyring" | "secret-service" | "os" => Ok(Self::Keyring),
            "file" | "plaintext" => Ok(Self::File),
            _ => Err(format!(
                "unknown secret backend {raw:?} (use auto, keyring, file)"
            )),
        }
    }
}

/// A string that is zeroed on drop and never renders its contents in Debug.
pub struct SecretString(String);

impl SecretString {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl Clone for SecretString {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl fmt::Debug for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("\"[REDACTED]\"")
    }
}

impl Drop for SecretString {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

#[derive(Debug, Clone, Default)]
pub struct SecretBundle {
    pub api_key: Option<String>,
    pub api_secret: Option<String>,
    pub oauth_token: Option<String>,
}

impl SecretBundle {
    pub fn api_key_pair(key: impl Into<String>, secret: impl Into<String>) -> Self {
        Self {
            api_key: Some(key.into()),
            api_secret: Some(secret.into()),
            oauth_token: None,
        }
    }

    pub fn oauth(token: impl Into<String>) -> Self {
        Self {
            api_key: None,
            api_secret: None,
            oauth_token: Some(token.into()),
        }
    }

    pub fn has_api_key_pair(&self) -> bool {
        self.api_key.is_some() && self.api_secret.is_some()
    }

    pub fn has_any(&self) -> bool {
        self.oauth_token.is_some() || self.has_api_key_pair()
    }
}

pub trait SecretStore: Send + Sync {
    /// Machine-readable backend selector, persisted in the profile.
    fn kind(&self) -> Backend;
    /// Human-readable backend name, e.g. "keyring (Secret Service)".
    fn backend(&self) -> &'static str;
    fn load(&self, profile: &str) -> Result<SecretBundle, SecretError>;
    fn save(&self, profile: &str, bundle: &SecretBundle) -> Result<(), SecretError>;
    fn delete(&self, profile: &str) -> Result<(), SecretError>;
}

/// Owner-only TOML file backend, used when no keyring is available.
#[derive(Debug, Clone)]
pub struct FileStore {
    profiles_dir: PathBuf,
}

impl FileStore {
    pub fn new(profiles_dir: PathBuf) -> Self {
        Self { profiles_dir }
    }

    fn path(&self, profile: &str) -> Result<PathBuf, SecretError> {
        Paths::validate_profile_name(profile)
            .map_err(|error| SecretError::Backend(error.to_string()))?;
        Ok(self.profiles_dir.join(format!("{profile}.secrets.toml")))
    }
}

#[derive(Debug, Serialize, Deserialize, Default)]
struct StoredSecrets {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    api_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    api_secret: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    oauth_token: Option<String>,
}

impl SecretStore for FileStore {
    fn kind(&self) -> Backend {
        Backend::File
    }

    fn backend(&self) -> &'static str {
        "file (0600, plaintext)"
    }

    fn load(&self, profile: &str) -> Result<SecretBundle, SecretError> {
        let path = self.path(profile)?;
        let raw = match fs::read_to_string(&path) {
            Ok(raw) => raw,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(SecretBundle::default()),
            Err(e) => {
                return Err(SecretError::Backend(format!(
                    "reading {}: {e}",
                    path.display()
                )))
            }
        };
        let stored: StoredSecrets = toml::from_str(&raw)
            .map_err(|e| SecretError::Backend(format!("parsing {}: {e}", path.display())))?;
        Ok(SecretBundle {
            api_key: stored.api_key,
            api_secret: stored.api_secret,
            oauth_token: stored.oauth_token,
        })
    }

    fn save(&self, profile: &str, bundle: &SecretBundle) -> Result<(), SecretError> {
        let stored = StoredSecrets {
            api_key: bundle.api_key.clone(),
            api_secret: bundle.api_secret.clone(),
            oauth_token: bundle.oauth_token.clone(),
        };
        let body =
            toml::to_string_pretty(&stored).map_err(|e| SecretError::Backend(e.to_string()))?;
        let path = self.path(profile)?;
        write_private(&path, body.as_bytes())
            .map_err(|e| SecretError::Backend(format!("writing {}: {e}", path.display())))
    }

    fn delete(&self, profile: &str) -> Result<(), SecretError> {
        let path = self.path(profile)?;
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(SecretError::Backend(format!(
                "removing {}: {e}",
                path.display()
            ))),
        }
    }
}

/// OS keyring backend (Secret Service on Linux, Keychain, Credential Manager).
#[derive(Debug, Clone, Copy)]
pub struct KeyringStore;

impl KeyringStore {
    pub fn available() -> bool {
        keyring::Entry::store_status().is_ok()
    }

    fn entry(profile: &str, field: &str) -> Result<keyring::Entry, SecretError> {
        keyring::Entry::new(KEYRING_SERVICE, &format!("profile/{profile}/{field}"))
            .map_err(|e| SecretError::Unavailable(e.to_string()))
    }
}

impl SecretStore for KeyringStore {
    fn kind(&self) -> Backend {
        Backend::Keyring
    }

    fn backend(&self) -> &'static str {
        "keyring (Secret Service)"
    }

    fn load(&self, profile: &str) -> Result<SecretBundle, SecretError> {
        Ok(SecretBundle {
            api_key: read_entry(profile, "api_key")?,
            api_secret: read_entry(profile, "api_secret")?,
            oauth_token: read_entry(profile, "oauth_token")?,
        })
    }

    fn save(&self, profile: &str, bundle: &SecretBundle) -> Result<(), SecretError> {
        write_entry(profile, "api_key", bundle.api_key.as_deref())?;
        write_entry(profile, "api_secret", bundle.api_secret.as_deref())?;
        write_entry(profile, "oauth_token", bundle.oauth_token.as_deref())
    }

    fn delete(&self, profile: &str) -> Result<(), SecretError> {
        for field in ["api_key", "api_secret", "oauth_token"] {
            delete_entry(profile, field)?;
        }
        Ok(())
    }
}

fn read_entry(profile: &str, field: &str) -> Result<Option<String>, SecretError> {
    let entry = KeyringStore::entry(profile, field)?;
    match entry.get_password() {
        Ok(value) if value.is_empty() => Ok(None),
        Ok(value) => Ok(Some(value)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(SecretError::Backend(e.to_string())),
    }
}

fn write_entry(profile: &str, field: &str, value: Option<&str>) -> Result<(), SecretError> {
    let entry = KeyringStore::entry(profile, field)?;
    match value {
        Some(value) => entry
            .set_password(value)
            .map_err(|e| SecretError::Backend(e.to_string())),
        None => match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(SecretError::Backend(e.to_string())),
        },
    }
}

fn delete_entry(profile: &str, field: &str) -> Result<(), SecretError> {
    let entry = KeyringStore::entry(profile, field)?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(SecretError::Backend(e.to_string())),
    }
}

/// Arbitrary named secrets, used for provider sessions rather than Alpaca
/// credential bundles. Values are stored in the OS keyring when available and
/// otherwise in an owner-only file under the config directory.
#[derive(Debug, Clone)]
pub struct NamedSecrets {
    backend: Backend,
    root: PathBuf,
}

impl NamedSecrets {
    pub fn discover(
        paths: &Paths,
        backend: Backend,
    ) -> Result<(Self, Option<String>), SecretError> {
        let (backend, warning) = match backend {
            Backend::File => (Backend::File, None),
            Backend::Keyring => {
                if !KeyringStore::available() {
                    return Err(SecretError::Unavailable(
                        "no Secret Service is reachable; pass --secrets file to use an owner-only file instead"
                            .to_string(),
                    ));
                }
                (Backend::Keyring, None)
            }
            Backend::Auto => {
                if KeyringStore::available() {
                    (Backend::Keyring, None)
                } else {
                    (
                        Backend::File,
                        Some(
                            "OS keyring unavailable; provider sessions are stored in a 0600 file under the config directory"
                                .to_string(),
                        ),
                    )
                }
            }
        };
        Ok((
            Self {
                backend,
                root: paths.root().to_path_buf(),
            },
            warning,
        ))
    }

    pub const fn backend(&self) -> Backend {
        self.backend
    }

    pub const fn backend_label(&self) -> &'static str {
        match self.backend {
            Backend::Keyring => "keyring (Secret Service)",
            Backend::File | Backend::Auto => "file (0600, plaintext)",
        }
    }

    fn entry(name: &str) -> Result<keyring::Entry, SecretError> {
        keyring::Entry::new(KEYRING_SERVICE, &format!("secret/{name}"))
            .map_err(|e| SecretError::Unavailable(e.to_string()))
    }

    fn path(&self, name: &str) -> Result<PathBuf, SecretError> {
        validate_secret_name(name)?;
        Ok(self.root.join("secrets").join(format!("{name}.json")))
    }

    pub fn load(&self, name: &str) -> Result<Option<String>, SecretError> {
        match self.backend {
            Backend::Keyring => match Self::entry(name)?.get_password() {
                Ok(value) if value.is_empty() => Ok(None),
                Ok(value) => Ok(Some(value)),
                Err(keyring::Error::NoEntry) => Ok(None),
                Err(e) => Err(SecretError::Backend(e.to_string())),
            },
            Backend::File | Backend::Auto => {
                let path = self.path(name)?;
                match fs::read_to_string(&path) {
                    Ok(value) if value.is_empty() => Ok(None),
                    Ok(value) => Ok(Some(value)),
                    Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
                    Err(e) => Err(SecretError::Backend(format!(
                        "reading {}: {e}",
                        path.display()
                    ))),
                }
            }
        }
    }

    pub fn save(&self, name: &str, value: &str) -> Result<(), SecretError> {
        match self.backend {
            Backend::Keyring => Self::entry(name)?
                .set_password(value)
                .map_err(|e| SecretError::Backend(e.to_string())),
            Backend::File | Backend::Auto => {
                let path = self.path(name)?;
                crate::config::write_private(&path, value.as_bytes())
                    .map_err(|e| SecretError::Backend(format!("writing {}: {e}", path.display())))
            }
        }
    }

    pub fn delete(&self, name: &str) -> Result<(), SecretError> {
        match self.backend {
            Backend::Keyring => match Self::entry(name)?.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
                Err(e) => Err(SecretError::Backend(e.to_string())),
            },
            Backend::File | Backend::Auto => {
                let path = self.path(name)?;
                match fs::remove_file(&path) {
                    Ok(()) => Ok(()),
                    Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                    Err(e) => Err(SecretError::Backend(format!(
                        "removing {}: {e}",
                        path.display()
                    ))),
                }
            }
        }
    }
}

fn validate_secret_name(name: &str) -> Result<(), SecretError> {
    let valid = !name.is_empty()
        && name.len() <= 64
        && !name.contains("..")
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if valid {
        Ok(())
    } else {
        Err(SecretError::Backend(format!(
            "invalid secret name {name:?}"
        )))
    }
}

/// Build the configured store, falling back to a file when asked to auto-select.
pub fn make_store(
    paths: &Paths,
    backend: Backend,
) -> Result<(Box<dyn SecretStore>, Option<String>), SecretError> {
    match backend {
        Backend::File => Ok((Box::new(FileStore::new(paths.profiles_dir())), None)),
        Backend::Keyring => {
            if !KeyringStore::available() {
                return Err(SecretError::Unavailable(
                    concat!(
                        "no Secret Service is reachable; pass --secrets file to use an ",
                        "owner-only file instead"
                    )
                    .to_string(),
                ));
            }
            Ok((Box::new(KeyringStore), None))
        }
        Backend::Auto => {
            if KeyringStore::available() {
                Ok((Box::new(KeyringStore), None))
            } else {
                Ok((
                    Box::new(FileStore::new(paths.profiles_dir())),
                    Some(
                        concat!(
                            "OS keyring unavailable; secrets stored in a 0600 file under ",
                            "the config directory"
                        )
                        .to_string(),
                    ),
                ))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_store_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let store = FileStore::new(dir.path().to_path_buf());

        assert!(!store.load("paper").unwrap().has_any());
        store
            .save("paper", &SecretBundle::api_key_pair("PK123", "SECRET"))
            .unwrap();
        let loaded = store.load("paper").unwrap();
        assert_eq!(loaded.api_key.as_deref(), Some("PK123"));
        assert_eq!(loaded.api_secret.as_deref(), Some("SECRET"));

        store.delete("paper").unwrap();
        assert!(!store.load("paper").unwrap().has_any());
    }

    #[cfg(unix)]
    #[test]
    fn file_store_uses_owner_only_permissions() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let store = FileStore::new(dir.path().to_path_buf());
        store
            .save("paper", &SecretBundle::api_key_pair("k", "s"))
            .unwrap();
        let mode = fs::metadata(dir.path().join("paper.secrets.toml"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }

    #[test]
    fn named_file_secrets_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::discover(Some(dir.path().to_path_buf()), None);
        let (store, warning) = NamedSecrets::discover(&paths, Backend::File).unwrap();
        assert!(warning.is_none());
        assert!(store.load("tv-session").unwrap().is_none());
        store.save("tv-session", "{\"x\":1}").unwrap();
        assert_eq!(
            store.load("tv-session").unwrap().as_deref(),
            Some("{\"x\":1}")
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(dir.path().join("secrets/tv-session.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }
        store.delete("tv-session").unwrap();
        assert!(store.load("tv-session").unwrap().is_none());
    }

    #[test]
    fn named_secrets_reject_path_components() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::discover(Some(dir.path().to_path_buf()), None);
        let (store, _) = NamedSecrets::discover(&paths, Backend::File).unwrap();
        assert!(store.save("../escape", "x").is_err());
        assert!(store.load("a/b").is_err());
    }

    #[test]
    fn secret_debug_is_redacted() {
        let secret = SecretString::new("super-secret");
        assert_eq!(format!("{secret:?}"), "\"[REDACTED]\"");
    }
}
