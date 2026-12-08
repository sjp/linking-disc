use std::io;
use std::path::PathBuf;

use thiserror::Error;

/// Errors from running the media tools.
#[derive(Debug, Error)]
pub enum Error {
    /// The tool could not be started.
    #[error("{tool} ({path}): {source}")]
    Spawn {
        /// The tool's name.
        tool: String,
        /// The movie being processed.
        path: PathBuf,
        /// The underlying error.
        source: io::Error,
    },

    /// The tool ran but failed.
    #[error("{tool} failed on {path} ({status}): {stderr}")]
    Failed {
        /// The tool's name.
        tool: String,
        /// The movie being processed.
        path: PathBuf,
        /// How it exited.
        status: String,
        /// What it printed on standard error, trimmed.
        stderr: String,
    },

    /// `ffprobe` printed something that is not a description of a movie.
    #[error("unexpected ffprobe output for {path}: {source}")]
    Parse {
        /// The movie being probed.
        path: PathBuf,
        /// What is wrong with the output.
        source: ParseError,
    },
}

/// What is wrong with the JSON printed by `ffprobe`.
#[derive(Debug, Error)]
pub enum ParseError {
    /// The text is not JSON of the expected shape.
    #[error("{0}")]
    Json(#[from] serde_json::Error),

    /// A field that every description must have is absent.
    #[error("missing {0}")]
    Missing(&'static str),

    /// A field holds a value that cannot be read.
    #[error("{field} {value:?}: {reason}")]
    Field {
        /// The field, e.g. `streams[0].r_frame_rate`.
        field: String,
        /// Its value.
        value: String,
        /// Why it cannot be read.
        reason: &'static str,
    },
}

/// The result type of this crate.
pub type Result<T, E = Error> = std::result::Result<T, E>;
