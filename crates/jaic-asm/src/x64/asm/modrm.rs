//! The bytes an instruction of [`super::Asm`] is put together from.

use crate::x64::{Base, Gpr, Mem};

/// Writes the `ModRM`, `SIB` and displacement of a memory operand with a base register into `out`
/// from `n`, answering where they end.
pub(super) fn modrm_mem(out: &mut [u8; 16], mut n: usize, reg: u8, m: &Mem) -> usize {
    let Base::Reg(base) = m.base else {
        return n;
    };
    let reg = reg << 3;
    let b = base.0 & 7;
    // `rbp` and `r13` as a base mean "no base" at mod 0, so they take a displacement.
    let mode: u8 = if m.disp == 0 && b != 5 {
        0
    } else if i8::try_from(m.disp).is_ok() {
        1
    } else {
        2
    };

    // `rsp` and `r12` as a base mean "a SIB byte follows".
    if m.index.is_some() || b == 4 {
        let (index, scale) = match m.index {
            Some((i, s)) => {
                debug_assert_ne!(i, Gpr::RSP, "rsp cannot be an index");
                (i.0 & 7, s as u8)
            }
            None => (4, 0),
        };

        out[n & 15] = (mode << 6) | reg | 4;
        out[(n + 1) & 15] = (scale << 6) | (index << 3) | b;
        n += 2;
    } else {
        out[n & 15] = (mode << 6) | reg | b;
        n += 1;
    }

    match mode {
        1 => {
            out[n & 15] = m.disp as u8;
            n + 1
        }
        2 => {
            for (k, d) in m.disp.to_le_bytes().into_iter().enumerate() {
                out[(n + k) & 15] = d;
            }

            n + 4
        }
        _ => n,
    }
}

/// Writes `bytes` (prefixes or an opcode, a few bytes) into `out` from `n`, answering where they
/// end. The short lengths are spelled out, so no copy of a length known only at run time is made.
pub(super) fn put_short(out: &mut [u8; 16], n: usize, bytes: &[u8]) -> usize {
    match *bytes {
        [] => n,
        [a] => {
            out[n & 15] = a;
            n + 1
        }
        [a, b] => {
            out[n & 15] = a;
            out[(n + 1) & 15] = b;
            n + 2
        }
        [a, b, c] => {
            out[n & 15] = a;
            out[(n + 1) & 15] = b;
            out[(n + 2) & 15] = c;
            n + 3
        }
        _ => {
            for (k, &x) in bytes.iter().enumerate() {
                out[(n + k) & 15] = x;
            }

            n + bytes.len()
        }
    }
}
