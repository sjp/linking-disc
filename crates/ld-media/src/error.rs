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
        /// The file being processed.
        path: PathBuf,
        /// The underlying error.
        source: io::Error,
    },

    /// The tool ran but failed.
    #[error("{tool} failed on {path} ({status}): {stderr}")]
    Failed {
        /// The tool's name.
        tool: String,
        /// The file being processed.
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

    /// A file could not be read or written.
    #[error("{path}: {source}")]
    Io {
        /// The file.
        path: PathBuf,
        /// The underlying error.
        source: io::Error,
    },

    /// The work cache failed.
    #[error(transparent)]
    Cache(#[from] ld_cache::Error),

    /// A picture has no pixels.
    #[error(transparent)]
    EmptySource(#[from] crate::EmptySource),

    /// An encoded still does not fit the decoder's buffer.
    #[error("the encoded still is {bytes} bytes, more than the {limit}-byte VBV buffer")]
    StillTooLarge {
        /// Its size.
        bytes: u64,
        /// The VBV buffer size in bytes.
        limit: u64,
    },

    /// A movie decoded to a different number of pictures than `ffprobe` timed.
    #[error("{path}: {decoded} pictures decoded but {timed} timed")]
    FrameCount {
        /// The movie.
        path: PathBuf,
        /// How many pictures `ffmpeg` decoded.
        decoded: usize,
        /// How many pictures `ffprobe` gave timestamps for.
        timed: usize,
    },

    /// ffmpeg's silence is not one AC-3 frame of the expected size, or two.
    #[error(
        "{path}: {bytes} bytes, not one or two AC-3 frames of {} bytes",
        crate::SILENCE_BYTES
    )]
    NotOneAc3Frame {
        /// The encoded file.
        path: PathBuf,
        /// Its size.
        bytes: usize,
    },

    /// ffmpeg's sound is not whole AC-3 frames of the expected size.
    #[error(
        "{path}: {bytes} bytes, not whole AC-3 frames of {} bytes",
        crate::AC3_FRAME_BYTES
    )]
    NotAc3Frames {
        /// The encoded file.
        path: PathBuf,
        /// Its size.
        bytes: usize,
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
