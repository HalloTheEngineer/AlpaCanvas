//! Best-effort on-disk cache for Finnhub profiles and metrics.
//!
//! The cache is not authoritative: corrupt files, permission errors, or a
//! version bump simply start empty and the next scan refetches.

use crate::{
    error::{Error, Result},
    snapshot::Snapshot,
};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

// v2 invalidates caches written before custom FINNHUB_BASE_URL endpoints were
// isolated. A mock or self-hosted endpoint could otherwise leave synthetic
// metrics in the production cache until the TTL expired.
const VERSION: u32 = 2;
const FILE: &str = "finnhub.json";
const CUSTOM_PREFIX: &str = "finnhub-";
const OFFICIAL_BASE: &str = "https://finnhub.io/api/v1";
const MAX_ENTRIES: usize = 2_000;
const PRUNE_AFTER_DAYS: i64 = 90;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub snapshot: Snapshot,
    pub profile_at: Option<DateTime<Utc>>,
    pub metrics_at: Option<DateTime<Utc>>,
}

impl Entry {
    pub fn profile_fresh(&self, now: DateTime<Utc>, ttl: Duration) -> bool {
        self.profile_at
            .is_some_and(|at| now.signed_duration_since(at) < ttl)
    }

    pub fn metrics_fresh(&self, now: DateTime<Utc>, ttl: Duration) -> bool {
        self.metrics_at
            .is_some_and(|at| now.signed_duration_since(at) < ttl)
    }

