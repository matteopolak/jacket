//! AES, SHA, carry-less and Galois-field multiplication, and the string compares.
use super::super::sem::{AesOp, GfOp, ShaOp};
use super::{Bytes, Fault, Flags, Run, lane, set_lane};

/// `a * b` in `GF(2^8)` modulo `x^8 + x^4 + x^3 + x + 1`.
fn multiply(a: u8, b: u8) -> u8 {
    let (mut a, mut b, mut product) = (a, b, 0);

    for _ in 0..8 {
        if b & 1 != 0 {
            product ^= a;
        }

        let carry = a & 0x80 != 0;

        a <<= 1;

        if carry {
            a ^= 0x1b;
        }

        b >>= 1;
    }

    product
}

/// The multiplicative inverse, with zero its own: `a^254`.
fn inverse(a: u8) -> u8 {
    let mut result = 1;
    let mut power = a;

    for bit in 0..8 {
        if 254 >> bit & 1 != 0 {
            result = multiply(result, power);
        }

        power = multiply(power, power);
    }

    result
}

fn substitute(a: u8) -> u8 {
    let x = inverse(a);
    x ^ x.rotate_left(1) ^ x.rotate_left(2) ^ x.rotate_left(3) ^ x.rotate_left(4) ^ 0x63
}

fn substitute_back(a: u8) -> u8 {
    let x = a.rotate_left(1) ^ a.rotate_left(3) ^ a.rotate_left(6) ^ 0x05;
    inverse(x)
}

fn mix(column: [u8; 4], by: [u8; 4]) -> [u8; 4] {
    std::array::from_fn(|row| {
        (0..4).fold(0, |sum, i| sum ^ multiply(column[i], by[(i + 4 - row) % 4]))
    })
}

/// One 128-bit AES round without its key.
fn round(state: &[u8], decrypt: bool, last: bool) -> [u8; 16] {
    let mut shifted = [0; 16];

    for (i, byte) in shifted.iter_mut().enumerate() {
        let (column, row) = (i / 4, i % 4);
        let from = if decrypt {
            (column + 4 - row) % 4
        } else {
            (column + row) % 4
        };

        *byte = state[from * 4 + row];
    }

    for byte in &mut shifted {
        *byte = if decrypt {
            substitute_back(*byte)
        } else {
            substitute(*byte)
        };
    }

    if last {
        return shifted;
    }

    mix_columns(&shifted, decrypt)
}

fn mix_columns(state: &[u8], inverted: bool) -> [u8; 16] {
    let by = if inverted {
        [14, 11, 13, 9]
    } else {
        [2, 3, 1, 1]
    };
    let mut out = [0; 16];

    for column in 0..4 {
        let at = column * 4;
        let mixed = mix(std::array::from_fn(|i| state[at + i]), by);

        out[at..at + 4].copy_from_slice(&mixed);
    }

    out
}

pub(super) fn aes(run: &mut Run, op: AesOp) -> Result<(), Fault> {
    let mut out = [0; 64];

    match op {
        AesOp::Imc => {
            let a = run.read(1)?;

            out[..16].copy_from_slice(&mix_columns(&a[..16], true));
        }
        AesOp::KeygenAssist => {
            let a = run.read(1)?;
            let constant = u32::try_from(run.imm() & 0xff).unwrap_or(0);

            for (to, from) in [(0, 1), (2, 3)] {
                let word = u32::try_from(lane(&a, 4, from)).unwrap_or(0);
                let substituted = u32::from_le_bytes(word.to_le_bytes().map(substitute));

                set_lane(&mut out, 4, to, u64::from(substituted));
                set_lane(
                    &mut out,
                    4,
                    to + 1,
                    u64::from(substituted.rotate_right(8) ^ constant),
                );
            }
        }
        AesOp::Enc | AesOp::EncLast | AesOp::Dec | AesOp::DecLast => {
            let (state, key) = run.sources()?;
            let decrypt = matches!(op, AesOp::Dec | AesOp::DecLast);
            let last = matches!(op, AesOp::EncLast | AesOp::DecLast);

            for at in (0..run.width(0)).step_by(16) {
                let result = round(&state[at..at + 16], decrypt, last);

                for i in 0..16 {
                    out[at + i] = result[i] ^ key[at + i];
                }
            }
        }
    }

    run.write(0, &out)
}

