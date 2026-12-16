//! Persisted custom heatmaps and view preferences.
//!
//! Saved maps live in `heatmaps.toml` next to `alerts.toml` and
//! `drawings.toml`, so `ui.toml` stays a small desktop-state file.

use crate::gui::state::clean_symbol;
use alpa_client::{Paths, ResolveOptions};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    io::{self, Write},
    path::Path,
};
use tracing::warn;

pub(crate) const MAX_SAVED_HEATMAPS: usize = 24;
pub(crate) const MAX_HEATMAP_SYMBOLS: usize = 600;
const MAX_NAME_CHARS: usize = 40;

/// One named custom symbol list.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct SavedHeatmap {
    pub name: String,
    pub symbols: Vec<String>,
}

/// Preferences plus saved maps.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct HeatmapStore {
    /// Last selected source id: `portfolio`, `index:…`, or `custom:…`.
    pub source: Option<String>,
    pub metric: Option<String>,
    pub size: Option<String>,
    pub color_limit: Option<f64>,
    pub group_sector: Option<bool>,
    pub heatmaps: Vec<SavedHeatmap>,
}

impl HeatmapStore {
    pub(crate) fn load(options: &ResolveOptions) -> Self {
        let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
        let path = paths.root().join("heatmaps.toml");
        let raw = match fs::read_to_string(&path) {
            Ok(raw) => raw,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Self::default(),
            Err(error) => {
                warn!(%error, path = %path.display(), "could not read heatmaps");
                return Self::default();
            }
        };
        let mut store = match toml::from_str::<Self>(&raw) {
            Ok(store) => store,
            Err(error) => {
                warn!(%error, path = %path.display(), "ignoring malformed heatmaps");
                return Self::default();
            }
        };
        store.normalize();
        store
    }

    pub(crate) fn save(&self, options: &ResolveOptions) -> Result<(), String> {
        let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
        paths.ensure().map_err(|error| error.to_string())?;
        let body = toml::to_string(self).map_err(|error| error.to_string())?;
        let path = paths.root().join("heatmaps.toml");
        write_atomic(&path, body.as_bytes()).map_err(|error| error.to_string())
    }

    /// Drop malformed names and symbols, deduplicate, and cap the list.
    pub(crate) fn normalize(&mut self) {
        self.color_limit = self
            .color_limit
            .filter(|value| value.is_finite() && *value > 0.0)
            .map(|value| value.clamp(0.5, 25.0));
        let mut names = HashSet::new();
        let mut output = Vec::new();
        for saved in self.heatmaps.drain(..) {
            let Some(name) = clean_name(&saved.name) else {
                continue;
            };
            if !names.insert(name.to_ascii_lowercase()) {
                continue;
            }
            let symbols = clean_symbols(&saved.symbols);
            if symbols.is_empty() {
                continue;
            }
            output.push(SavedHeatmap { name, symbols });
            if output.len() >= MAX_SAVED_HEATMAPS {
                break;
            }
        }
        self.heatmaps = output;
    }

    pub(crate) fn saved(&self, name: &str) -> Option<&SavedHeatmap> {
        self.heatmaps
            .iter()
            .find(|saved| saved.name.eq_ignore_ascii_case(name))
    }

    pub(crate) fn symbols_for(&self, name: &str) -> Option<&Vec<String>> {
        self.saved(name).map(|saved| &saved.symbols)
    }

    /// Whether a saved map owns this name, ignoring the map being renamed.
    pub(crate) fn name_taken(&self, name: &str, original: Option<&str>) -> bool {
        self.saved(name).is_some()
            && original.is_none_or(|original| !original.eq_ignore_ascii_case(name))
    }

    /// A free name close to `base`, for saving a snapshot without overwriting.
    pub(crate) fn free_name(&self, base: &str) -> String {
        if self.saved(base).is_none() {
            return base.to_string();
        }
        for suffix in 2.. {
            let candidate = format!("{base} {suffix}");
            if self.saved(&candidate).is_none() {
                return candidate;
            }
        }
        base.to_string()
    }

    /// Add or replace a custom map. Returns the stored name.
    pub(crate) fn upsert(&mut self, name: &str, symbols: &[String]) -> Result<String, String> {
        let name = normalize_name(name)?;
        let symbols = clean_symbols(symbols);
        if symbols.is_empty() {
            return Err("Add at least one symbol".to_string());
        }
        if let Some(existing) = self
            .heatmaps
            .iter_mut()
            .find(|saved| saved.name.eq_ignore_ascii_case(&name))
        {
            existing.name = name.clone();
            existing.symbols = symbols;
            return Ok(name);
        }
        if self.heatmaps.len() >= MAX_SAVED_HEATMAPS {
            return Err(format!(
                "At most {MAX_SAVED_HEATMAPS} custom heatmaps can be saved"
            ));
        }
        self.heatmaps.push(SavedHeatmap {
            name: name.clone(),
            symbols,
        });
        Ok(name)
    }

    pub(crate) fn remove(&mut self, name: &str) {
        self.heatmaps
            .retain(|saved| !saved.name.eq_ignore_ascii_case(name));
    }
}

/// Trim and validate a user-supplied heatmap name.
pub(crate) fn normalize_name(value: &str) -> Result<String, String> {
    clean_name(value).ok_or_else(|| {
        format!("Enter a name of up to {MAX_NAME_CHARS} characters without control characters")
    })
}

