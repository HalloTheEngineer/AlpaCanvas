//! Versioned on-disk cache for account equity history.
//!
//! Equity history is account data. The cache is scoped by a hash of the
//! environment and account id so one account can never read another account's
//! curve. Files contain only timestamps, equity values, the base value, and
//! fetch time; no account number, token, position, or order data is stored.

use crate::config::write_private;
use alpa_domain::{EquityRange, IntradayReporting, PortfolioHistory};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

const CACHE_VERSION: u32 = 2;
const MAX_FILES: usize = 64;
const MAX_BYTES: u64 = 20 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct EquityScope {
    environment: String,
    account_id: String,
}

impl EquityScope {
    pub fn new(live: bool, account_id: impl Into<String>) -> Self {
        Self {
            environment: if live {
                "live".to_string()
            } else {
                "paper".to_string()
            },
            account_id: account_id.into(),
        }
    }

    fn hash(&self) -> u64 {
        let raw = format!("{}:{}", self.environment, self.account_id);
        fnv1a(raw.as_bytes())
    }
}

#[derive(Debug, Clone)]
pub struct CachedEquity {
    pub history: PortfolioHistory,
    pub fetched_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct EquityCache {
    root: Option<PathBuf>,
}

impl EquityCache {
    pub fn discover() -> Self {
        Self {
            root: dirs::cache_dir().map(|dir| dir.join("alpacanvas").join("equity")),
        }
    }

    pub fn new_at(root: impl Into<PathBuf>) -> Self {
        Self {
            root: Some(root.into()),
        }
    }

    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    pub fn load(
        &self,
        scope: &EquityScope,
        range: EquityRange,
        reporting: IntradayReporting,
    ) -> Option<CachedEquity> {
        let root = self.root.as_ref()?;
        let scope_hash = format!("{:016x}", scope.hash());
        let raw = fs::read_to_string(root.join(file_name(&scope_hash, range, reporting))).ok()?;
        let file: CachedFile = serde_json::from_str(&raw).ok()?;
        if file.version != CACHE_VERSION
            || file.scope != scope_hash
            || file.history.range != range
            || file.history.reporting != reporting
            || file.history.is_empty()
        {
            return None;
        }
        Some(CachedEquity {
            history: file.history,
            fetched_at: file.fetched_at,
        })
    }

    pub fn save(
        &self,
        scope: &EquityScope,
        history: &PortfolioHistory,
        fetched_at: DateTime<Utc>,
    ) -> io::Result<()> {
        let Some(root) = self.root.as_ref() else {
            return Ok(());
        };
        if history.is_empty() {
            return Ok(());
        }
        let scope_hash = format!("{:016x}", scope.hash());
        let file = CachedFile {
            version: CACHE_VERSION,
            scope: scope_hash.clone(),
            fetched_at,
            history: history.clone(),
        };
        let body = serde_json::to_vec(&file)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        let path = root.join(file_name(&scope_hash, history.range, history.reporting));
        let temporary = path.with_extension("tmp");
        write_private(&temporary, &body)?;
        if let Err(error) = fs::rename(&temporary, &path) {
            let _ = fs::remove_file(&temporary);
            return Err(error);
        }
        self.prune();
        Ok(())
    }

    pub fn clear(&self) -> io::Result<usize> {
        let Some(root) = self.root.as_ref() else {
            return Ok(0);
        };
        if !root.exists() {
            return Ok(0);
        }
        let removed = self.stats().map(|(files, _)| files).unwrap_or(0);
        fs::remove_dir_all(root)?;
        Ok(removed)
    }

