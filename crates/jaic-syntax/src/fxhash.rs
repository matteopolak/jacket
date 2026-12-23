//! A fast, non-cryptographic hasher for the compiler's own maps (the multiply-rotate hash rustc
//! uses internally). Keys are ids and identifiers from source the user controls, so `SipHash`'s
//! flooding resistance buys nothing, and `SipHash` showed up in profiles of every name lookup.
use std::hash::{BuildHasherDefault, Hasher};

#[expect(
    clippy::disallowed_types,
    reason = "this alias is the sanctioned replacement"
)]
/// A `HashMap` that hashes with [`TableHasher`]. Use it in place of `std::collections::HashMap`.
pub type HashMap<K, V> = std::collections::HashMap<K, V, BuildHasherDefault<TableHasher>>;

#[expect(
    clippy::disallowed_types,
    reason = "this alias is the sanctioned replacement"
)]
/// A `HashSet` that hashes with [`TableHasher`]. Use it in place of `std::collections::HashSet`.
pub type HashSet<K> = std::collections::HashSet<K, BuildHasherDefault<TableHasher>>;

const SEED: u64 = 0x51_7c_c1_b7_27_22_0a_95;

#[derive(Default, Clone, Copy)]
/// The multiply-rotate hasher, for keys and names made from content. Its results are stable across
/// runs but not meant to be stored. The tables use [`TableHasher`].
pub struct FxHasher {
    hash: u64,
}

impl FxHasher {
    #[inline]
    fn add(&mut self, word: u64) {
        self.hash = (self.hash.rotate_left(5) ^ word).wrapping_mul(SEED);
    }
}

/// The one to seven bytes `rest` as a little-endian word, zero-padded. Overlapping loads from
/// both ends do what a copy into a zeroed buffer would, without the call to `memcpy` that a
/// copy of unknown length makes (names are mostly shorter than eight bytes past their last
/// whole word).
#[allow(
    clippy::disallowed_methods,
    reason = "hashes host bytes, not program data"
)]
#[inline]
fn tail_word(rest: &[u8]) -> u64 {
    let n = rest.len();

    if n >= 4 {
        let first = u32::from_le_bytes([rest[0], rest[1], rest[2], rest[3]]) as u64;
        let last = u32::from_le_bytes([rest[n - 4], rest[n - 3], rest[n - 2], rest[n - 1]]) as u64;

        first | (last << ((n - 4) * 8))
    } else if n >= 2 {
        let first = u16::from_le_bytes([rest[0], rest[1]]) as u64;
        let last = u16::from_le_bytes([rest[n - 2], rest[n - 1]]) as u64;

        first | (last << ((n - 2) * 8))
    } else {
        rest[0] as u64
    }
}

impl Hasher for FxHasher {
    #[allow(
        clippy::disallowed_methods,
        reason = "hashes host bytes, not program data"
    )]
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let (words, rest) = bytes.as_chunks::<8>();

        for word in words {
            self.add(u64::from_le_bytes(*word));
        }

        if !rest.is_empty() {
            // The tail's length goes in the top byte so `b"ab"` and `b"ab\0"` differ.
            self.add(tail_word(rest) ^ ((rest.len() as u64) << 56));
        }
    }

    #[inline]
    fn write_u8(&mut self, i: u8) {
        self.add(i as u64);
    }

    #[inline]
    fn write_u16(&mut self, i: u16) {
        self.add(i as u64);
    }

    #[inline]
    fn write_u32(&mut self, i: u32) {
        self.add(i as u64);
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
        self.hash
    }
}

#[derive(Default, Clone, Copy)]
/// [`FxHasher`] for [`HashMap`] and [`HashSet`], which take an element's slot from the low bits. A
/// multiplication only carries upwards, so after a text the low bits know nothing of the high
/// bytes of its last word, and `"n1000"` and `"n2000"` would share a slot: the high bits, which
/// depend on all of it, are moved down. Numbers differ in their low bits already.
pub struct TableHasher(FxHasher);

impl Hasher for TableHasher {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        self.0.write(bytes);
        self.0.hash = self.0.hash.rotate_left(26);
    }

    #[inline]
    fn write_u8(&mut self, i: u8) {
        self.0.write_u8(i);
    }

    #[inline]
    fn write_u16(&mut self, i: u16) {
        self.0.write_u16(i);
    }

    #[inline]
    fn write_u32(&mut self, i: u32) {
        self.0.write_u32(i);
    }

    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.0.write_u64(i);
    }

    #[inline]
    fn write_usize(&mut self, i: usize) {
        self.0.write_usize(i);
    }

    #[inline]
    fn finish(&self) -> u64 {
        self.0.finish()
    }
}

#[cfg(test)]
mod tests {
    use std::hash::{Hash, Hasher};

    use super::{FxHasher, TableHasher};

    fn of(text: &str) -> u64 {
        let mut h = FxHasher::default();

        text.hash(&mut h);
        h.finish()
    }

    #[test]
    fn different_texts_hash_differently() {
        assert_ne!(of("a"), of("b"));
        assert_ne!(of("abcdefgh"), of("abcdefgi"));
        assert_ne!(of(""), of("\0"));
        assert_ne!(of("ab"), of("ab\0"));
        assert_eq!(of("same text"), of("same text"));
    }

    /// A table of 4096 slots takes 12 low bits of the hash. Thrown at random, 4096 names fill
    /// about 63% of the slots.
    #[test]
    fn names_that_differ_in_their_last_letters_get_slots_of_their_own() {
        let slots: super::HashSet<u64> = (0..4096)
            .map(|i| {
                let mut h = TableHasher::default();

                format!("n{}", 1000 + i).hash(&mut h);
                h.finish() & 4095
            })
            .collect();

        assert!(slots.len() > 2048, "{} slots", slots.len());
    }

    #[allow(
        clippy::disallowed_methods,
        reason = "hashes host bytes, not program data"
    )]
    #[test]
    fn a_tail_reads_as_a_zero_padded_word() {
        let bytes = *b"\x01\x02\x03\x04\x05\x06\x07";

        for n in 1..=7 {
            let mut padded = [0u8; 8];

            padded[..n].copy_from_slice(&bytes[..n]);
            assert_eq!(
                super::tail_word(&bytes[..n]),
                u64::from_le_bytes(padded),
                "{n}"
            );
        }
    }
}
