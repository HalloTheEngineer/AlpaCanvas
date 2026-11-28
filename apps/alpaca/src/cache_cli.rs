//! CLI access to the historical bar cache.

use alpa_client::{BarsCache, Error};
use serde_json::json;

#[derive(Clone, Copy, clap::Subcommand)]
pub enum CacheAction {
    /// Print the cache directory
    Path,
    /// Show file count and size
    Stats,
    /// Remove all cached bars
    Clear,
    /// Remove the oldest files until under the cache limits
    Prune,
}

pub fn run(action: CacheAction, as_json: bool) -> Result<(), Error> {
    let cache = BarsCache::discover();
    match action {
        CacheAction::Path => {
            let root = cache
                .root()
                .ok_or_else(|| Error::Config("cache directory is unavailable".into()))?;
            if as_json {
                println!("{}", json!({ "path": root }));
            } else {
                println!("{}", root.display());
            }
        }
        CacheAction::Stats => {
            let (files, bytes) = cache
                .stats()
                .map_err(|error| Error::Config(format!("reading cache: {error}")))?;
            if as_json {
                println!("{}", json!({ "files": files, "bytes": bytes }));
            } else {
                println!("{files} files · {}", human_size(bytes));
            }
        }
        CacheAction::Clear => {
            let removed = cache
                .clear()
                .map_err(|error| Error::Config(format!("clearing cache: {error}")))?;
            if as_json {
                println!("{}", json!({ "removed": removed }));
            } else {
                println!("removed {removed} cached files");
            }
        }
        CacheAction::Prune => {
            cache.prune();
            let (files, bytes) = cache
                .stats()
                .map_err(|error| Error::Config(format!("reading cache: {error}")))?;
            if as_json {
                println!("{}", json!({ "files": files, "bytes": bytes }));
            } else {
                println!("{files} files · {}", human_size(bytes));
            }
        }
    }
    Ok(())
}

fn human_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1_048_576 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / 1_048_576.0)
    }
}
