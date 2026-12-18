//! A 128-bit hash for keys that name what something was made from: two independent 64-bit
//! hashes of the same bytes, so that a collision between two different inputs does not happen
//! in practice.
use std::hash::{BuildHasher, Hasher};

use foldhash::fast::{FixedState, FoldHasher};

/// Two 64-bit hashes of what is written, as one number. The second hash starts from `label`, so
/// fingerprints of different kinds of input do not meet.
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
pub struct Fingerprint(FoldHasher<'static>, FoldHasher<'static>);

impl Fingerprint {
    #[must_use]
    pub fn new(label: &str) -> Fingerprint {
        let mut second = FixedState::with_seed(0x9e37_79b9_7f4a_7c15).build_hasher();

        second.write(label.as_bytes());
        Fingerprint(
            FixedState::with_seed(0x2545_f491_4f6c_dd1d).build_hasher(),
            second,
        )
    }

    /// The hash of everything written so far.
    #[must_use]
    pub fn finish128(&self) -> u128 {
        (u128::from(self.0.finish()) << 64) | u128::from(self.1.finish())
    }
}

impl Hasher for Fingerprint {
    fn write(&mut self, bytes: &[u8]) {
        self.0.write(bytes);
        self.1.write(bytes);
    }

    fn write_u8(&mut self, i: u8) {
        self.0.write_u8(i);
        self.1.write_u8(i);
    }

    fn write_u32(&mut self, i: u32) {
        self.0.write_u32(i);
        self.1.write_u32(i);
    }

    fn write_u64(&mut self, i: u64) {
        self.0.write_u64(i);
        self.1.write_u64(i);
    }

    fn write_usize(&mut self, i: usize) {
        self.0.write_usize(i);
        self.1.write_usize(i);
    }

    fn finish(&self) -> u64 {
        self.0.finish()
    }
}