    fn last_seen(&self) -> Option<DateTime<Utc>> {
        match (self.profile_at, self.metrics_at) {
            (Some(left), Some(right)) => Some(left.max(right)),
            (left, right) => left.or(right),
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(default)]
struct CacheFile {
    version: u32,
    entries: BTreeMap<String, Entry>,
}

impl Default for CacheFile {
    fn default() -> Self {
        Self {
            version: VERSION,
            entries: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Cache {
    root: Option<PathBuf>,
    file: String,
}

impl Default for Cache {
    fn default() -> Self {
        Self {
            root: None,
            file: FILE.to_string(),
        }
    }
}

impl Cache {
    pub fn discover() -> Self {
        Self::discover_for(None)
    }

    /// Discover the default cache root. A custom Finnhub base gets its own
    /// cache file so loopback and self-hosted endpoints cannot mix snapshots
    /// with the official API.
    pub fn discover_for(base: Option<&str>) -> Self {
        let root = dirs::cache_dir().map(|dir| dir.join("alpacanvas").join("fundamentals"));
        match root {
            Some(root) => Self::new_for(root, base),
            None => Self::default(),
        }
    }

    pub fn new_at(root: impl Into<PathBuf>) -> Self {
        Self {
            root: Some(root.into()),
            file: FILE.to_string(),
        }
    }

    pub fn new_for(root: impl Into<PathBuf>, base: Option<&str>) -> Self {
        Self {
            root: Some(root.into()),
            file: cache_file(base),
        }
    }

    pub fn path(&self) -> Option<PathBuf> {
        self.root.as_ref().map(|root| root.join(&self.file))
    }

    pub fn load(&self) -> BTreeMap<String, Entry> {
        let Some(path) = self.path() else {
            return BTreeMap::new();
        };
        let Ok(raw) = fs::read_to_string(&path) else {
            return BTreeMap::new();
        };
        let Ok(file) = serde_json::from_str::<CacheFile>(&raw) else {
            return BTreeMap::new();
        };
        if file.version != VERSION {
            return BTreeMap::new();
        }
        file.entries
    }

    /// Persist these entries without dropping what another process wrote.
    ///
    /// A scan loads the whole cache, spends minutes fetching, then writes it
    /// back. The app and the CLI can overlap, so a plain write would restore
    /// the older view and lose the other process's profiles and metrics. Each
    /// field is taken from whichever side observed it later.
    pub fn merge_and_save(&self, entries: &BTreeMap<String, Entry>) -> Result<()> {
        let mut merged = self.load();
        for (symbol, entry) in entries {
            let target = merged.entry(symbol.clone()).or_default();
            if entry.profile_at >= target.profile_at {
                target.snapshot.profile = entry.snapshot.profile.clone();
                target.profile_at = entry.profile_at;
            }
            if entry.metrics_at >= target.metrics_at {
                target.snapshot.metrics = entry.snapshot.metrics.clone();
                target.metrics_at = entry.metrics_at;
            }
            if target.snapshot.symbol.is_empty() {
                target.snapshot.symbol = entry.snapshot.symbol.clone();
            }
        }
        self.save(&merged)
    }

    pub fn save(&self, entries: &BTreeMap<String, Entry>) -> Result<()> {
        let Some(root) = self.root.as_ref() else {
            return Ok(());
        };
        let now = Utc::now();
        let mut entries = entries.clone();
        entries.retain(|_, entry| {
            entry
                .last_seen()
                .is_some_and(|at| now.signed_duration_since(at) < Duration::days(PRUNE_AFTER_DAYS))
        });
        if entries.len() > MAX_ENTRIES {
            let mut ordered = entries.into_iter().collect::<Vec<_>>();
            ordered.sort_by_key(|(_, entry)| std::cmp::Reverse(entry.last_seen()));
            ordered.truncate(MAX_ENTRIES);
            entries = ordered.into_iter().collect();
        }
        let body = serde_json::to_vec(&CacheFile {
            version: VERSION,
            entries,
        })
        .map_err(|error| Error::Cache(error.to_string()))?;
        fs::create_dir_all(root).map_err(|error| Error::Cache(error.to_string()))?;
        write_atomic(&root.join(&self.file), &body)
    }
}

fn cache_file(base: Option<&str>) -> String {
    let Some(base) = base.map(str::trim).filter(|base| !base.is_empty()) else {
        return FILE.to_string();
    };
    let normalized = base.trim_end_matches('/');
    if normalized.eq_ignore_ascii_case(OFFICIAL_BASE) {
        return FILE.to_string();
    }
    format!("{CUSTOM_PREFIX}{:016x}.json", fnv1a(normalized.as_bytes()))
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn write_atomic(path: &Path, body: &[u8]) -> Result<()> {
    // A unique temporary file per write, so overlapping refreshes cannot move
    // each other's partial entry into place.
    alpa_store::atomic_write_path(path, body).map_err(|error| Error::Cache(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::Profile;

    #[test]
    fn a_second_writer_keeps_the_first_processes_entries() {
        let directory = tempfile::tempdir().unwrap();
        let cache = Cache::new_at(directory.path());
        let now = Utc::now();
        // The app refreshes AAPL and writes it.
        let mut app = BTreeMap::new();
        app.insert("AAPL".to_string(), entry("AAPL", now, now));
        cache.merge_and_save(&app).unwrap();
        // The CLI started from an older view that did not include AAPL, then
        // fetched MSFT.
        let mut cli = BTreeMap::new();
        cli.insert("MSFT".to_string(), entry("MSFT", now, now));
        cache.merge_and_save(&cli).unwrap();
        let stored = cache.load();
        assert!(stored.contains_key("AAPL"), "the app's entry survived");
        assert!(stored.contains_key("MSFT"), "the CLI's entry was added");
        // A newer observation on one side replaces the older field.
        let later = now + Duration::seconds(30);
        let mut refreshed = BTreeMap::new();
        refreshed.insert("AAPL".to_string(), entry("AAPL", later, now));
        cache.merge_and_save(&refreshed).unwrap();
        assert_eq!(cache.load()["AAPL"].profile_at, Some(later));
    }

    fn entry(name: &str, profile_at: DateTime<Utc>, metrics_at: DateTime<Utc>) -> Entry {
        Entry {
            snapshot: Snapshot {
                symbol: name.to_string(),
                profile: Profile {
                    name: Some(name.to_string()),
                    ..Profile::default()
                },
                metrics: BTreeMap::new(),
            },
            profile_at: Some(profile_at),
            metrics_at: Some(metrics_at),
        }
    }

    #[test]
    fn saves_and_loads_entries() {
        let dir = tempfile::tempdir().unwrap();
        let cache = Cache::new_at(dir.path());
        let now = Utc::now();
        let entries = BTreeMap::from([("AAPL".to_string(), entry("Apple", now, now))]);
        cache.save(&entries).unwrap();
        let loaded = cache.load();
        assert_eq!(loaded.len(), 1);
        assert_eq!(
            loaded["AAPL"].snapshot.profile.name.as_deref(),
            Some("Apple")
        );
    }

    #[test]
    fn freshness_uses_each_timestamp() {
        let now = Utc::now();
        let fresh = entry("AAPL", now, now);
        assert!(fresh.profile_fresh(now, Duration::days(30)));
        assert!(fresh.metrics_fresh(now, Duration::days(1)));

        let stale = entry("AAPL", now - Duration::days(31), now - Duration::days(2));
        assert!(!stale.profile_fresh(now, Duration::days(30)));
        assert!(!stale.metrics_fresh(now, Duration::days(1)));
    }

    #[test]
    fn corrupt_or_old_files_start_empty() {
        let dir = tempfile::tempdir().unwrap();
        let cache = Cache::new_at(dir.path());
        fs::create_dir_all(dir.path()).unwrap();
        fs::write(dir.path().join(FILE), "not json").unwrap();
        assert!(cache.load().is_empty());

        fs::write(dir.path().join(FILE), r#"{"version":99,"entries":{}}"#).unwrap();
        assert!(cache.load().is_empty());
    }

    #[test]
    fn old_entries_are_pruned() {
        let dir = tempfile::tempdir().unwrap();
        let cache = Cache::new_at(dir.path());
        let now = Utc::now();
        let entries = BTreeMap::from([(
            "OLD".to_string(),
            entry("Old", now - Duration::days(91), now - Duration::days(91)),
        )]);
        cache.save(&entries).unwrap();
        assert!(cache.load().is_empty());
    }

    #[test]
    fn custom_endpoints_get_separate_cache_files() {
        let dir = tempfile::tempdir().unwrap();
        let official = Cache::new_for(dir.path(), None);
        let first = Cache::new_for(dir.path(), Some("http://127.0.0.1:8771/api/v1"));
        let second = Cache::new_for(dir.path(), Some("http://127.0.0.1:8772/api/v1/"));
        assert_eq!(official.path().unwrap().file_name().unwrap(), FILE);
        assert_ne!(first.path(), official.path());
        assert_ne!(first.path(), second.path());
        let repeat = Cache::new_for(dir.path(), Some("http://127.0.0.1:8771/api/v1"));
        assert_eq!(first.path(), repeat.path());
        let official_override = Cache::new_for(dir.path(), Some(OFFICIAL_BASE));
        assert_eq!(official_override.path(), official.path());
    }

    #[test]
    fn version_one_caches_are_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let cache = Cache::new_at(dir.path());
        fs::create_dir_all(dir.path()).unwrap();
        fs::write(
            dir.path().join(FILE),
            r#"{"version":1,"entries":{"AAPL":{"snapshot":{"symbol":"AAPL"}}}}"#,
        )
        .unwrap();
        assert!(cache.load().is_empty());
    }

    #[test]
    fn a_missing_root_is_a_no_op() {
        let cache = Cache::default();
        assert!(cache.load().is_empty());
        assert!(cache.save(&BTreeMap::new()).is_ok());
    }
}
