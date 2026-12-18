//! Workspace persistence: open tabs and recent symbols.

use super::model::{ChartSession, Tab, MAX_RECENT_SYMBOLS, MAX_TABS};
use crate::gui::state::ChartView;
use crate::gui::watchlist::WatchCtx;
use alpa_client::{Paths, ResolveOptions};
use alpa_domain::Timeframe;
use serde::{Deserialize, Serialize};
use std::str::FromStr;
use std::{
    fs,
    io::{self, Write},
    path::Path,
};
use tracing::warn;

/// One saved tab. Empty fields are omitted from the file.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct SavedTab {
    pub kind: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub symbol: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeframe: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price_low: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price_high: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct WorkspaceFile {
    #[serde(default)]
    pub tabs: Vec<SavedTab>,
    #[serde(default)]
    pub active: usize,
    #[serde(default)]
    pub recent_symbols: Vec<String>,
}

impl WorkspaceFile {
    pub(crate) fn load(options: &ResolveOptions) -> Self {
        let path = workspace_path(options);
        let raw = match fs::read_to_string(&path) {
            Ok(raw) => raw,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Self::default(),
            Err(error) => {
                warn!(%error, path = %path.display(), "could not read workspace");
                return Self::default();
            }
        };
        let mut file = match toml::from_str::<Self>(&raw) {
            Ok(file) => file,
            Err(error) => {
                warn!(%error, path = %path.display(), "ignoring malformed workspace");
                return Self::default();
            }
        };
        file.normalize();
        file
    }

    pub(crate) fn save(&self, options: &ResolveOptions) -> Result<(), String> {
        let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
        paths.ensure().map_err(|error| error.to_string())?;
        let body = toml::to_string(self).map_err(|error| error.to_string())?;
        write_atomic(&workspace_path(options), body.as_bytes()).map_err(|error| error.to_string())
    }

    fn normalize(&mut self) {
        self.tabs.retain(|tab| !tab.kind.trim().is_empty());
        self.tabs.truncate(MAX_TABS);
        self.recent_symbols
            .retain(|symbol| !symbol.trim().is_empty());
        self.recent_symbols.truncate(MAX_RECENT_SYMBOLS);
    }
}

fn workspace_path(options: &ResolveOptions) -> std::path::PathBuf {
    let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
    paths.root().join("workspace.toml")
}

fn write_atomic(path: &Path, body: &[u8]) -> io::Result<()> {
    let temporary = path.with_file_name("workspace.toml.tmp");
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

pub(crate) fn saved_tab(tab: &Tab) -> SavedTab {
    let mut saved = SavedTab {
        kind: tab.kind.id().to_string(),
        symbol: tab.symbol.clone(),
        source: tab.source.clone(),
        ..SavedTab::default()
    };
    if let Some(session) = &tab.session {
        saved.symbol = session.symbol.clone();
        saved.timeframe = Some(session.timeframe.as_api().to_string());
        saved.view = Some(session.view.as_str().to_string());
        saved.offset = Some(session.offset);
        saved.visible = Some(session.visible);
        if let Some((low, high)) = session.price_range {
            saved.price_low = Some(low);
            saved.price_high = Some(high);
        }
    }
    saved
}

pub(crate) fn session_from_saved(saved: &SavedTab, ctx: &WatchCtx) -> ChartSession {
    let state = ctx.state.borrow();
    let symbol = if saved.symbol.trim().is_empty() {
        state.selected.clone()
    } else {
        saved.symbol.trim().to_ascii_uppercase()
    };
    ChartSession {
        symbol,
        timeframe: saved
            .timeframe
            .as_deref()
            .and_then(|value| Timeframe::from_str(value).ok())
            .unwrap_or(state.timeframe),
        view: match saved.view.as_deref() {
            Some("equity") => ChartView::Equity,
            _ => ChartView::Chart,
        },
        offset: saved.offset.unwrap_or(0),
        visible: saved.visible.unwrap_or(state.visible).max(1),
        price_range: saved
            .price_low
            .zip(saved.price_high)
            .filter(|(low, high)| low.is_finite() && high.is_finite() && low < high),
    }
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
    fn round_trips_tabs_and_recents() {
        let dir = tempfile::tempdir().unwrap();
        let options = options(dir.path());
        let file = WorkspaceFile {
            tabs: vec![
                SavedTab {
                    kind: "chart".to_string(),
                    symbol: "AAPL".to_string(),
                    timeframe: Some("5Min".to_string()),
                    view: Some("chart".to_string()),
                    offset: Some(3),
                    visible: Some(120),
                    ..SavedTab::default()
                },
                SavedTab {
                    kind: "overview".to_string(),
                    symbol: "MSFT".to_string(),
                    ..SavedTab::default()
                },
            ],
            active: 1,
            recent_symbols: vec!["AAPL".to_string(), "MSFT".to_string()],
        };
        file.save(&options).unwrap();
        let loaded = WorkspaceFile::load(&options);
        assert_eq!(loaded.tabs.len(), 2);
        assert_eq!(loaded.active, 1);
        assert_eq!(loaded.tabs[0].symbol, "AAPL");
        assert_eq!(loaded.tabs[0].offset, Some(3));
        assert_eq!(loaded.recent_symbols, vec!["AAPL", "MSFT"]);
    }

    #[test]
    fn legacy_crop_flag_is_ignored_without_losing_the_manual_range() {
        let dir = tempfile::tempdir().unwrap();
        let options = options(dir.path());
        fs::write(
            dir.path().join("workspace.toml"),
            r#"
active = 0
recent_symbols = []

[[tabs]]
kind = "chart"
symbol = "AAPL"
price_low = 10.0
price_high = 20.0
price_crop = true
"#,
        )
        .unwrap();

        let loaded = WorkspaceFile::load(&options);
        assert_eq!(loaded.tabs[0].price_low, Some(10.0));
        assert_eq!(loaded.tabs[0].price_high, Some(20.0));
        let saved = toml::to_string(&loaded).unwrap();
        assert!(!saved.contains("price_crop"));
    }

    #[test]
    fn malformed_and_missing_files_are_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let options = options(dir.path());
        assert!(WorkspaceFile::load(&options).tabs.is_empty());
        fs::write(dir.path().join("workspace.toml"), "this is not toml").unwrap();
        assert!(WorkspaceFile::load(&options).tabs.is_empty());
    }

    #[test]
    fn normalization_caps_tabs_and_recents() {
        let mut file = WorkspaceFile {
            tabs: (0..40)
                .map(|_| SavedTab {
                    kind: "chart".to_string(),
                    ..SavedTab::default()
                })
                .collect(),
            recent_symbols: (0..20).map(|index| format!("S{index}")).collect(),
            ..WorkspaceFile::default()
        };
        file.normalize();
        assert_eq!(file.tabs.len(), MAX_TABS);
        assert_eq!(file.recent_symbols.len(), MAX_RECENT_SYMBOLS);
    }
}
