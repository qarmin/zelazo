//! A tape kept next to the tests, like a golden screenshot: the animation of a screen is pinned as numbers, so a
//! later run that moves a node differently fails with sentences instead of a picture.

use std::path::{Path, PathBuf};

use crate::tape::Tape;
use crate::tape_diff::Tolerance;

/// What [`Tape::check_stored`] does with the stored tape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoredTapeMode {
    Compare,
    /// Writes the new tape over the stored one: `UPDATE_GOLDEN` is set.
    Write,
}

impl StoredTapeMode {
    pub fn from_env() -> Self {
        if std::env::var_os("UPDATE_GOLDEN").is_some() {
            Self::Write
        } else {
            Self::Compare
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoredTape {
    Matches,
    Written,
}

#[derive(Debug, thiserror::Error)]
pub enum StoredTapeError {
    #[error("{path}: no stored tape; run with UPDATE_GOLDEN=1 to write it")]
    Missing { path: PathBuf },
    #[error("{path}: {reason}")]
    Unreadable { path: PathBuf, reason: String },
    #[error(
        "{path}: the animation changed:\n{}\nrun with UPDATE_GOLDEN=1 only for a deliberate change",
        lines.iter().map(|line| format!("- {line}")).collect::<Vec<_>>().join("\n")
    )]
    Differs { path: PathBuf, lines: Vec<String> },
}

impl Tape {
    /// Compares the tape with the one stored at `path` (written instead when `UPDATE_GOLDEN` is set).
    pub fn check_stored(&self, path: &Path, tolerance: Tolerance) -> Result<StoredTape, StoredTapeError> {
        self.check_stored_as(path, tolerance, StoredTapeMode::from_env())
    }

    pub fn check_stored_as(
        &self,
        path: &Path,
        tolerance: Tolerance,
        mode: StoredTapeMode,
    ) -> Result<StoredTape, StoredTapeError> {
        let unreadable = |reason: String| StoredTapeError::Unreadable {
            path: path.to_owned(),
            reason,
        };
        if mode == StoredTapeMode::Write {
            let mut json = serde_json::to_string_pretty(self).map_err(|error| unreadable(error.to_string()))?;
            json.push('\n');
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|error| unreadable(error.to_string()))?;
            }
            std::fs::write(path, json).map_err(|error| unreadable(error.to_string()))?;
            return Ok(StoredTape::Written);
        }
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Err(StoredTapeError::Missing { path: path.to_owned() });
            }
            Err(error) => return Err(unreadable(error.to_string())),
        };
        let stored: Self = serde_json::from_str(&text).map_err(|error| unreadable(error.to_string()))?;
        let diff = stored.compare(self, tolerance);
        if diff.is_empty() {
            Ok(StoredTape::Matches)
        } else {
            Err(StoredTapeError::Differs {
                path: path.to_owned(),
                lines: diff.lines(),
            })
        }
    }
}
