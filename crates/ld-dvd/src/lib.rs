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
//! ([`DiscMedia`]) and produces a `VIDEO_TS` directory. [`NativeBackend`] writes it
//! natively, as below; [`DvdauthorBackend`] with the pinned `ffmpeg`, `spumux` and
//! `dvdauthor`.
//!
//! [`ifo`] writes the IFO and BUP files natively, from a layout of program chains and
//! cell addresses, for menus beyond what dvdauthor can address. [`native_layout`] lays
//! a compiled disc out for it and gives the command of every button. [`MuxedVob`] muxes
//! a menu's still, its AC-3 frame of silence and its highlight subpicture into a VOB
//! natively, with the NAV pack that holds its buttons, and [`MuxedVob::mux_motion`] a
//! clip, its sound and the buttons into a VOB of many VOBUs; [`author_native`] writes a
//! whole `VIDEO_TS` of still menus with both.
//!
//! [`video_ts_bytes`] reads a `VIDEO_TS` back and counts its bytes by menu and kind of
//! pack, for the build's size report.

mod backend;
mod bytes;
mod error;
pub mod ifo;
mod menu;
mod native;
mod native_video_ts;
mod vob;
mod xml;

pub use backend::{
    Backend, ClipMedia, DVDAUTHOR_XML, DiscMedia, DvdauthorBackend, DvdauthorTools, NATIVE_STAGE,
    NativeBackend, STAGE as DVDAUTHOR_STAGE, VIDEO_TS, VideoTs, menu_overlay,
};
pub use bytes::{PackBytes, PackKind, VideoTsBytes, video_ts_bytes, video_ts_size};
pub use error::{Error, Result};
pub use menu::{
    MENU_VOB, MenuVob, OVERLAY_FILES, SPUMUX_ARGS, SPUMUX_XML, STAGE as MENU_STAGE, STILL_VOB,
    menu_run, menu_vob, mux_args,
};
pub use native::{
    DISPATCH_ENTRY, NativeError, NativeProgram, NativeVob, NativeVobs, menu_number, native_layout,
};
pub use native_video_ts::{VobAt, author_native, write_native};
pub use vob::{MAX_BUTTONS, MotionStreams, MuxError, MuxedVob, NavPack, STILL_PTS, VobStreams};
pub use xml::{Unsupported, dvdauthor_xml, menu_vob_file, title_vob_file};
