//! Versioned on-disk cache for historical bars.
//!
//! Only market data is stored; credentials never touch this directory. The
//! cache is intentionally a best-effort optimization: failures are ignored and
//! the engine falls back to HTTP.

use crate::config::write_private;
use alpa_domain::{Adjustment, Bar, Feed, Market, Timeframe};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

const CACHE_VERSION: u32 = 2;
const MAX_FILES: usize = 256;
const MAX_BYTES: u64 = 50 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct BarKey {
    pub symbol: String,
    pub market: Market,
    pub timeframe: Timeframe,
    pub feed: Feed,
    pub adjustment: Adjustment,
}

impl BarKey {
    pub fn new(
        symbol: impl Into<String>,
        timeframe: Timeframe,
        feed: Feed,
        adjustment: Adjustment,
    ) -> Self {
        let symbol = symbol.into().trim().to_ascii_uppercase();
        let market = Market::from_symbol(&symbol);
        Self {
            symbol,
            market,
            timeframe,
            feed,
            adjustment,
        }
    }

    fn file_name(&self) -> String {
        let raw = format!(
            "{}-{}-{}-{}-{}",
            self.market.as_str(),
            sanitize(&self.symbol),
            self.timeframe.as_api(),
            self.feed.as_api(),
            self.adjustment.as_api()
        );
        format!("{raw}-{:016x}.json", fnv1a(raw.as_bytes()))
    }
}

#[derive(Debug, Clone)]
pub struct CachedBars {
    pub bars: Vec<Bar>,
    pub fetched_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct BarsCache {
    root: Option<PathBuf>,
}

impl BarsCache {
    pub fn discover() -> Self {
        Self {
            root: dirs::cache_dir().map(|dir| dir.join("alpacanvas").join("bars")),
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

    pub fn load(&self, key: &BarKey) -> Option<CachedBars> {
        let root = self.root.as_ref()?;
        let raw = fs::read_to_string(root.join(key.file_name())).ok()?;
        let file: CachedFile = serde_json::from_str(&raw).ok()?;
        if file.version != CACHE_VERSION
            || file.symbol != key.symbol
            || file.market != key.market.as_str()
            || file.timeframe != key.timeframe.as_api()
            || file.feed != key.feed.as_api()
            || file.adjustment != key.adjustment.as_api()
            || file.bars.is_empty()
        {
            return None;
        }
        Some(CachedBars {
            bars: file.bars,
            fetched_at: file.fetched_at,
        })
    }

    pub fn save(&self, key: &BarKey, bars: &[Bar], fetched_at: DateTime<Utc>) -> io::Result<()> {
        let Some(root) = self.root.as_ref() else {
            return Ok(());
        };
        let file = CachedFile {
            version: CACHE_VERSION,
            symbol: key.symbol.clone(),
            market: key.market.as_str().to_string(),
            timeframe: key.timeframe.as_api().to_string(),
            feed: key.feed.as_api().to_string(),
            adjustment: key.adjustment.as_api().to_string(),
            fetched_at,
            bars: bars.to_vec(),
        };
        let body = serde_json::to_vec(&file)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        let path = root.join(key.file_name());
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
    symbol: String,
    market: String,
    timeframe: String,
    feed: String,
    adjustment: String,
    fetched_at: DateTime<Utc>,
    bars: Vec<Bar>,
}

fn sanitize(value: &str) -> String {
    let mut output = value
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '_') {
                character
            } else {
                '_'
            }
        })
        .collect::<String>();
    if output.is_empty() {
        output.push_str("symbol");
    }
    output.truncate(48);
    output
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
    use chrono::TimeZone;
    use rust_decimal::Decimal;

    fn key(symbol: &str) -> BarKey {
        BarKey::new(symbol, Timeframe::Day1, Feed::Iex, Adjustment::All)
    }

    fn bar(day: u32, close: i64) -> Bar {
        Bar {
            time: Utc
                .with_ymd_and_hms(2026, 11, day, 4, 0, 0)
                .single()
                .expect("valid test date"),
            open: Decimal::from(close),
            high: Decimal::from(close),
            low: Decimal::from(close),
            close: Decimal::from(close),
            volume: 1,
            trade_count: None,
            vwap: None,
        }
    }

    #[test]
    fn round_trips_bars_and_timestamp() {
        let dir = tempfile::tempdir().unwrap();
        let cache = BarsCache::new_at(dir.path());
        let key = key("SPY");
        let fetched_at = Utc.with_ymd_and_hms(2026, 11, 28, 12, 0, 0).unwrap();
        cache
            .save(&key, &[bar(26, 100), bar(27, 101)], fetched_at)
            .unwrap();

        let loaded = cache.load(&key).expect("cached bars");
        assert_eq!(loaded.bars.len(), 2);
        assert_eq!(loaded.bars[1].close, Decimal::from(101));
        assert_eq!(loaded.fetched_at, fetched_at);
    }

    #[test]
    fn rejects_a_different_key() {
        let dir = tempfile::tempdir().unwrap();
        let cache = BarsCache::new_at(dir.path());
        cache
            .save(&key("SPY"), &[bar(27, 100)], Utc::now())
            .unwrap();
        assert!(cache.load(&key("QQQ")).is_none());
    }

    #[test]
    fn clears_cached_files() {
        let dir = tempfile::tempdir().unwrap();
        let cache = BarsCache::new_at(dir.path());
        cache
            .save(&key("SPY"), &[bar(27, 100)], Utc::now())
            .unwrap();
        cache
            .save(&key("QQQ"), &[bar(27, 200)], Utc::now())
            .unwrap();
        assert_eq!(cache.stats().unwrap().0, 2);
        assert_eq!(cache.clear().unwrap(), 2);
        assert_eq!(cache.stats().unwrap().0, 0);
    }

    #[test]
    fn file_names_are_path_safe() {
        let key = BarKey::new("BTC/USD", Timeframe::Min5, Feed::Iex, Adjustment::All);
        let name = key.file_name();
        assert!(!name.contains('/'));
        assert!(name.starts_with("crypto-"));
        assert!(name.ends_with(".json"));

        let equity = BarKey::new("SPY", Timeframe::Min5, Feed::Iex, Adjustment::All);
        assert!(equity.file_name().starts_with("equity-"));
        assert_ne!(equity.file_name(), name);
    }
}
