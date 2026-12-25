//! Best-effort on-disk cache for SEC responses.

use crate::error::{Error, Result};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

pub(crate) struct Cache {
    root: PathBuf,
}

impl Cache {
    pub fn at(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn read_fresh(&self, name: &str, ttl: Duration) -> Option<Vec<u8>> {
        let path = self.root.join(name);
        let modified = fs::metadata(&path).ok()?.modified().ok()?;
        let age = SystemTime::now().duration_since(modified).ok()?;
        (age < ttl).then(|| fs::read(&path).ok()).flatten()
    }

    pub fn read_stale(&self, name: &str) -> Option<Vec<u8>> {
        fs::read(self.root.join(name)).ok()
    }

    pub fn write(&self, name: &str, body: &[u8]) -> Result<()> {
        fs::create_dir_all(&self.root).map_err(|error| Error::Cache(error.to_string()))?;
        let path = self.root.join(name);
        let temporary = path.with_extension("tmp");
        fs::write(&temporary, body).map_err(|error| Error::Cache(error.to_string()))?;
        set_private(&temporary);
        fs::rename(&temporary, &path).map_err(|error| Error::Cache(error.to_string()))
    }
}

fn set_private(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_and_stale_reads_use_the_file_age() {
        let directory = tempfile::tempdir().unwrap();
        let cache = Cache::at(directory.path());
        cache.write("a.json", b"hello").unwrap();
        assert_eq!(
            cache.read_fresh("a.json", Duration::from_secs(60)).unwrap(),
            b"hello"
        );
        assert!(cache.read_fresh("a.json", Duration::ZERO).is_none());
        assert_eq!(cache.read_stale("a.json").unwrap(), b"hello");
    }
}
