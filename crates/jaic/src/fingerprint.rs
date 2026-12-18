//! A 128-bit hash for keys that name what something was made from, which two different inputs do
//! not share in practice. It is not a cryptographic hash: it is made to be quick over the many
//! small fields a derived `Hash` writes.
use std::hash::{BuildHasher, Hasher};

use foldhash::fast::FixedState;

const FIRST: u64 = 0x9e37_79b9_7f4a_7c15;
const SECOND: u64 = 0xc2b2_ae3d_27d4_eb4f;

/// Two 64-bit states that every word written is mixed into, as one number. The states start from
/// `label`, so fingerprints of different kinds of input do not meet.
///
/// ```
/// use std::hash::Hash;
///
/// use jaic::fingerprint::Fingerprint;
///
/// let mut a = Fingerprint::new("example");
/// let mut b = Fingerprint::new("example");
///
/// 7_u32.hash(&mut a);
/// 7_u32.hash(&mut b);
/// assert_eq!(a.finish128(), b.finish128());
/// ```
#[derive(Clone)]
pub struct Fingerprint {
    first: u64,
    second: u64,
}

impl Fingerprint {
    #[must_use]
    pub fn new(label: &str) -> Fingerprint {
        let seed = FixedState::with_seed(0x2545_f491_4f6c_dd1d).hash_one(label.as_bytes());

        Fingerprint {
            first: FIRST ^ seed,
            second: SECOND.rotate_left(17) ^ seed,
        }
    }

    /// The hash of everything written so far.
    #[must_use]
    pub fn finish128(&self) -> u128 {
        let (first, second) = (finish(self.first), finish(self.second ^ self.first));

        (u128::from(first) << 64) | u128::from(second)
    }

    /// Mixes one word into both states: a multiplication by an odd constant spreads each bit
    /// upwards, and the shift brings the high bits down for the next word.
    #[inline(always)]
    fn word(&mut self, w: u64) {
        self.first = (self.first ^ w).wrapping_mul(FIRST);
        self.first ^= self.first >> 32;
        self.second = (self.second.rotate_left(29) ^ w).wrapping_mul(SECOND);
        self.second ^= self.second >> 29;
    }
}

/// Spreads the bits of a state over the whole number.
fn finish(mut x: u64) -> u64 {
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
    x ^= x >> 33;
    x = x.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    x ^ (x >> 33)
}

impl Hasher for Fingerprint {
    fn write(&mut self, bytes: &[u8]) {
        let bulk = FixedState::with_seed(FIRST).hash_one(bytes);

        self.word(bulk);
        self.word(bytes.len() as u64);
    }

    #[inline]
    fn write_u8(&mut self, i: u8) {
        self.word(u64::from(i));
    }

    #[inline]
    fn write_u16(&mut self, i: u16) {
        self.word(u64::from(i));
    }

    #[inline]
    fn write_u32(&mut self, i: u32) {
        self.word(u64::from(i));
    }

    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.word(i);
    }

    #[inline]
    fn write_usize(&mut self, i: usize) {
        self.word(i as u64);
    }

    fn finish(&self) -> u64 {
        self.finish128() as u64
    }
}
