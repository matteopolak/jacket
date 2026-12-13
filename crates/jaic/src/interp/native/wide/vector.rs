//! `AArch64`: binary128 travels in whole 128-bit `q` registers, of which `call_as` only sets the
//! low 64 bits.
use std::mem::offset_of;

use super::super::{Regs, mask_int, write_bytes};
use crate::abi::{Piece, PieceTy};
use crate::interp::Rets;
use crate::ir::{Sig, Ty};

#[repr(C)]
struct Block {
    ints: [u64; 8],
    sret: u64,
    stack: *const u64,
    words: u64,
    target: u64,
    quads: [u128; 8],
    out_ints: [u64; 2],
    out_quads: [u128; 4],
}

/// Call with full 128-bit vector argument registers; returns `x0`, `x1` and `q0`..`q3`.
///
/// SAFETY: `addr` is a C function whose arguments are `regs` (eight integer registers,
/// eight vector registers, then stack slots), with `sret` in `x8` when nonzero.
unsafe fn call_raw(addr: u64, regs: &Regs, sret: u64) -> ([u64; 2], [u128; 4]) {
    let mut block = Block {
        ints: regs.ints,
        sret,
        stack: regs.stack.as_ptr(),
        words: regs.ns as u64,
        target: addr,
        quads: regs.floats,
        out_ints: [0; 2],
        out_quads: [0; 4],
    };
    let p: *mut Block = &raw mut block;

    // SAFETY: the sequence restores `sp`; `x21` (callee-saved) keeps the block address
    // across the call, `x22` the caller's stack pointer.
    unsafe {
        std::arch::asm!(
            "mov x22, sp",
            "ldr x9, [x21, #{words}]",
            "lsl x10, x9, #3",
            "add x10, x10, #15",
            "and x10, x10, #-16",
            "sub sp, sp, x10",
            "ldr x11, [x21, #{stack}]",
            "mov x12, #0",
            "2:",
            "cmp x12, x9",
            "b.hs 3f",
            "ldr x13, [x11, x12, lsl #3]",
            "str x13, [sp, x12, lsl #3]",
            "add x12, x12, #1",
            "b 2b",
            "3:",
            "add x14, x21, #{quads}",
            "ldp q0, q1, [x14]",
            "ldp q2, q3, [x14, #32]",
            "ldp q4, q5, [x14, #64]",
            "ldp q6, q7, [x14, #96]",
            "add x14, x21, #{ints}",
            "ldp x0, x1, [x14]",
            "ldp x2, x3, [x14, #16]",
            "ldp x4, x5, [x14, #32]",
            "ldp x6, x7, [x14, #48]",
            "ldr x8, [x21, #{sret}]",
            "ldr x16, [x21, #{target}]",
            "blr x16",
            "stp x0, x1, [x21, #{out_ints}]",
            "add x14, x21, #{out_quads}",
            "stp q0, q1, [x14]",
            "stp q2, q3, [x14, #32]",
            "mov sp, x22",
            words = const offset_of!(Block, words),
            stack = const offset_of!(Block, stack),
            quads = const offset_of!(Block, quads),
            ints = const offset_of!(Block, ints),
            sret = const offset_of!(Block, sret),
            target = const offset_of!(Block, target),
            out_ints = const offset_of!(Block, out_ints),
            out_quads = const offset_of!(Block, out_quads),
            in("x21") p,
            out("x22") _,
            clobber_abi("C"),
        );
    }
    (block.out_ints, block.out_quads)
}

