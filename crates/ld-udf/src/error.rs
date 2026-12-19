use std::io;
use std::path::PathBuf;

use thiserror::Error;

/// Why a disc image could not be written.
#[derive(Debug, Error)]
pub enum Error {
    /// The epoch cannot be written as an ISO 9660 date, or would make genisoimage use
    /// the current time.
    #[error(
        "the epoch {0} is outside the dates a disc image can hold (1 to {max})",
        max = crate::MAX_EPOCH
    )]
    EpochOutOfRange(u64),

    /// The `VIDEO_TS` directory holds something other than files.
    #[error("{0}: not a file; VIDEO_TS may only hold files")]
    NotAFile(PathBuf),

    /// The `VIDEO_TS` directory has no `VIDEO_TS.IFO`.
    #[error("{0}: no VIDEO_TS.IFO")]
    NoVideoManager(PathBuf),

    /// The `VIDEO_TS` directory is not laid out as its IFOs say, or holds a file that
    /// is not part of DVD-Video.
    #[error("{path}: {reason}")]
    VideoTs {
        /// The directory.
        path: PathBuf,
        /// What is wrong.
        reason: String,
    },

    /// A file is too large for a disc image to hold in one extent.
    #[error(
        "{path}: {size} bytes, more than a disc image file can hold ({max})",
        max = crate::MAX_FILE_SIZE
    )]
    FileTooLarge {
        /// The file.
        path: PathBuf,
        /// Its length in bytes.
        size: u64,
    },

    /// A tool could not be started.
    #[error("{tool} could not be started in {dir}: {source}")]
    Spawn {
        /// The tool's name.
        tool: String,
        /// The directory it was to run in.
        dir: PathBuf,
        /// The underlying error.
        source: io::Error,
    },

    /// A tool ran but failed.
    #[error("{tool} failed in {dir} ({status}): {stderr}")]
    Failed {
        /// The tool's name.
        tool: String,
        /// The directory it ran in.
        dir: PathBuf,
        /// How it exited.
        status: String,
        /// The end of what it printed on standard error.
        stderr: String,
    },

    /// The image genisoimage wrote is not laid out as expected, so the fields that
    /// need fixing cannot be found safely.
    #[error("{path}: unexpected image layout: {reason}")]
    Layout {
        /// The image.
        path: PathBuf,
        /// What was not as expected.
        reason: String,
    },

    /// The ISO 9660 tree of the image could not be read.
    #[error("{path}: {source}")]
    Iso {
        /// The image.
        path: PathBuf,
        /// The underlying error.
        source: ld_source::Error,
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
}

/// The result type of this crate.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Attaches the path to an I/O error.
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
