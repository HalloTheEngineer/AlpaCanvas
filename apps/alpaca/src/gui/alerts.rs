//! Local price alerts and their persistence.

use alpa_client::{Paths, ResolveOptions};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::Path,
};
use tracing::warn;

pub const MAX_ACTIVE: usize = 100;
pub const MAX_HISTORY: usize = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AlertCondition {
    Above,
    Below,
}

impl AlertCondition {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Above => "above",
            Self::Below => "below",
        }
    }

    pub const fn glyph(self) -> &'static str {
        match self {
            Self::Above => "≥",
            Self::Below => "≤",
        }
    }

    pub fn matches(self, price: f64, target: f64) -> bool {
        match self {
            Self::Above => price >= target,
            Self::Below => price <= target,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PriceAlert {
    pub id: u64,
    pub symbol: String,
    pub condition: AlertCondition,
    pub price: f64,
    pub created_at: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AlertEvent {
    pub id: u64,
    pub symbol: String,
    pub condition: AlertCondition,
    pub target: f64,
    pub price: f64,
    pub triggered_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Default)]
pub struct AlertStore {
    pub active: Vec<PriceAlert>,
    pub history: Vec<AlertEvent>,
    pub next_id: u64,
}

impl AlertStore {
    pub fn allocate_id(&mut self) -> u64 {
        let id = self.next_id.max(1);
        self.next_id = id.saturating_add(1);
        id
    }

    pub fn add(
        &mut self,
        symbol: &str,
        condition: AlertCondition,
        price: f64,
        at: DateTime<Utc>,
    ) -> PriceAlert {
        let alert = PriceAlert {
            id: self.allocate_id(),
            symbol: symbol.to_string(),
            condition,
            price,
            created_at: at,
        };
        self.active.push(alert.clone());
        if self.active.len() > MAX_ACTIVE {
            self.active.remove(0);
        }
        alert
    }

    pub fn remove(&mut self, id: u64) -> bool {
        let before = self.active.len();
        self.active.retain(|alert| alert.id != id);
        self.active.len() != before
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
    }
}

/// Check one symbol's latest price. Triggered alerts are removed from the
/// active list and returned so the caller can notify and persist.
pub fn check(
    store: &mut AlertStore,
    symbol: &str,
    price: f64,
    at: DateTime<Utc>,
) -> Vec<AlertEvent> {
    if !price.is_finite() {
        return Vec::new();
    }
    let mut triggered = Vec::new();
    let mut active = Vec::with_capacity(store.active.len());
    for alert in store.active.drain(..) {
        if alert.symbol == symbol && alert.condition.matches(price, alert.price) {
            triggered.push(AlertEvent {
                id: alert.id,
                symbol: alert.symbol,
                condition: alert.condition,
                target: alert.price,
                price,
                triggered_at: at,
            });
        } else {
            active.push(alert);
        }
    }
    store.active = active;
    for event in &triggered {
        store.history.insert(0, event.clone());
    }
    store.history.truncate(MAX_HISTORY);
    triggered
}

#[derive(Serialize, Deserialize)]
struct AlertFile {
    #[serde(default = "default_version")]
    version: u32,
    #[serde(default)]
    next_id: u64,
    #[serde(default)]
    active: Vec<PriceAlert>,
    #[serde(default)]
    history: Vec<AlertEvent>,
}

const fn default_version() -> u32 {
    1
}

pub fn load(options: &ResolveOptions) -> AlertStore {
    let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
    let path = paths.root().join("alerts.toml");
    let raw = match fs::read_to_string(&path) {
        Ok(raw) => raw,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return AlertStore::default(),
        Err(error) => {
            warn!(%error, path = %path.display(), "could not read alerts");
            return AlertStore::default();
        }
    };
    let file = match toml::from_str::<AlertFile>(&raw) {
        Ok(file) => file,
        Err(error) => {
            warn!(%error, path = %path.display(), "ignoring malformed alerts");
            return AlertStore::default();
        }
    };
    if file.version > 1 {
        warn!(version = file.version, "alerts use a newer schema");
    }

    let mut active = file
        .active
        .into_iter()
        .filter(|alert| valid_alert(alert.symbol.as_str(), alert.price))
        .take(MAX_ACTIVE)
        .collect::<Vec<_>>();
    let mut history = file
        .history
        .into_iter()
        .filter(|event| valid_alert(event.symbol.as_str(), event.target) && event.price.is_finite())
        .take(MAX_HISTORY)
        .collect::<Vec<_>>();
    let max_id = active
        .iter()
        .map(|alert| alert.id)
        .chain(history.iter().map(|event| event.id))
        .max()
        .unwrap_or(0);
    let next_id = file.next_id.max(max_id.saturating_add(1)).max(1);
    active.sort_by_key(|alert| alert.id);
    active.dedup_by_key(|alert| alert.id);
    history.sort_by_key(|event| std::cmp::Reverse(event.triggered_at));
    tracing::debug!(
        active = active.len(),
        history = history.len(),
        "alerts loaded"
    );
    AlertStore {
        active,
        history,
        next_id,
    }
}

pub fn save(options: &ResolveOptions, store: &AlertStore) -> Result<(), String> {
    let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
    paths.ensure().map_err(|error| error.to_string())?;
    let file = AlertFile {
        version: 1,
        next_id: store.next_id,
        active: store.active.clone(),
        history: store.history.clone(),
    };
    let body = toml::to_string(&file).map_err(|error| error.to_string())?;
    let path = paths.root().join("alerts.toml");
    write_atomic(&path, body.as_bytes()).map_err(|error| error.to_string())
}

fn valid_alert(symbol: &str, price: f64) -> bool {
    !symbol.is_empty()
        && symbol.len() <= 16
        && symbol.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '/')
        })
        && price.is_finite()
        && price > 0.0
}

