//! Local cache files for guest responses.
//!
//! One small JSON body per request, written atomically. Retention is bounded
//! so an opted-in guest source cannot grow without limit on disk, and nothing
//! here leaves the machine.

use chrono::{DateTime, Utc};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, SystemTime},
};

/// The guest cache is a convenience, not an archive.
const MAX_FILES: usize = 512;
const MAX_AGE: Duration = Duration::from_secs(14 * 24 * 60 * 60);
/// A full scan is cheap but not free; one every this many writes is enough.
const PRUNE_EVERY: u64 = 32;

static WRITES: AtomicU64 = AtomicU64::new(0);

/// A response body together with when it was actually fetched from Webull.
pub(crate) struct Fetched {
    pub(crate) body: Vec<u8>,
    pub(crate) fetched_at: DateTime<Utc>,
}

pub(crate) fn fresh(path: &Path, ttl: Duration) -> Option<Fetched> {
    read(path, ttl).ok()
}

/// Read the timestamp and body through the same file descriptor. A concurrent
/// rename may replace the path, but it cannot mix a new body with an old time.
pub(crate) fn read(path: &Path, max_age: Duration) -> io::Result<Fetched> {
    let mut file = File::open(path)?;
    let modified = file.metadata()?.modified()?;
    if !modified.elapsed().is_ok_and(|age| age <= max_age) {
        return Err(io::Error::other("expired Webull cache entry"));
    }
    let mut body = Vec::new();
    file.read_to_end(&mut body)?;
    Ok(Fetched {
        body,
        fetched_at: modified.into(),
    })
}

pub(crate) fn stale(path: &Path) -> io::Result<Fetched> {
    read(path, MAX_AGE)
}

pub(crate) fn save(directory: &Path, name: &str, body: &[u8]) -> io::Result<()> {
    fs::create_dir_all(directory)?;
    // An exclusive temporary file protects writes from other app and CLI
    // processes too. Persist only after the complete body has been written.
    let mut temporary = tempfile::NamedTempFile::new_in(directory)?;
    temporary.write_all(body)?;
    temporary.persist(directory.join(name))?;
    let writes = WRITES.fetch_add(1, Ordering::Relaxed);
    if writes.is_multiple_of(PRUNE_EVERY) {
        prune(directory, MAX_FILES, MAX_AGE);
    }
    Ok(())
}

/// Keep the directory bounded: drop bodies past their age, then the oldest
/// files beyond the count limit.
fn prune(directory: &Path, max_files: usize, max_age: Duration) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    let now = SystemTime::now();
    let mut files: Vec<(SystemTime, PathBuf)> = entries
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| {
            let path = entry.path();
            // Never prune another writer's temporary file.
            if path.extension()?.to_str()? != "json" || !entry.file_type().ok()?.is_file() {
                return None;
            }
            let at = entry.metadata().ok()?.modified().ok()?;
            Some((at, path))
        })
        .collect();
    files.sort_by_key(|(at, _)| *at);
    let excess = files.len().saturating_sub(max_files);
    for (index, (at, path)) in files.into_iter().enumerate() {
        if index < excess || now.duration_since(at).is_ok_and(|age| age > max_age) {
            let _ = fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{prune, save};
    use std::time::Duration;

    #[test]
    fn concurrent_writes_of_one_cache_entry_all_succeed() {
        let directory = tempfile::tempdir().expect("temp dir");
        let bodies: Vec<Vec<u8>> = (0..8u8).map(|index| vec![index; 1024]).collect();
        let handles: Vec<_> = bodies
            .iter()
            .cloned()
            .map(|body| {
                let directory = directory.path().to_path_buf();
                std::thread::spawn(move || save(&directory, "quotes.json", &body))
            })
            .collect();
        for handle in handles {
            handle
                .join()
                .expect("writer thread")
                .expect("a concurrent cache write");
        }
        // One of the bodies won whole; a torn file would be a mix or a short
        // read, and a shared temporary name made the losing writers fail.
        let stored = std::fs::read(directory.path().join("quotes.json")).expect("cache file");
        assert!(bodies.contains(&stored), "unexpected body {}", stored.len());
        assert_eq!(
            std::fs::read_dir(directory.path())
                .expect("entries")
                .count(),
            1
        );
    }

    #[test]
    fn pruning_keeps_the_newest_entries_within_the_limits() {
        let directory = tempfile::tempdir().expect("temp dir");
        for index in 0..6u8 {
            save(directory.path(), &format!("entry-{index}.json"), b"{}").expect("write");
        }
        // Everything is fresh, so only the count limit applies.
        prune(directory.path(), 2, Duration::from_secs(3600));
        let mut left: Vec<String> = std::fs::read_dir(directory.path())
            .expect("entries")
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(left, ["entry-4.json", "entry-5.json"]);
        // An older bound is not, so the files go.
        prune(directory.path(), 2, Duration::from_secs(0));
        assert_eq!(
            std::fs::read_dir(directory.path())
                .expect("entries")
                .count(),
            0
        );
    }
}
