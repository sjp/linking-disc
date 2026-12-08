use std::fmt;

/// A four-byte code naming a resource type (`PICT`, `MSND`, …) or a header signature.
///
/// Tags order by their bytes, which for ASCII tags is alphabetical order.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Tag(pub [u8; 4]);

impl Tag {
    /// The tag's bytes.
    pub fn as_bytes(&self) -> &[u8; 4] {
        &self.0
    }
}

impl From<[u8; 4]> for Tag {
    fn from(bytes: [u8; 4]) -> Self {
        Tag(bytes)
    }
}

impl From<&[u8; 4]> for Tag {
    fn from(bytes: &[u8; 4]) -> Self {
        Tag(*bytes)
    }
}

/// Printable ASCII as is, anything else as `\xNN`.
impl fmt::Display for Tag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for &b in &self.0 {
            if b.is_ascii_graphic() || b == b' ' {
                write!(f, "{}", b as char)?;
            } else {
                write!(f, "\\x{b:02x}")?;
            }
        }
        Ok(())
    }
}

impl fmt::Debug for Tag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "\"{self}\"")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displays_printable_bytes_and_escapes_the_rest() {
        assert_eq!(Tag(*b"PICT").to_string(), "PICT");
        assert_eq!(Tag(*b"tMOV").to_string(), "tMOV");
        assert_eq!(Tag([0, b'A', 0xff, b' ']).to_string(), "\\x00A\\xff ");
        assert_eq!(format!("{:?}", Tag(*b"RSFL")), "\"RSFL\"");
    }
}
