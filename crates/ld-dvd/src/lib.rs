//! Authors a compiled disc as a DVD-Video `VIDEO_TS` directory.
//!
//! Everything specific to the authoring tool stays in this crate, so that the tool can
//! be replaced without touching the stages above it.
//!
//! [`dvdauthor_xml`] writes the dvdauthor control file of a
//! [`CompiledDisc`](ld_compile::CompiledDisc). [`menu_vob`] muxes the still and the
//! highlight overlay of one menu into a menu VOB with `ffmpeg` and `spumux`, through
//! the work cache.

mod error;
mod menu;
mod xml;

pub use error::{Error, Result};
pub use menu::{
    MENU_VOB, MenuVob, OVERLAY_FILES, SPUMUX_ARGS, SPUMUX_XML, STAGE as MENU_STAGE, STILL_VOB,
    menu_run, menu_vob, mux_args,
};
pub use xml::{Unsupported, dvdauthor_xml, menu_vob_file, title_vob_file};
