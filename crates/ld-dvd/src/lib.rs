//! Authors a compiled disc as a DVD-Video `VIDEO_TS` directory.
//!
//! Everything specific to the authoring tool stays in this crate, so that the tool can
//! be replaced without touching the stages above it.
//!
//! [`dvdauthor_xml`] writes the dvdauthor control file of a
//! [`CompiledDisc`](ld_compile::CompiledDisc).

mod xml;

pub use xml::{Unsupported, dvdauthor_xml, menu_vob, title_vob};
