//! Local cache for the official Alpaca active-assets list.

use alpa_domain::Asset;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

const CACHE_VERSION: u32 = 2;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CachedAssets {
    pub assets: Vec<Asset>,
    pub fetched_at: DateTime<Utc>,
}

#[derive(Debug)]
pub struct AssetCache {
    root: Option<PathBuf>,
}

impl AssetCache {
    pub fn discover() -> Self {
        Self {
            root: dirs::cache_dir().map(|dir| dir.join("alpacanvas")),
        }
    }

    pub fn new_at(root: impl Into<PathBuf>) -> Self {
        Self {
            root: Some(root.into()),
        }
    }

    pub fn load(&self) -> Option<CachedAssets> {
        let root = self.root.as_ref()?;
        let raw = fs::read_to_string(root.join("assets.json")).ok()?;
        let file: AssetFile = serde_json::from_str(&raw).ok()?;
        if file.version != CACHE_VERSION || file.assets.is_empty() {
            return None;
        }
        Some(CachedAssets {
            assets: file.assets,
            fetched_at: file.fetched_at,
        })
    }

    pub fn save(&self, assets: &[Asset], fetched_at: DateTime<Utc>) -> io::Result<()> {
        let Some(root) = self.root.as_ref() else {
            return Ok(());
        };
        fs::create_dir_all(root)?;
        let file = AssetFile {
            version: CACHE_VERSION,
            assets: assets.to_vec(),
            fetched_at,
        };
        let body = serde_json::to_vec(&file).map_err(io::Error::other)?;
        write_atomic(&root.join("assets.json"), &body)
    }
}

#[derive(Serialize, Deserialize)]
struct AssetFile {
    version: u32,
    assets: Vec<Asset>,
    fetched_at: DateTime<Utc>,
}

fn write_atomic(path: &Path, body: &[u8]) -> io::Result<()> {
    let temporary = path.with_file_name("assets.json.tmp");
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

    fn asset(symbol: &str, name: &str) -> Asset {
        Asset {
            symbol: symbol.to_string(),
            name: name.to_string(),
            asset_class: "us_equity".to_string(),
            exchange: "NASDAQ".to_string(),
            status: "active".to_string(),
            tradable: true,
            fractionable: true,
        }
    }

    #[test]
    fn round_trips_assets() {
        let dir = tempfile::tempdir().unwrap();
        let cache = AssetCache::new_at(dir.path());
        let assets = vec![asset("AAPL", "Apple Inc.")];
        cache.save(&assets, Utc::now()).unwrap();
        let loaded = cache.load().unwrap();
        assert_eq!(loaded.assets, assets);
    }
}
