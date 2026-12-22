//! The x86-64 instructions an `#asm` block names (`Intrinsic::X86Inst`), computed here.
use super::rets::Rets;
use super::{Interp, Res};
use crate::ir::{Ty, X86Inst};

impl Interp {
    pub(super) fn x86_inst(&mut self, op: X86Inst, ty: Ty, a: &[u64]) -> Res<Rets> {
        use X86Inst as X;

        let bits = (ty.numeric_size() * 8) as u32;
        let mask = u64::MAX >> (64 - bits);
        let x = a.first().copied().unwrap_or(0) & mask;
        let y = a.get(1).copied().unwrap_or(0) & mask;

        Ok(match op {
            X::Popcnt => Rets::one(u64::from(x.count_ones())),
            X::Lzcnt => Rets::one(u64::from(x.leading_zeros() - (64 - bits))),
            X::Tzcnt => Rets::one(u64::from(x.trailing_zeros().min(bits))),
            X::Blsr => Rets::one(x & x.wrapping_sub(1) & mask),
            X::Blsi => Rets::one(x.isolate_lowest_one()),
            X::Blsmsk => Rets::one((x ^ x.wrapping_sub(1)) & mask),
            X::Andn => Rets::one(!x & y),
            X::Bextr => Rets::one(bextr(x, y)),
            X::Bzhi => Rets::one(low_bits(x, y & 0xff)),
            X::Pdep => Rets::one(pdep(x, y)),
            X::Pext => Rets::one(pext(x, y)),
            X::Mulx => {
                let product = u128::from(x) * u128::from(y);

                Rets::collect([(product >> bits) as u64 & mask, product as u64 & mask].into_iter())
            }
            X::Shlx => Rets::one((x << (y as u32 % bits)) & mask),
            X::Shrx => Rets::one(x >> (y as u32 % bits)),
            X::Sarx => {
                let signed = ((x << (64 - bits)) as i64) >> (64 - bits);

                Rets::one((signed >> (y as u32 % bits)) as u64 & mask)
            }
            X::Rorx(n) => {
                let n = u32::from(n) % bits;

                Rets::one(if n == 0 {
                    x
                } else {
                    (x >> n | x << (bits - n)) & mask
                })
            }
            // The accumulator is 32 bits whatever the size of the data.
            X::Crc32 => Rets::one(u64::from(crc32c(a[0] as u32, a[1] & mask, bits / 8))),
            X::Adcx | X::Adox => {
                let sum = u128::from(x) + u128::from(y) + u128::from(a[2] & 1);

                Rets::collect([sum as u64 & mask, (sum >> bits) as u64].into_iter())
            }
            X::MovbeLoad => {
                let v = self.load(ty, a[0])?;

                Rets::one(v.swap_bytes() >> (64 - bits))
            }
            X::MovbeStore => {
                self.store(ty, a[0], y.swap_bytes() >> (64 - bits))?;
                Rets::default()
            }
            // The caller computes these with ordinary operations.
            X::Aesenc
            | X::Aesenclast
            | X::Aesdec
            | X::Aesdeclast
            | X::Aesimc
            | X::Aeskeygenassist(_)
            | X::Pclmulqdq(_) => Rets::one(0),
        })
    }
}

/// The low `count` bits of `x`; all of them from 64 up.
fn low_bits(x: u64, count: u64) -> u64 {
    if count >= 64 {
        x
    } else {
        x & ((1 << count) - 1)
    }
}

fn bextr(x: u64, control: u64) -> u64 {
    let start = control & 0xff;

    if start >= 64 {
        0
    } else {
        low_bits(x >> start, (control >> 8) & 0xff)
    }
}

/// The low bits of `src`, in order, at the bits that `mask` has set.
fn pdep(src: u64, mut mask: u64) -> u64 {
    let mut out = 0;
    let mut bit = 1;

    while mask != 0 {
        let lowest = mask.isolate_lowest_one();

        if src & bit != 0 {
            out |= lowest;
        }

        mask ^= lowest;
        bit <<= 1;
    }

    out
}

/// The bits of `src` that `mask` has set, packed at the bottom.
fn pext(src: u64, mut mask: u64) -> u64 {
    let mut out = 0;
    let mut bit = 1;

    while mask != 0 {
        let lowest = mask.isolate_lowest_one();

        if src & lowest != 0 {
            out |= bit;
        }

        mask ^= lowest;
        bit <<= 1;
    }

    out
}

/// CRC-32C (reflected polynomial 0x82f63b78) of the `bytes` low bytes of `data`.
fn crc32c(mut crc: u32, data: u64, bytes: u32) -> u32 {
    for k in 0..bytes {
        crc ^= u32::from((data >> (8 * k)) as u8);

        for _ in 0..8 {
            crc = (crc >> 1) ^ (0x82f6_3b78 & (crc & 1).wrapping_neg());
        }
    }

    crc
}

#[cfg(test)]
mod tests {
    use super::{crc32c, pdep, pext};

    #[test]
    fn deposit_and_extract() {
        assert_eq!(pext(0x1234_5678, 0xff00_ff00), 0x1256);
        assert_eq!(pdep(0x1256, 0xff00_ff00), 0x1200_5600);
        assert_eq!(pext(u64::MAX, 0), 0);
        assert_eq!(pdep(u64::MAX, 0), 0);
    }

    #[test]
    fn crc32c_of_the_check_string() {
        let crc = b"123456789"
            .iter()
            .fold(u32::MAX, |crc, &b| crc32c(crc, u64::from(b), 1));

        assert_eq!(!crc, 0xe306_9283);
    }
}