    pub fn stats(&self) -> io::Result<(usize, u64)> {
        let Some(root) = self.root.as_ref() else {
            return Ok((0, 0));
        };
        let entries = match fs::read_dir(root) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok((0, 0)),
            Err(error) => return Err(error),
        };
        let mut files = 0;
        let mut bytes = 0;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|value| value.to_str()) != Some("json") {
                continue;
            }
            files += 1;
            bytes += entry.metadata().map(|meta| meta.len()).unwrap_or(0);
        }
        Ok((files, bytes))
    }

    pub fn prune(&self) {
        let Some(root) = self.root.as_ref() else {
            return;
        };
        let Ok(entries) = fs::read_dir(root) else {
            return;
        };
        let mut files = entries
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                if path.extension().and_then(|value| value.to_str()) != Some("json") {
                    return None;
                }
                let meta = entry.metadata().ok()?;
                let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                Some((modified, meta.len(), path))
            })
            .collect::<Vec<_>>();
        files.sort_by_key(|(modified, _, _)| *modified);

        let mut total = files.iter().map(|(_, size, _)| *size).sum::<u64>();
        let mut count = files.len();
        for (_, size, path) in files {
            if count <= MAX_FILES && total <= MAX_BYTES {
                break;
            }
            if fs::remove_file(path).is_ok() {
                count = count.saturating_sub(1);
                total = total.saturating_sub(size);
            }
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct CachedFile {
    version: u32,
    scope: String,
    fetched_at: DateTime<Utc>,
    history: PortfolioHistory,
}

fn file_name(scope_hash: &str, range: EquityRange, reporting: IntradayReporting) -> String {
    format!(
        "{scope_hash}-{}-{}.json",
        range.cache_key(),
        reporting.as_api()
    )
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100_0000_01b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;
    use alpa_domain::{EquityPoint, EquityRange, PortfolioRange};
    use chrono::TimeZone;
    use rust_decimal::Decimal;

    fn history(range: EquityRange, values: &[i64]) -> PortfolioHistory {
        let points = values
            .iter()
            .enumerate()
            .map(|(index, value)| EquityPoint {
                time: Utc
                    .with_ymd_and_hms(2026, 11, 20, index as u32, 0, 0)
                    .single()
                    .unwrap(),
                equity: Decimal::from(*value),
            })
            .collect();
        PortfolioHistory {
            range,
            reporting: IntradayReporting::MarketHours,
            timeframe: "1D".to_string(),
            base_value: values.first().map(|value| Decimal::from(*value)),
            base_value_asof: None,
            points,
            cashflows: Vec::new(),
        }
    }

    #[test]
    fn round_trips_equity_history() {
        let dir = tempfile::tempdir().unwrap();
        let cache = EquityCache::new_at(dir.path());
        let scope = EquityScope::new(false, "account-a");
        let history = history(EquityRange::preset(PortfolioRange::Month), &[100, 102, 101]);
        let fetched_at = Utc.with_ymd_and_hms(2026, 11, 28, 12, 0, 0).unwrap();
        cache.save(&scope, &history, fetched_at).unwrap();

        let loaded = cache
            .load(
                &scope,
                EquityRange::preset(PortfolioRange::Month),
                IntradayReporting::MarketHours,
            )
            .unwrap();
        assert_eq!(loaded.history.points.len(), 3);
        assert_eq!(loaded.history.points[2].equity, Decimal::from(101));
        assert_eq!(loaded.fetched_at, fetched_at);
    }

    #[test]
    fn scopes_are_isolated() {
        let dir = tempfile::tempdir().unwrap();
        let cache = EquityCache::new_at(dir.path());
        let paper = EquityScope::new(false, "same-id");
        let live = EquityScope::new(true, "same-id");
        cache
            .save(
                &paper,
                &history(EquityRange::preset(PortfolioRange::Month), &[100]),
                Utc::now(),
            )
            .unwrap();
        assert!(cache
            .load(
                &live,
                EquityRange::preset(PortfolioRange::Month),
                IntradayReporting::MarketHours
            )
            .is_none());
        assert!(cache
            .load(
                &EquityScope::new(false, "other"),
                EquityRange::preset(PortfolioRange::Month),
                IntradayReporting::MarketHours
            )
            .is_none());
    }

    #[test]
    fn reporting_modes_are_isolated() {
        let dir = tempfile::tempdir().unwrap();
        let cache = EquityCache::new_at(dir.path());
        let scope = EquityScope::new(false, "account-a");
        let mut history = history(EquityRange::preset(PortfolioRange::Day), &[100, 101]);
        history.reporting = IntradayReporting::ExtendedHours;
        cache.save(&scope, &history, Utc::now()).unwrap();
        assert!(cache
            .load(
                &scope,
                EquityRange::preset(PortfolioRange::Day),
                IntradayReporting::MarketHours
            )
            .is_none());
        assert!(cache
            .load(
                &scope,
                EquityRange::preset(PortfolioRange::Day),
                IntradayReporting::ExtendedHours
            )
            .is_some());
    }

    #[test]
    fn custom_ranges_are_isolated() {
        let dir = tempfile::tempdir().unwrap();
        let cache = EquityCache::new_at(dir.path());
        let scope = EquityScope::new(false, "account-a");
        let start = chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        let end = chrono::NaiveDate::from_ymd_opt(2026, 1, 31).unwrap();
        let range = EquityRange::Custom { start, end };
        cache
            .save(&scope, &history(range, &[100, 101]), Utc::now())
            .unwrap();
        assert!(cache
            .load(&scope, range, IntradayReporting::MarketHours)
            .is_some());
        assert!(cache
            .load(
                &scope,
                EquityRange::Custom {
                    start,
                    end: chrono::NaiveDate::from_ymd_opt(2026, 2, 1).unwrap(),
                },
                IntradayReporting::MarketHours
            )
            .is_none());
    }

    #[test]
    fn ranges_are_isolated() {
        let dir = tempfile::tempdir().unwrap();
        let cache = EquityCache::new_at(dir.path());
        let scope = EquityScope::new(false, "account-a");
        cache
            .save(
                &scope,
                &history(EquityRange::preset(PortfolioRange::Day), &[100]),
                Utc::now(),
            )
            .unwrap();
        assert!(cache
            .load(
                &scope,
                EquityRange::preset(PortfolioRange::Week),
                IntradayReporting::MarketHours
            )
            .is_none());
    }

    #[test]
    fn clears_cached_files() {
        let dir = tempfile::tempdir().unwrap();
        let cache = EquityCache::new_at(dir.path());
        let scope = EquityScope::new(false, "account-a");
        cache
            .save(
                &scope,
                &history(EquityRange::preset(PortfolioRange::Day), &[100]),
                Utc::now(),
            )
            .unwrap();
        cache
            .save(
                &scope,
                &history(EquityRange::preset(PortfolioRange::Week), &[100]),
                Utc::now(),
            )
            .unwrap();
        assert_eq!(cache.stats().unwrap().0, 2);
        assert_eq!(cache.clear().unwrap(), 2);
        assert_eq!(cache.stats().unwrap().0, 0);
    }

    #[cfg(unix)]
    #[test]
    fn cache_file_is_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let cache = EquityCache::new_at(dir.path());
        let scope = EquityScope::new(false, "account-a");
        cache
            .save(
                &scope,
                &history(EquityRange::preset(PortfolioRange::Day), &[100]),
                Utc::now(),
            )
            .unwrap();
        let file = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .find(|entry| entry.path().extension().and_then(|value| value.to_str()) == Some("json"))
            .unwrap();
        let mode = file.metadata().unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}
