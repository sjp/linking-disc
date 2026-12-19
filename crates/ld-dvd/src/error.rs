use std::io;
use std::path::PathBuf;

use ld_compile::MenuRef;
use ld_ir::{ButtonId, ContentHash, SceneId};
use ld_media::OverlayError;
use thiserror::Error;

use crate::ifo::LayoutError;
use crate::{MuxError, NativeError, Unsupported, VobAt};

/// Why a disc could not be authored.
#[derive(Debug, Error)]
pub enum Error {
    /// The program uses something the backend cannot express.
    #[error("the program cannot be authored with dvdauthor: {0}")]
    Unsupported(#[from] Unsupported),

    /// No encoded still was given for a menu's still.
    #[error("{at}: no encoded still for {still}")]
    MissingStill {
        /// The menu.
        at: MenuRef,
        /// The content hash of the still it shows.
        still: ContentHash,
    },

    /// The program has no menu there.
    #[error("the program has no {0}")]
    NoMenu(MenuRef),

    /// A menu that should show a still has none.
    #[error("{0} has no still")]
    NoStill(MenuRef),

    /// A menu plays clips, which the dvdauthor backend does not author.
    #[error("{0} plays clips; the dvdauthor backend authors stills only")]
    Clips(MenuRef),

    /// A menu holds a sound under its still, which the dvdauthor backend does not
    /// author.
    #[error("{0} holds a sound; the dvdauthor backend authors stills only")]
    Sound(MenuRef),

    /// A sound a menu holds has no encoded media.
    #[error("{at}: sound {sound} has no encoded media")]
    MissingSound {
        /// The menu.
        at: MenuRef,
        /// The sound's hash.
        sound: ld_ir::ContentHash,
    },

    /// A clip the program plays has no encoded media.
    #[error("{at}: clip {clip} has no encoded media")]
    MissingClip {
        /// The menu.
        at: MenuRef,
        /// The clip's hash.
        clip: ld_ir::ContentHash,
    },

    /// No menu of a titleset has a still for its title to show.
    #[error("no menu of titleset {0} has a still")]
    NoStillInTitleset(u32),

    /// No hint was given for a button, so its highlight cannot be drawn.
    #[error("{at}: no hint for {button} of {scene}")]
    MissingHint {
        /// The menu.
        at: MenuRef,
        /// The scene of the menu.
        scene: SceneId,
        /// The IR button.
        button: ButtonId,
    },

    /// A menu's buttons cannot be drawn as an overlay.
    #[error("{at}: {source}")]
    Overlay {
        /// The menu.
        at: MenuRef,
        /// What is wrong with its buttons.
        source: OverlayError,
    },

    /// The program cannot be laid out for the native writer.
    #[error("the program cannot be authored natively: {0}")]
    Native(#[from] NativeError),

    /// A VOB cannot be muxed natively.
    #[error("{at}: {source}")]
    Mux {
        /// The VOB.
        at: VobAt,
        /// What is wrong.
        source: MuxError,
    },

    /// The native layout cannot be written as IFOs.
    #[error("the IFOs cannot be written: {0}")]
    Layout(#[from] LayoutError),

    /// IFOs written earlier cannot be read back.
    #[error("the IFOs cannot be read: {0}")]
    Ifo(#[from] crate::ifo::ReadError),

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

    /// A file could not be read or written.
    #[error("{path}: {source}")]
    Io {
        /// The file.
        path: PathBuf,
        /// The underlying error.
        source: io::Error,
    },

    /// A media stage failed.
    #[error(transparent)]
    Media(#[from] ld_media::Error),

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
