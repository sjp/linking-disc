//! Writes a DVD-Video `VIDEO_TS` directory as a disc image: UDF 1.02 with an ISO 9660
//! bridge, the `VIDEO_TS` files contiguous and in the order players expect.
//!
//! [`ImageWriter`] is what the build uses. [`GenisoimageWriter`] is the one
//! implementation, with the pinned `genisoimage`; it rewrites the few bytes genisoimage
//! does not make reproducible, so the same `VIDEO_TS` and epoch always give the same
//! image.

mod error;
mod fixup;
mod udf;
mod writer;

pub use error::{Error, Result};
pub use writer::{
    DISC_ISO, DiscImage, GenisoimageWriter, ImageWriter, MAX_EPOCH, STAGE, VOLUME_ID,
    genisoimage_args,
};
