//! Reader for Mohawk resource archives, the container format of the game's `.dat` files.
//!
//! An archive holds resources grouped by a four-byte type [`Tag`]. Each resource has a
//! 16-bit ID, unique within its type, and may have a name. [`Archive::open`] reads and
//! validates the directory; resource bytes are read on demand. The layout is described
//! in `docs/formats/mohawk.md`. [`Archive::summarize`] gives per-type statistics and
//! the first bytes of resources, to help tell their formats apart.
//!
//! [`Card::parse`] parses card (`VIEW`) resources; [`HotspotList::parse`],
//! [`CursorList::parse`] and [`HotPoint::parse`] parse the hotspot lists (`RLST`), cursor
//! lists (`HINT`) and cursor hot points (`CLRC`) they refer to. [`Script::parse_init`]
//! and [`Script::parse_exit`] decode the card scripts (`INIT` and `EXIT`), and
//! [`Hotspot::action`] the scripts and switches inside hotspot records.
//!
//! [`decode_image`] decodes the image resources (`PICT` and `WDIB`) to RGB; the
//! [`lz`] module holds the decompressor of their compressed BMPs.

mod archive;
mod bmp;
mod card;
mod error;
mod hotspot;
pub mod lz;
mod pict;
mod picture;
mod script;
mod summary;
mod tag;

pub use archive::{Archive, HEADER_LEN, Resource};
pub use card::{Card, CardError, CardImage, CardResource, CardSound, SoundAction};
pub use error::{Error, Result};
pub use hotspot::{
    Cursor, CursorChoice, CursorHint, CursorList, HotPoint, Hotspot, HotspotError, HotspotList,
    Rect,
};
pub use picture::{ImageEncoding, ImageError, decode_image};
pub use script::{
    Action, CardChange, CardTarget, Opcode, Script, ScriptEntry, ScriptError, ScriptKind,
    Transition,
};
pub use summary::{MAX_PREFIXES, PREFIX_LEN, PrefixCount, SAMPLE_LEN, TypeSummary};
pub use tag::Tag;
