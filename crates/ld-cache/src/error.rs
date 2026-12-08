use std::io;
use std::path::PathBuf;

use thiserror::Error;

/// Errors from the work cache.
#[derive(Debug, Error)]
pub enum Error {
    /// A file system operation failed.
    #[error("{path}: {source}")]
    Io {
        /// The file or directory involved.
        path: PathBuf,
        /// The underlying error.
        source: io::Error,
    },

    /// The stage name cannot be used as a directory name.
    #[error("invalid stage name {0:?}: use lower-case ASCII letters, digits, '-' and '_'")]
    InvalidStage(String),

    /// A stage wrote something other than regular files and directories, or a file
    /// whose name is not UTF-8.
    #[error("unsupported output {path}: {reason}")]
    UnsupportedOutput {
        /// The offending output.
        path: PathBuf,
        /// What is wrong with it.
        reason: &'static str,
    },

    /// Details were recorded for an output file that the stage did not write, or under
    /// a name the manifest uses itself.
    #[error("cannot describe output {path:?}: {reason}")]
    InvalidFileDetail {
        /// The output file, relative to the files directory.
        path: String,
        /// What is wrong.
        reason: String,
    },
}

/// Result type of this crate.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Adds the path to an I/O error.
pub(crate) trait IoContext<T> {
    fn at(self, path: impl Into<PathBuf>) -> Result<T>;
}

impl<T> IoContext<T> for io::Result<T> {
    fn at(self, path: impl Into<PathBuf>) -> Result<T> {
        self.map_err(|source| Error::Io {
            path: path.into(),
            source,
        })
    }
}
