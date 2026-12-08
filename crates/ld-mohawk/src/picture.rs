//! Decoding of image resources (`PICT` and `WDIB`) to RGB, described in
//! `docs/formats/images.md`.
//!
//! The resource type does not say how an image is encoded: a few `PICT`s hold
//! compressed BMPs and a `WDIB` holds a PICT. [`decode_image`] looks at the bytes
//! instead.

use image::RgbImage;
use thiserror::Error;

use crate::lz::{self, LzError};
use crate::{bmp, pict};

/// How an image resource is encoded, told from its first bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ImageEncoding {
    /// A Mac PICT version 2 file: 512 zero bytes, then the picture.
    Pict,
    /// A 4-byte little-endian length, then an LZ-compressed Windows BMP file.
    LzBmp,
}

impl ImageEncoding {
    /// Tells the encoding of a resource from its bytes: a PICT if it starts with 512
    /// zero bytes followed by a version 2 picture header, otherwise a compressed BMP.
    pub fn detect(data: &[u8]) -> Self {
        let header = pict::FILE_HEADER_LEN;
        let is_pict = data.len() >= header + 14
            && data[..header].iter().all(|&b| b == 0)
            && data[header + 10..header + 14] == pict::VERSION_2;
        if is_pict { Self::Pict } else { Self::LzBmp }
    }
}

/// Errors from [`decode_image`].
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum ImageError {
    /// The bytes do not follow the format.
    #[error("malformed {format}: {reason}")]
    Malformed {
        /// The format being decoded (`PICT`, `BMP`, …).
        format: &'static str,
        /// What is wrong.
        reason: String,
    },

    /// The image uses a feature of its format that this decoder does not implement.
    #[error("unsupported {format}: {what}")]
    Unsupported {
        /// The format being decoded.
        format: &'static str,
        /// The feature.
        what: String,
    },

    /// The LZ-compressed data cannot be decompressed.
    #[error("cannot decompress the BMP: {0}")]
    Lz(#[from] LzError),

    /// The embedded JPEG cannot be decoded.
    #[error("cannot decode the JPEG: {0}")]
    Jpeg(String),
}

impl ImageError {
    /// Whether the error is [`ImageError::Unsupported`]: the image may be valid, but
    /// this decoder does not handle it.
    pub fn is_unsupported(&self) -> bool {
        matches!(self, Self::Unsupported { .. })
    }
}

pub(crate) fn malformed(format: &'static str, reason: impl Into<String>) -> ImageError {
    ImageError::Malformed {
        format,
        reason: reason.into(),
    }
}

pub(crate) fn unsupported(format: &'static str, what: impl Into<String>) -> ImageError {
    ImageError::Unsupported {
        format,
        what: what.into(),
    }
}

/// Decodes the bytes of a `PICT` or `WDIB` resource to an RGB image at its stored
/// size, whichever of the two encodings it uses.
pub fn decode_image(data: &[u8]) -> Result<RgbImage, ImageError> {
    match ImageEncoding::detect(data) {
        ImageEncoding::Pict => pict::decode(data),
        ImageEncoding::LzBmp => {
            let (len, compressed) = data
                .split_first_chunk::<4>()
                .ok_or_else(|| malformed("compressed BMP", "shorter than its length field"))?;
            let len = u32::from_le_bytes(*len) as usize;
            bmp::decode(&lz::decompress(compressed, len)?)
        }
    }
}
