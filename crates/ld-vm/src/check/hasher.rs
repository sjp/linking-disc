//! A fast hasher for the exploration's maps and sets, which are only looked up, never
//! iterated: their keys (states, register bits, moves) come from the disc, not from
//! anyone who could choose them to collide, so the standard library's hasher, made to
//! resist that, is not needed, and costs much of the exploration's time.

use std::hash::{BuildHasherDefault, Hasher};

/// A multiply-add hasher: each word of the key is added to the hash, which is then
/// multiplied by an odd constant; the bits are rotated at the end so that those the
/// table takes first are mixed.
#[derive(Clone, Copy, Default)]
pub(super) struct Fast {
    hash: u64,
}

/// An odd constant with its bits well spread.
const K: u64 = 0xf135_7aea_2e62_a9c5;

impl Fast {
    #[inline]
    fn add(&mut self, word: u64) {
        self.hash = self.hash.wrapping_add(word).wrapping_mul(K);
    }
}

impl Hasher for Fast {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let (words, rest) = bytes.as_chunks::<8>();
        for word in words {
            self.add(u64::from_le_bytes(*word));
        }
        if !rest.is_empty() {
            let mut word = [0; 8];
            word[..rest.len()].copy_from_slice(rest);
            self.add(u64::from_le_bytes(word) ^ (rest.len() as u64) << 59);
        }
    }

    #[inline]
    fn write_u8(&mut self, i: u8) {
        self.add(u64::from(i));
    }

    #[inline]
    fn write_u16(&mut self, i: u16) {
        self.add(u64::from(i));
    }

    #[inline]
    fn write_u32(&mut self, i: u32) {
        self.add(u64::from(i));
    }

    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.add(i);
    }

    #[inline]
    fn write_usize(&mut self, i: usize) {
        self.add(i as u64);
    }

    #[inline]
    fn finish(&self) -> u64 {
        self.hash.rotate_left(26)
    }
}

/// Builds [`Fast`] hashers.
pub(super) type BuildFast = BuildHasherDefault<Fast>;

/// A map with the [`Fast`] hasher, only looked up, never iterated.
#[allow(
    clippy::disallowed_types,
    reason = "the map is only looked up, never iterated"
)]
pub(super) type FastMap<K, V> = std::collections::HashMap<K, V, BuildFast>;

/// A set with the [`Fast`] hasher, only looked up, never iterated.
#[allow(
    clippy::disallowed_types,
    reason = "the set is only looked up, never iterated"
)]
pub(super) type FastSet<T> = std::collections::HashSet<T, BuildFast>;