pub(super) fn galois(run: &mut Run, op: GfOp) -> Result<(), Fault> {
    let constant = u8::try_from(run.imm() & 0xff).unwrap_or(0);
    let (a, b) = run.sources()?;
    let mut out = [0; 64];

    for i in 0..run.width(0) {
        out[i] = match op {
            GfOp::Mul => multiply(a[i], b[i]),
            GfOp::Affine(invert) => {
                let x = if invert {
                    inverse(a[i])
                } else {
                    a[i]
                };
                let matrix = lane(&b, 8, i / 8).to_le_bytes();

                (0..8).fold(0, |byte, bit| {
                    let parity = (matrix[7 - bit] & x).count_ones() & 1;
                    byte | u8::from(parity != 0) << bit
                }) ^ constant
            }
        };
    }

    run.write_lanes(0, out, 1)
}

/// `pclmulqdq`: bit 0 of the immediate picks the first source's half, bit 4 the second's.
pub(super) fn carryless(run: &mut Run) -> Result<(), Fault> {
    let imm = run.imm();
    let (a, b) = run.sources()?;
    let mut out = [0; 64];

    for at in (0..run.width(0) / 8).step_by(2) {
        let x = lane(&a, 8, at + usize::from(imm & 1 != 0));
        let y = lane(&b, 8, at + usize::from(imm & 0x10 != 0));
        let product = (0..64).fold(0u128, |sum, bit| {
            if x >> bit & 1 != 0 {
                sum ^ u128::from(y) << bit
            } else {
                sum
            }
        });

        out[at * 8..at * 8 + 16].copy_from_slice(&product.to_le_bytes());
    }

    run.write(0, &out)
}

fn dwords(value: &Bytes) -> [u32; 4] {
    std::array::from_fn(|i| u32::try_from(lane(value, 4, i)).unwrap_or(0))
}

/// The SHA-NI instructions. Their operands hold the first word in the highest dword.
pub(super) fn sha(run: &mut Run, op: ShaOp) -> Result<(), Fault> {
    let a = dwords(&run.read(0)?);
    let b = dwords(&run.read(1)?);
    let result = match op {
        ShaOp::Sha1Rnds4 => sha1_rounds(a, b, run.imm() & 3),
        ShaOp::Sha1Nexte => [b[0], b[1], b[2], b[3].wrapping_add(a[3].rotate_left(30))],
        ShaOp::Sha1Msg1 => [b[2] ^ a[0], b[3] ^ a[1], a[0] ^ a[2], a[1] ^ a[3]],
        ShaOp::Sha1Msg2 => {
            let w16 = (a[3] ^ b[2]).rotate_left(1);
            let w17 = (a[2] ^ b[1]).rotate_left(1);
            let w18 = (a[1] ^ b[0]).rotate_left(1);
            let w19 = (a[0] ^ w16).rotate_left(1);

            [w19, w18, w17, w16]
        }
        ShaOp::Sha256Rnds2 => {
            let keys = run.state.vector[0];
            sha256_rounds(a, b, dwords(&keys))
        }
        ShaOp::Sha256Msg1 => {
            let small = |x: u32| x.rotate_right(7) ^ x.rotate_right(18) ^ x >> 3;
            let next = [a[1], a[2], a[3], b[0]];

            std::array::from_fn(|i| a[i].wrapping_add(small(next[i])))
        }
        ShaOp::Sha256Msg2 => {
            let small = |x: u32| x.rotate_right(17) ^ x.rotate_right(19) ^ x >> 10;
            let w16 = a[0].wrapping_add(small(b[2]));
            let w17 = a[1].wrapping_add(small(b[3]));
            let w18 = a[2].wrapping_add(small(w16));
            let w19 = a[3].wrapping_add(small(w17));

            [w16, w17, w18, w19]
        }
    };
    let mut out = [0; 64];

    for (i, word) in result.into_iter().enumerate() {
        set_lane(&mut out, 4, i, u64::from(word));
    }

    run.write(0, &out)
}

fn sha1_rounds(state: [u32; 4], words: [u32; 4], function: u64) -> [u32; 4] {
    let [mut d, mut c, mut b, mut a] = state;
    let mut e = 0u32;
    let constant = [0x5a82_7999, 0x6ed9_eba1, 0x8f1b_bcdc, 0xca62_c1d6]
        [usize::try_from(function).unwrap_or(0)];

    // The first word already has `E` added to it.
    for i in 0..4 {
        let f = match function {
            0 => b & c ^ !b & d,
            2 => b & c ^ b & d ^ c & d,
            _ => b ^ c ^ d,
        };
        let next = f
            .wrapping_add(a.rotate_left(5))
            .wrapping_add(words[3 - i])
            .wrapping_add(e)
            .wrapping_add(constant);

        e = d;
        d = c;
        c = b.rotate_left(30);
        b = a;
        a = next;
    }

    [d, c, b, a]
}

