//! Reader for Mohawk resource archives, the container format of the game's `.dat` files.
//!
//! An archive holds resources grouped by a four-byte type [`Tag`]. Each resource has a
//! 16-bit ID, unique within its type, and may have a name. [`Archive::open`] reads and
//! validates the directory; resource bytes are read on demand. The layout is described
//! in `docs/formats/mohawk.md`. Decoding resource contents is not part of this module;
//! [`Archive::summarize`] gives per-type statistics and the first bytes of resources,
//! to help tell their formats apart.

mod archive;
mod error;
mod summary;
mod tag;

pub use archive::{Archive, HEADER_LEN, Resource};
pub use error::{Error, Result};
pub use summary::{MAX_PREFIXES, PREFIX_LEN, PrefixCount, SAMPLE_LEN, TypeSummary};
pub use tag::Tag;
