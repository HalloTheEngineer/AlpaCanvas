//! Atomic local cache files shared by the data providers.
//!
//! Every provider keeps small response bodies on disk. They all need the same
//! two properties: a reader never sees a half-written entry, and two writers of
//! the same entry never trip over each other. A temporary file that is unique
//! to the write, renamed into place, gives both.

use std::fs;
use std::io::{self, Write};
use std::path::Path;

/// Write `body` to `directory/name` atomically.
pub fn atomic_write(directory: &Path, name: &str, body: &[u8]) -> io::Result<()> {
    atomic_write_path(&directory.join(name), body)
}

/// The same guarantee for a caller that already holds the full path.
pub fn atomic_write_path(path: &Path, body: &[u8]) -> io::Result<()> {
    let Some(directory) = path.parent() else {
        return Err(io::Error::other("cache path has no directory"));
    };
    fs::create_dir_all(directory)?;
    // An exclusive temporary file, so the name cannot collide with another
    // writer in this process or another one. Persist only after the whole body
    // is written: a failed write leaves the previous entry untouched.
    let mut temporary = tempfile::NamedTempFile::new_in(directory)?;
    temporary.write_all(body)?;
    temporary
        .persist(path)
        .map(|_| ())
        .map_err(|error| error.error)
}

#[cfg(test)]
mod tests {
    use super::atomic_write;

    #[test]
    fn concurrent_writes_of_one_entry_all_succeed() {
        let directory = tempfile::tempdir().expect("temp dir");
        let bodies: Vec<Vec<u8>> = (0..8u8).map(|index| vec![index; 4096]).collect();
        let handles: Vec<_> = bodies
            .iter()
            .cloned()
            .map(|body| {
                let directory = directory.path().to_path_buf();
                std::thread::spawn(move || atomic_write(&directory, "entry.json", &body))
            })
            .collect();
        for handle in handles {
            handle
                .join()
                .expect("writer thread")
                .expect("a concurrent write");
        }
        // One body won whole. A shared temporary file used to make the slower
        // writers rename something the faster one had already moved away.
        let stored = std::fs::read(directory.path().join("entry.json")).expect("entry");
        assert!(bodies.contains(&stored), "unexpected body {}", stored.len());
        assert_eq!(
            std::fs::read_dir(directory.path())
                .expect("entries")
                .count(),
            1
        );
    }

    #[test]
    fn a_failed_write_keeps_the_previous_entry() {
        let directory = tempfile::tempdir().expect("temp dir");
        atomic_write(directory.path(), "entry.json", b"first").expect("first write");
        // A directory cannot be replaced by a file, so this rename fails.
        let blocked = directory.path().join("entry.json");
        std::fs::remove_file(&blocked).expect("remove");
        std::fs::create_dir(&blocked).expect("dir");
        assert!(atomic_write(directory.path(), "entry.json", b"second").is_err());
        assert!(blocked.is_dir());
    }
}