/// Call `addr`, whose arguments are in `regs`, and store its result: through `out_ptr` for an
/// aggregate result (`pieces` in registers, or `sret`), else as the scalar result words.
///
/// SAFETY: `addr` is a C function whose signature `sig` describes, with arguments laid out
/// in `regs`; `out_ptr` addresses the aggregate result when there is one.
pub(in crate::interp::native) unsafe fn call(
    addr: u64,
    regs: &Regs,
    sig: &Sig,
    ret: Option<(u64, Option<&[Piece]>)>,
    out_ptr: u64,
) -> Result<Rets, String> {
    let sret = match ret {
        Some((_, None)) => out_ptr,
        _ => 0,
    };
    // SAFETY: as this function's contract.
    let (x, q) = unsafe { call_raw(addr, regs, sret) };

    match ret {
        None => Ok(match sig.returns.first() {
            None => Rets::default(),
            Some(Ty::F32) => Rets::one(q[0] as u64 & 0xffff_ffff),
            Some(t) if t.is_float() => Rets::one(q[0] as u64),
            Some(t) => Rets::one(mask_int(*t, x[0])),
        }),
        Some((_, None)) => Ok(Rets::default()),
        Some((size, Some(pieces))) => {
            let (mut ni, mut nq) = (0, 0);

            for p in pieces {
                let at = out_ptr + p.offset;
                let room = size - p.offset;

                match p.ty {
                    PieceTy::I64 => {
                        // SAFETY: the out-pointer addresses `size` bytes and `room` stays
                        // within them.
                        unsafe { write_bytes(at, x[ni], room.min(8)) };
                        ni += 1;
                    }
                    PieceTy::F128 => {
                        let bytes = q[nq].to_le_bytes();
                        let n = room.min(16) as usize;

                        // SAFETY: the out-pointer addresses `size` bytes and `n` stays
                        // within them; `bytes` is host memory, so they cannot overlap.
                        unsafe {
                            std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, n);
                        };
                        nq += 1;
                    }
                    other => {
                        let width = if other == PieceTy::F32 {
                            4
                        } else {
                            8
                        };

                        // SAFETY: the out-pointer addresses `size` bytes and `room`
                        // stays within them.
                        unsafe { write_bytes(at, q[nq] as u64, room.min(width)) };
                        nq += 1;
                    }
                }
            }

            Ok(Rets::default())
        }
    }
}

/// AAPCS64 binary128 values travel in whole `q` registers, like these 128-bit vectors
/// (Apple's arm64 has no binary128 `long double`, but passes vectors the same way).
#[cfg(test)]
mod tests {
    use std::arch::aarch64::{uint64x2_t, vaddq_u64, vdupq_n_u64, vgetq_lane_u64, vsetq_lane_u64};

    use super::super::tests::sig;
    use super::*;

    /// Swaps the halves of `a`, adds `k` to both, and adds the ninth vector (on the stack).
    #[allow(improper_ctypes_definitions)]
    extern "C" fn mix(
        a: uint64x2_t,
        k: u64,
        b1: uint64x2_t,
        b2: uint64x2_t,
        b3: uint64x2_t,
        b4: uint64x2_t,
        b5: uint64x2_t,
        b6: uint64x2_t,
        b7: uint64x2_t,
        spilled: uint64x2_t,
    ) -> uint64x2_t {
        let _ = (b1, b2, b3, b4, b5, b6, b7);

        // SAFETY: NEON is always present on AArch64.
        unsafe {
            let swapped =
                vsetq_lane_u64::<1>(vgetq_lane_u64::<0>(a), vdupq_n_u64(vgetq_lane_u64::<1>(a)));
            vaddq_u64(vaddq_u64(swapped, vdupq_n_u64(k)), spilled)
        }
    }

    #[test]
    fn quad_registers_and_stack() {
        let words =
            |lo: u64, hi: u64| -> [u8; 16] { (lo as u128 | (hi as u128) << 64).to_le_bytes() };
        let a = words(0x1111, 0x2222_0000_0000_0000);
        let filler = words(7, 7);
        let spilled = words(0x30, 0x40);
        let mut out = [0u8; 16];
        let mut args = vec![a.as_ptr() as u64, 0x100];

        args.extend((0..7).map(|_| filler.as_ptr() as u64));
        args.push(spilled.as_ptr() as u64);
        args.push(out.as_mut_ptr() as u64);
        let mut wide = vec![true, false];

        wide.extend([true; 8]);
        let sig = sig(Ty::F128, &wide);

        super::super::super::call(mix as *const () as u64, &args, &sig).unwrap();
        assert_eq!(
            out,
            words(0x2222_0000_0000_0000 + 0x100 + 0x30, 0x1111 + 0x100 + 0x40)
        );
    }
}
