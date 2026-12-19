//! Writes a DVD-Video `VIDEO_TS` directory as a disc image: UDF 1.02 with an ISO 9660
//! bridge, the `VIDEO_TS` files contiguous and in the order players expect.
//!
//! [`ImageWriter`] is what the build uses. It has two implementations:
//!
//! - [`NativeWriter`] writes the image itself, every byte fixed by the files and the
//!   epoch.
//! - [`GenisoimageWriter`] runs the pinned `genisoimage`, then rewrites the few bytes
//!   genisoimage does not make reproducible, so the same `VIDEO_TS` and epoch always
//!   give the same image.

mod error;
mod fixup;
mod image;
mod iso9660;
mod layout;
mod native;
mod udf;
mod writer;

pub use error::{Error, Result};
pub use layout::MAX_FILE_SIZE;
pub use native::{NATIVE_STAGE, NativeWriter};
pub use writer::{
    DISC_ISO, DiscImage, GenisoimageWriter, ImageWriter, MAX_EPOCH, STAGE, VOLUME_ID,
    genisoimage_args,
};