fn write_atomic(path: &Path, body: &[u8]) -> io::Result<()> {
    let temporary = path.with_file_name("alerts.toml.tmp");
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

    fn options(dir: &std::path::Path) -> ResolveOptions {
        ResolveOptions {
            profile: None,
            config_dir: Some(dir.to_path_buf()),
            backend: Backend::File,
            env: EnvSnapshot::default(),
        }
    }

    fn now() -> DateTime<Utc> {
        DateTime::from_timestamp(1_763_704_800, 0).unwrap()
    }

    #[test]
    fn above_and_below_trigger_once() {
        let mut store = AlertStore::default();
        store.add("SPY", AlertCondition::Above, 600.0, now());
        store.add("SPY", AlertCondition::Below, 400.0, now());
        store.add("QQQ", AlertCondition::Above, 500.0, now());

        let events = check(&mut store, "SPY", 601.0, now());
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].target, 600.0);
        assert_eq!(store.active.len(), 2);
        assert!(check(&mut store, "SPY", 602.0, now()).is_empty());
    }

    #[test]
    fn history_is_newest_first_and_capped() {
        let mut store = AlertStore::default();
        for index in 0..(MAX_HISTORY + 5) {
            store.add("SPY", AlertCondition::Above, 1.0, now());
            let events = check(&mut store, "SPY", 2.0 + index as f64, now());
            assert_eq!(events.len(), 1);
        }
        assert_eq!(store.history.len(), MAX_HISTORY);
        assert!(store.history[0].price > store.history[1].price);
    }

    #[test]
    fn alerts_round_trip_and_allocate_ids() {
        let dir = tempfile::tempdir().unwrap();
        let options = options(dir.path());
        let mut store = AlertStore::default();
        let alert = store.add("SPY", AlertCondition::Above, 600.0, now());
        assert_eq!(alert.id, 1);
        save(&options, &store).unwrap();

        let mut loaded = load(&options);
        assert_eq!(loaded.active.len(), 1);
        assert_eq!(loaded.next_id, 2);
        let next = loaded.add("QQQ", AlertCondition::Below, 100.0, now());
        assert_eq!(next.id, 2);
    }

    #[test]
    fn malformed_alerts_fall_back_to_empty() {
        let dir = tempfile::tempdir().unwrap();
        let options = options(dir.path());
        std::fs::write(dir.path().join("alerts.toml"), "not = [valid").unwrap();
        assert!(load(&options).active.is_empty());
    }

    #[test]
    fn remove_and_clear_history() {
        let mut store = AlertStore::default();
        let alert = store.add("SPY", AlertCondition::Above, 600.0, now());
        assert!(store.remove(alert.id));
        assert!(!store.remove(alert.id));
        store.history.push(AlertEvent {
            id: 99,
            symbol: "SPY".to_string(),
            condition: AlertCondition::Above,
            target: 600.0,
            price: 601.0,
            triggered_at: now(),
        });
        store.clear_history();
        assert!(store.history.is_empty());
    }
}
