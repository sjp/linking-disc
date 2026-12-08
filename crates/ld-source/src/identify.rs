//! Identifying the source image by its SHA-256.
//!
//! Determinism is only promised for inputs that are known to give a reproducible build,
//! so every image is identified against [`KNOWN_INPUTS`] before it is used. A hash is a
//! fingerprint of the image, not a copy of it, so the table is safe to keep in the
//! repository.

use std::fmt;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use sha2::{Digest, Sha256};

/// An image known to give a reproducible build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KnownInput {
    /// Short, stable identifier, used in manifests and messages.
    pub id: &'static str,
    /// Size of the image in bytes.
    pub size: u64,
    /// SHA-256 of the whole image, lower-case hex.
    pub sha256: &'static str,
    /// Volume identifier in the primary volume descriptor.
    pub volume_id: &'static str,
    /// What the image is.
    pub description: &'static str,
}

/// Every known input.
pub const KNOWN_INPUTS: &[KnownInput] = &[KnownInput {
    id: "myst-me-win-1999",
    size: 653_811_712,
    sha256: "487061a281449b603cecfad6799d52f0a52977479e18faa91789e42feafbf289",
    volume_id: "MYST_M_E",
    description: "Myst Masterpiece Edition, Windows",
}];

/// A SHA-256 digest. Displays as lower-case hex.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Sha256Digest(pub [u8; 32]);

impl fmt::Display for Sha256Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in self.0 {
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

/// What an image was identified as.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputIdentity<'t> {
    /// An entry of the known-inputs table.
    Known(&'t KnownInput),
    /// Not in the table. Outputs built from it are unverified.
    Unknown {
        /// Size of the image in bytes.
        size: u64,
        /// SHA-256 of the whole image.
        sha256: Sha256Digest,
    },
}

impl InputIdentity<'_> {
    /// Whether the image is in the known-inputs table.
    pub fn is_known(&self) -> bool {
        matches!(self, Self::Known(_))
    }

    /// The SHA-256 of the image.
    ///
    /// # Panics
    ///
    /// If a known input's `sha256` is not 64 hex digits.
    pub fn sha256(&self) -> Sha256Digest {
        match self {
            Self::Known(known) => {
                let hex = known.sha256.as_bytes();
                assert_eq!(hex.len(), 64, "malformed SHA-256 for {}", known.id);
                let mut digest = [0; 32];
                for (byte, pair) in digest.iter_mut().zip(hex.chunks(2)) {
                    let pair = std::str::from_utf8(pair).expect("hex digits are ASCII");
                    *byte = u8::from_str_radix(pair, 16)
                        .unwrap_or_else(|_| panic!("malformed SHA-256 for {}", known.id));
                }
                Sha256Digest(digest)
            }
            Self::Unknown { sha256, .. } => *sha256,
        }
    }
}

/// Identifies the image at `path` against [`KNOWN_INPUTS`].
pub fn identify(path: impl AsRef<Path>) -> io::Result<InputIdentity<'static>> {
    let file = File::open(path)?;
    let size = file.metadata()?.len();
    identify_in(file, size, KNOWN_INPUTS)
}

/// Identifies the `size` bytes read from `reader` against `table`.
///
/// Only entries of the right size are candidates, so a mismatched size can never be
/// mistaken for a known input. The image is still hashed when no entry has its size,
/// because the hash is what identifies an unknown input to the user and in outputs.
/// Fails if `reader` does not hold exactly `size` bytes.
pub fn identify_in<'t>(
    reader: impl Read,
    size: u64,
    table: &'t [KnownInput],
) -> io::Result<InputIdentity<'t>> {
    let sha256 = sha256(reader, size)?;
    let hex = sha256.to_string();
    let known = table
        .iter()
        .filter(|known| known.size == size)
        .find(|known| known.sha256.eq_ignore_ascii_case(&hex));
    Ok(match known {
        Some(known) => InputIdentity::Known(known),
        None => InputIdentity::Unknown { size, sha256 },
    })
}

/// Streams `reader` through SHA-256, checking that it holds exactly `size` bytes.
fn sha256(reader: impl Read, size: u64) -> io::Result<Sha256Digest> {
    let mut reader = reader.take(size);
    let mut hasher = Sha256::new();
    let mut buf = vec![0; 1 << 20];
    let mut read = 0;
    loop {
        let n = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        hasher.update(&buf[..n]);
        read += n as u64;
    }
    if read != size || reader.into_inner().read(&mut [0])? != 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("the image changed size while it was hashed (expected {size} bytes)"),
        ));
    }
    Ok(Sha256Digest(hasher.finalize().into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// SHA-256 of `abc` (FIPS 180-2, appendix B.1).
    const ABC_SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    const TABLE: &[KnownInput] = &[KnownInput {
        id: "abc",
        size: 3,
        sha256: ABC_SHA256,
        volume_id: "ABC",
        description: "three bytes",
    }];

    #[test]
    fn known_hash_is_recognised() {
        let identity = identify_in(Cursor::new(b"abc"), 3, TABLE).unwrap();
        assert_eq!(identity, InputIdentity::Known(&TABLE[0]));
        assert!(identity.is_known());
        assert_eq!(identity.sha256().to_string(), ABC_SHA256);
    }

    #[test]
    fn unknown_hash_is_reported_with_its_digest() {
        let identity = identify_in(Cursor::new(b"abd"), 3, TABLE).unwrap();
        let InputIdentity::Unknown { size, sha256 } = identity else {
            panic!("identified as known: {identity:?}");
        };
        assert_eq!(size, 3);
        assert_eq!(sha256.to_string().len(), 64);
        assert_ne!(sha256.to_string(), ABC_SHA256);
    }

    #[test]
    fn size_mismatch_is_unknown_even_if_the_hash_matches() {
        let table = [KnownInput {
            size: 4,
            ..TABLE[0]
        }];
        let identity = identify_in(Cursor::new(b"abc"), 3, &table).unwrap();
        assert!(!identity.is_known());
    }

    #[test]
    fn digest_displays_as_hex() {
        let InputIdentity::Unknown { sha256, .. } =
            identify_in(Cursor::new(b"abc"), 3, &[]).unwrap()
        else {
            panic!("empty table matched");
        };
        assert_eq!(sha256.to_string(), ABC_SHA256);
        let identity = InputIdentity::Unknown { size: 3, sha256 };
        assert_eq!(identity.sha256(), sha256);
    }

    #[test]
    fn reader_of_the_wrong_length_fails() {
        assert!(identify_in(Cursor::new(b"ab"), 3, TABLE).is_err());
        assert!(identify_in(Cursor::new(b"abcd"), 3, TABLE).is_err());
    }

    #[test]
    fn known_inputs_are_well_formed() {
        for (i, known) in KNOWN_INPUTS.iter().enumerate() {
            assert_eq!(known.sha256.len(), 64, "{}", known.id);
            assert!(
                known
                    .sha256
                    .bytes()
                    .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
                "{}",
                known.id
            );
            assert!(
                KNOWN_INPUTS[..i].iter().all(|other| other.id != known.id),
                "duplicate id {}",
                known.id
            );
        }
    }
}