fn clean_name(value: &str) -> Option<String> {
    let name = value.trim();
    if name.is_empty()
        || name.chars().count() > MAX_NAME_CHARS
        || name.chars().any(char::is_control)
    {
        return None;
    }
    Some(name.to_string())
}

fn clean_symbols(symbols: &[String]) -> Vec<String> {
    let mut output = Vec::new();
    let mut seen = HashSet::new();
    for raw in symbols {
        let Some(symbol) = clean_symbol(raw) else {
            continue;
        };
        if seen.insert(symbol.clone()) {
            output.push(symbol);
        }
        if output.len() >= MAX_HEATMAP_SYMBOLS {
            break;
        }
    }
    output
}

fn write_atomic(path: &Path, body: &[u8]) -> io::Result<()> {
    let temporary = path.with_file_name("heatmaps.toml.tmp");
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&temporary)?;
        file.write_all(body)?;
        file.sync_all()?;
        fs::set_permissions(&temporary, fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(not(unix))]
    {
        let mut file = fs::File::create(&temporary)?;
        file.write_all(body)?;
        file.sync_all()?;
    }
    if let Err(error) = fs::rename(&temporary, path) {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use alpa_client::{Backend, EnvSnapshot};

    fn options(dir: &Path) -> ResolveOptions {
        ResolveOptions {
            profile: None,
            config_dir: Some(dir.to_path_buf()),
            backend: Backend::File,
            env: EnvSnapshot::default(),
        }
    }

    #[test]
    fn normalizes_names_and_symbols() {
        let mut store = HeatmapStore {
            heatmaps: vec![
                SavedHeatmap {
                    name: "  Tech  ".to_string(),
                    symbols: vec![
                        "aapl".to_string(),
                        "AAPL".to_string(),
                        "bad sym".to_string(),
                    ],
                },
                SavedHeatmap {
                    name: "tech".to_string(),
                    symbols: vec!["MSFT".to_string()],
                },
                SavedHeatmap {
                    name: " ".to_string(),
                    symbols: vec!["AAPL".to_string()],
                },
                SavedHeatmap {
                    name: "Empty".to_string(),
                    symbols: Vec::new(),
                },
            ],
            ..HeatmapStore::default()
        };
        store.normalize();
        assert_eq!(store.heatmaps.len(), 1);
        assert_eq!(store.heatmaps[0].name, "Tech");
        assert_eq!(store.heatmaps[0].symbols, vec!["AAPL"]);
    }

    #[test]
    fn upserts_and_removes() {
        let mut store = HeatmapStore::default();
        assert_eq!(store.upsert("Tech", &["aapl".to_string()]).unwrap(), "Tech");
        assert_eq!(store.upsert("tech", &["MSFT".to_string()]).unwrap(), "tech");
        assert_eq!(store.heatmaps.len(), 1);
        assert_eq!(store.heatmaps[0].symbols, vec!["MSFT"]);
        store.remove("TECH");
        assert!(store.heatmaps.is_empty());
    }

    #[test]
    fn name_conflicts_respect_the_edited_map() {
        let mut store = HeatmapStore::default();
        store.upsert("Tech", &["AAPL".to_string()]).unwrap();
        store.upsert("Banks", &["MSFT".to_string()]).unwrap();
        assert!(store.name_taken("tech", None));
        assert!(!store.name_taken("Tech", Some("tech")));
        assert!(store.name_taken("BANKS", Some("Tech")));
        assert!(!store.name_taken("New", None));
        assert_eq!(store.free_name("Tech"), "Tech 2");
        assert_eq!(store.free_name("Banks"), "Banks 2");
        assert_eq!(store.free_name("Fresh"), "Fresh");
    }

    #[test]
    fn rejects_empty_maps() {
        let mut store = HeatmapStore::default();
        assert!(store.upsert("", &["AAPL".to_string()]).is_err());
        assert!(store.upsert("Empty", &[]).is_err());
        assert!(store.upsert("Bad", &["bad symbol".to_string()]).is_err());
    }

    #[test]
    fn round_trips_preferences_and_maps() {
        let dir = tempfile::tempdir().unwrap();
        let options = options(dir.path());
        let store = HeatmapStore {
            source: Some("index:us-spx".to_string()),
            metric: Some("week".to_string()),
            size: Some("equal".to_string()),
            color_limit: Some(5.0),
            group_sector: Some(true),
            heatmaps: vec![SavedHeatmap {
                name: "Tech".to_string(),
                symbols: vec!["AAPL".to_string(), "XETR:SAP".to_string()],
            }],
        };
        store.save(&options).unwrap();
        let loaded = HeatmapStore::load(&options);
        assert_eq!(loaded.source.as_deref(), Some("index:us-spx"));
        assert_eq!(loaded.metric.as_deref(), Some("week"));
        assert_eq!(loaded.size.as_deref(), Some("equal"));
        assert_eq!(loaded.color_limit, Some(5.0));
        assert_eq!(loaded.group_sector, Some(true));
        assert_eq!(loaded.heatmaps.len(), 1);
        assert_eq!(loaded.heatmaps[0].symbols, vec!["AAPL", "XETR:SAP"]);
    }

    #[test]
    fn malformed_files_are_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let options = options(dir.path());
        let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
        paths.ensure().unwrap();
        fs::write(paths.root().join("heatmaps.toml"), "not = [valid").unwrap();
        let loaded = HeatmapStore::load(&options);
        assert!(loaded.heatmaps.is_empty());
    }
}
