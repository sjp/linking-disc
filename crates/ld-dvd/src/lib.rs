//! Authors a compiled disc as a DVD-Video `VIDEO_TS` directory.
//!
//! Everything specific to the authoring tool stays in this crate, so that the tool can
//! be replaced without touching the stages above it.
//!
//! [`dvdauthor_xml`] writes the dvdauthor control file of a
//! [`CompiledDisc`](ld_compile::CompiledDisc). [`menu_vob`] muxes the still and the
//! highlight overlay of one menu into a menu VOB with `ffmpeg` and `spumux`, through
//! the work cache.
//!
//! [`Backend`] is what the build uses: it takes a compiled disc and its media
//! ([`DiscMedia`]) and produces a `VIDEO_TS` directory. [`DvdauthorBackend`] is the one
//! implementation, with the pinned `ffmpeg`, `spumux` and `dvdauthor`.
//!
//! [`ifo`] writes the IFO and BUP files natively, from a layout of program chains and
//! cell addresses, for menus beyond what dvdauthor can address.

mod backend;
mod error;
pub mod ifo;
mod menu;
mod xml;

pub use backend::{
    Backend, DVDAUTHOR_XML, DiscMedia, DvdauthorBackend, DvdauthorTools, STAGE as DVDAUTHOR_STAGE,
    VIDEO_TS, VideoTs,
};
pub use error::{Error, Result};
pub use menu::{
    MENU_VOB, MenuVob, OVERLAY_FILES, SPUMUX_ARGS, SPUMUX_XML, STAGE as MENU_STAGE, STILL_VOB,
    menu_run, menu_vob, mux_args,
};
pub use xml::{Unsupported, dvdauthor_xml, menu_vob_file, title_vob_file};
