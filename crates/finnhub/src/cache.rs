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

const VERSION: u32 = 1;
const FILE: &str = "finnhub.json";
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

#[derive(Clone, Debug, Default)]
pub struct Cache {
    root: Option<PathBuf>,
}

impl Cache {
    pub fn discover() -> Self {
        Self {
            root: dirs::cache_dir().map(|dir| dir.join("alpacanvas").join("fundamentals")),
        }
    }

    pub fn new_at(root: impl Into<PathBuf>) -> Self {
        Self {
            root: Some(root.into()),
        }
    }

    pub fn path(&self) -> Option<PathBuf> {
        self.root.as_ref().map(|root| root.join(FILE))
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
        write_atomic(&root.join(FILE), &body)
    }
}

fn write_atomic(path: &Path, body: &[u8]) -> Result<()> {
    let temporary = path.with_extension("json.tmp");
    fs::write(&temporary, body).map_err(|error| Error::Cache(error.to_string()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&temporary, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&temporary, path).map_err(|error| Error::Cache(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::Profile;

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
    fn a_missing_root_is_a_no_op() {
        let cache = Cache::default();
        assert!(cache.load().is_empty());
        assert!(cache.save(&BTreeMap::new()).is_ok());
    }
}
