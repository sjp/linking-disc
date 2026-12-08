use std::io;
use std::path::PathBuf;

use thiserror::Error;

/// Errors from reading a source image.
#[derive(Debug, Error)]
pub enum Error {
    /// The underlying reader failed.
    #[error("cannot read the image: {0}")]
    Io(#[from] io::Error),

    /// The image does not follow ISO 9660 (or Joliet) where this reader relies on it.
    #[error("malformed image (block {lba}): {reason}")]
    Malformed {
        /// The logical block where the problem was found.
        lba: u32,
        /// What is wrong.
        reason: String,
    },

    /// The image uses an ISO 9660 feature this reader does not support.
    #[error("unsupported in {path:?}: {feature}")]
    Unsupported {
        /// The entry that uses the feature (the directory, for directory records).
        path: String,
        /// The feature.
        feature: &'static str,
    },

    /// No entry matches the path.
    #[error("no such entry: {0:?}")]
    NotFound(String),

    /// More than one entry matches the path when case is ignored.
    #[error("{path:?} matches more than one entry: {matches:?}")]
    Ambiguous {
        /// The path that was looked up.
        path: String,
        /// Every matching path, sorted.
        matches: Vec<String>,
    },

    /// The path names a directory where a file is needed.
    #[error("not a file: {0:?}")]
    NotAFile(String),

    /// A file could not be copied out of the image.
    #[error("cannot extract to {path}: {source}")]
    Extract {
        /// The file being written.
        path: PathBuf,
        /// The underlying error.
        source: io::Error,
    },
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Shorthand for [`Error::Malformed`].
pub(crate) fn malformed(lba: u32, reason: impl Into<String>) -> Error {
    Error::Malformed {
        lba,
        reason: reason.into(),
    }
}
