//! The LZ scheme of the compressed Windows BMP images (`docs/formats/images.md ›
//! Decompression`).
//!
//! Groups of eight items, each group led by a flag byte read least significant bit
//! first: a set bit is one literal byte, a clear bit a 2-byte big-endian reference into
//! a 1,024-byte history ring (top 6 bits: length − 3, low 10 bits: ring position).

use thiserror::Error;

/// Size of the history ring.
pub const RING_LEN: usize = 1024;

/// Where the first output byte is written in the ring.
pub const RING_START: usize = RING_LEN - MAX_MATCH;

/// Shortest copy a reference can describe.
pub const MIN_MATCH: usize = 3;

/// Longest copy a reference can describe.
pub const MAX_MATCH: usize = MIN_MATCH + 0x3F;

/// Errors from [`decompress`].
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum LzError {
    /// The compressed data ends before the output reaches its stated length.
    #[error("compressed data ends after {produced} of {expected} bytes")]
    Truncated {
        /// Bytes decompressed so far.
        produced: usize,
        /// The stated length.
        expected: usize,
    },
}

/// Decompresses `input` until the output is `len` bytes long. Input left over after
/// that is ignored.
pub fn decompress(input: &[u8], len: usize) -> Result<Vec<u8>, LzError> {
    let mut out = Vec::with_capacity(len);
    let mut ring = [0u8; RING_LEN];
    let mut write = RING_START;
    let mut bytes = input.iter().copied();
    let mut next = |produced: usize| {
        bytes.next().ok_or(LzError::Truncated {
            produced,
            expected: len,
        })
    };

    while out.len() < len {
        let flags = next(out.len())?;
        for bit in 0..8 {
            if out.len() >= len {
                break;
            }
            if flags & (1 << bit) != 0 {
                let byte = next(out.len())?;
                out.push(byte);
                ring[write] = byte;
                write = (write + 1) % RING_LEN;
            } else {
                let word = u16::from_be_bytes([next(out.len())?, next(out.len())?]);
                let count = usize::from(word >> 10) + MIN_MATCH;
                let start = usize::from(word & 0x3FF);
                for k in 0..count.min(len - out.len()) {
                    // One byte at a time, reading before writing, so a copy may run
                    // into the bytes it has just written.
                    let byte = ring[(start + k) % RING_LEN];
                    out.push(byte);
                    ring[write] = byte;
                    write = (write + 1) % RING_LEN;
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ld_testkit::picture::{LzWriter, lz_compress};

    /// Deterministic bytes with some repetition, from a linear congruential generator.
    fn sample(len: usize, alphabet: u8) -> Vec<u8> {
        let mut state = 0x2545_F491_u32;
        (0..len)
            .map(|_| {
                state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                ((state >> 16) % u32::from(alphabet)) as u8
            })
            .collect()
    }

    fn round_trip(data: &[u8]) {
        let compressed = lz_compress(data);
        assert_eq!(decompress(&compressed, data.len()).unwrap(), data);
    }

    #[test]
    fn empty_input_gives_empty_output() {
        assert_eq!(decompress(&[], 0).unwrap(), Vec::<u8>::new());
        assert!(lz_compress(&[]).is_empty());
    }

    #[test]
    fn literals_only() {
        let stream = LzWriter::new().literal(7).literal(8).literal(9).finish();
        assert_eq!(stream, [0b111, 7, 8, 9]);
        assert_eq!(decompress(&stream, 3).unwrap(), [7, 8, 9]);
    }

    #[test]
    fn longest_reference_copies_66_bytes_overlapping_its_output() {
        let stream = LzWriter::new()
            .literal(b'A')
            .reference(RING_START, MAX_MATCH)
            .finish();
        assert_eq!(MAX_MATCH, 66);
        assert_eq!(decompress(&stream, 67).unwrap(), [b'A'; 67]);

        let data = [b'B'; 300];
        let compressed = lz_compress(&data);
        assert!(compressed.len() < 20, "{} bytes", compressed.len());
        round_trip(&data);
    }

    #[test]
    fn reference_into_the_initial_zero_ring() {
        let stream = LzWriter::new().reference(0, 10).finish();
        assert_eq!(decompress(&stream, 10).unwrap(), [0; 10]);

        // Two zeros from before the first write position, then the three literals,
        // then the two bytes this copy wrote first.
        let stream = LzWriter::new()
            .literal(1)
            .literal(2)
            .literal(3)
            .reference(RING_START - 2, 7)
            .finish();
        assert_eq!(
            decompress(&stream, 10).unwrap(),
            [1, 2, 3, 0, 0, 1, 2, 3, 0, 0]
        );

        // A compressor finds runs of zeros in the initial ring.
        let zeros = [0; 200];
        assert!(lz_compress(&zeros).len() < 20);
        round_trip(&zeros);
    }

    #[test]
    fn reference_wraps_around_the_end_of_the_ring() {
        // 66 literals fill the ring up to its end; the next write is at position 0.
        let mut writer = LzWriter::new();
        for byte in 0..66 {
            writer.literal(byte);
        }
        let stream = writer.reference(RING_LEN - 4, 6).finish();
        let out = decompress(&stream, 72).unwrap();
        assert_eq!(out[..66], (0..66).collect::<Vec<u8>>());
        assert_eq!(out[66..], [62, 63, 64, 65, 62, 63]);
    }

    #[test]
    fn round_trips_through_many_ring_wraps() {
        round_trip(&sample(5000, 4));
        round_trip(&sample(3000, 255));
        let mut repeated = sample(700, 16);
        repeated.extend_from_within(..);
        repeated.extend_from_within(100..900);
        round_trip(&repeated);
    }

    #[test]
    fn stops_at_the_stated_length_inside_a_reference() {
        let stream = LzWriter::new()
            .literal(5)
            .reference(RING_START, 20)
            .finish();
        assert_eq!(decompress(&stream, 4).unwrap(), [5; 4]);
    }

    #[test]
    fn truncated_input_is_an_error() {
        let stream = LzWriter::new().literal(1).reference(0, 3).finish();
        assert_eq!(
            decompress(&stream[..stream.len() - 1], 4),
            Err(LzError::Truncated {
                produced: 1,
                expected: 4
            })
        );
        assert_eq!(
            decompress(&stream, 10),
            Err(LzError::Truncated {
                produced: 4,
                expected: 10
            })
        );
    }
}
