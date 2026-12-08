use std::io;

use thiserror::Error;

use crate::Tag;

/// Errors from opening or reading a Mohawk archive.
#[derive(Debug, Error)]
pub enum Error {
    /// The underlying reader failed.
    #[error("cannot read the archive: {0}")]
    Io(#[from] io::Error),

    /// A header does not start with the expected signature.
    #[error("bad magic at offset {offset}: expected {expected:?}, found {found:?}")]
    BadMagic {
        /// Byte offset of the signature.
        offset: u64,
        /// The signature that should be there.
        expected: Tag,
        /// The bytes that are there.
        found: Tag,
    },

    /// The `RSRC` header has a version this reader does not know.
    #[error("unsupported RSRC version {0:#06x}")]
    UnsupportedVersion(u16),

    /// The archive is shorter than its headers or tables say.
    #[error(
        "truncated archive: {what} needs {needed} bytes at offset {offset}, but the archive ends at {len}"
    )]
    Truncated {
        /// The structure that does not fit.
        what: &'static str,
        /// Where it starts.
        offset: u64,
        /// How many bytes it needs.
        needed: u64,
        /// The length of the archive.
        len: u64,
    },

    /// A header field or table entry points outside the region it must stay in.
    #[error("{what} out of range: {reason}")]
    OutOfRange {
        /// The field or entry.
        what: String,
        /// Why it is out of range.
        reason: String,
    },

    /// Two file table entries share bytes.
    #[error("file table entries {first} and {second} overlap")]
    Overlap {
        /// The 1-based file table index of the entry that starts first.
        first: u16,
        /// The 1-based file table index of the entry that starts inside it.
        second: u16,
    },

    /// A resource type appears twice in the type table.
    #[error("duplicate resource type {0}")]
    DuplicateType(Tag),

    /// A resource ID appears twice in one type's resource table.
    #[error("duplicate resource {tag} {id}")]
    DuplicateId {
        /// The resource type.
        tag: Tag,
        /// The repeated ID.
        id: u16,
    },

    /// A resource name is not ASCII.
    #[error("resource name of {tag} at name list offset {offset} is not ASCII")]
    BadName {
        /// The resource type.
        tag: Tag,
        /// Offset of the name in the name list.
        offset: u16,
    },

    /// No resource of the type has the ID.
    #[error("no resource {tag} {id}")]
    NoSuchId {
        /// The resource type.
        tag: Tag,
        /// The ID that was looked up.
        id: u16,
    },

    /// No resource of the type has the name.
    #[error("no resource {tag} named {name:?}")]
    NoSuchName {
        /// The resource type.
        tag: Tag,
        /// The name that was looked up.
        name: String,
    },
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Shorthand for [`Error::OutOfRange`].
pub(crate) fn out_of_range(what: impl Into<String>, reason: impl Into<String>) -> Error {
    Error::OutOfRange {
        what: what.into(),
        reason: reason.into(),
    }
}