fn sha256_rounds(cdgh: [u32; 4], abef: [u32; 4], keys: [u32; 4]) -> [u32; 4] {
    let [mut f, mut e, mut b, mut a] = abef;
    let [mut h, mut g, mut d, mut c] = cdgh;

    for &key in &keys[..2] {
        let big1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let choose = e & f ^ !e & g;
        let t1 = h.wrapping_add(big1).wrapping_add(choose).wrapping_add(key);
        let big0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let majority = a & b ^ a & c ^ b & c;

        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(t1);
        d = c;
        c = b;
        b = a;
        a = t1.wrapping_add(big0).wrapping_add(majority);
    }

    [f, e, b, a]
}

/// `pcmpestri` and the rest of its family.
pub(super) fn string_compare(run: &mut Run, explicit: bool, mask: bool) -> Result<(), Fault> {
    let control = run.imm();
    let (first, second) = (run.read(0)?, run.read(1)?);
    let size = if control & 1 == 0 {
        1
    } else {
        2
    };
    let count = 16 / size;
    let element = |v: &Bytes, i: usize| {
        let raw = lane(v, size, i);

        if control & 2 == 0 {
            raw.cast_signed()
        } else {
            super::signed(raw, size)
        }
    };
    let length = |v: &Bytes, register: usize| {
        if explicit {
            let given = super::signed(run.state.gpr[register], 4).unsigned_abs();
            usize::try_from(given).unwrap_or(count).min(count)
        } else {
            (0..count).find(|&i| lane(v, size, i) == 0).unwrap_or(count)
        }
    };
    let (la, lb) = (length(&first, 0), length(&second, 2));
    let mut matches = 0u32;

    for j in 0..count {
        let hit = match control >> 2 & 3 {
            // Any of the set.
            0 => j < lb && (0..la).any(|i| element(&first, i) == element(&second, j)),
            // In one of the ranges, given as pairs of bounds.
            1 => {
                j < lb
                    && (0..count / 2).any(|p| {
                        p * 2 + 1 < la
                            && element(&second, j) >= element(&first, p * 2)
                            && element(&second, j) <= element(&first, p * 2 + 1)
                    })
            }
            // Equal position by position.
            2 => match (j < la, j < lb) {
                (true, true) => element(&first, j) == element(&second, j),
                (false, false) => true,
                _ => false,
            },
            // The first operand found at this position of the second.
            _ => (0..count - j)
                .all(|i| i >= la || (j + i < lb && element(&first, i) == element(&second, j + i))),
        };

        matches |= u32::from(hit) << j;
    }

    let all = if count == 16 {
        0xffff
    } else {
        0xff
    };

    match control >> 4 & 3 {
        1 => matches ^= all,
        3 => matches ^= (1u32 << lb) - 1,
        _ => {}
    }

    run.state.flags.0 &= !Flags::STATUS;
    run.state.flags.set(Flags::CF, matches != 0);
    run.state.flags.set(Flags::ZF, lb < count);
    run.state.flags.set(Flags::SF, la < count);
    run.state.flags.set(Flags::OF, matches & 1 != 0);

    if !mask {
        let index = if matches == 0 {
            u32::try_from(count).unwrap_or(16)
        } else if control & 0x40 == 0 {
            matches.trailing_zeros()
        } else {
            matches.ilog2()
        };

        run.set_gpr(1, 4, u64::from(index));

        return Ok(());
    }

    let mut out = [0; 16];

    if control & 0x40 == 0 {
        out[..4].copy_from_slice(&matches.to_le_bytes());
    } else {
        for i in (0..count).filter(|&i| matches >> i & 1 != 0) {
            out[i * size..(i + 1) * size].fill(0xff);
        }
    }

    // The mask result goes to `xmm0`.
    run.state.vector[0][..16].copy_from_slice(&out);

    if run.enc().space != super::Space::Legacy {
        run.state.vector[0][16..].fill(0);
    }

    Ok(())
}
