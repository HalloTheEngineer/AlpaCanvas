//! Why a desktop file could not be written.
//!
//! Every persisted file under the config directory fails the same three ways:
//! the directory cannot be prepared, the contents cannot be encoded, or the
//! write itself fails. One error type says which, so callers can log it and a
//! test can match on the reason instead of a string.

use std::path::Path;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("could not prepare the settings directory: {error}")]
    Directory { error: String },
    #[error("could not encode {name}: {error}")]
    Encode { name: &'static str, error: String },
    #[error("could not write {path}: {error}")]
    Write { path: String, error: String },
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub(crate) fn directory(error: impl std::fmt::Display) -> Self {
        Self::Directory {
            error: error.to_string(),
        }
    }

    pub(crate) fn encode(name: &'static str, error: impl std::fmt::Display) -> Self {
        Self::Encode {
            name,
            error: error.to_string(),
        }
    }

    pub(crate) fn write(path: &Path, error: impl std::fmt::Display) -> Self {
        Self::Write {
            path: path.display().to_string(),
            error: error.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_write_failure_names_the_file_and_the_reason() {
        let error = Error::write(Path::new("/tmp/alpa/ui.toml"), "permission denied");
        assert_eq!(
            error.to_string(),
            "could not write /tmp/alpa/ui.toml: permission denied"
        );
    }

    #[test]
    fn an_encode_failure_names_what_was_being_written() {
        let error = Error::encode("alerts", "unexpected end of input");
        assert_eq!(
            error.to_string(),
            "could not encode alerts: unexpected end of input"
        );
    }
}
