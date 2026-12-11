//! x86-64 System V: a `long double` result comes back in `st(0)`.
use std::mem::offset_of;

use super::super::Regs;
use crate::abi::{Piece, PieceTy};
use crate::interp::Rets;
use crate::ir::Sig;

#[repr(C)]
struct Block {
    ints: [u64; 6],
    floats: [u64; 8],
    stack: *const u64,
    words: u64,
    target: u64,
    result: [u8; 16],
}

/// Call through registers and stack words from `regs`, returning `st(0)`'s 10 bytes.
///
/// SAFETY: `addr` is a C function returning an x87 `long double` whose arguments are
/// `regs` (six integer registers, eight SSE registers, then stack slots).
unsafe fn call_raw(addr: u64, regs: &Regs) -> [u8; 16] {
    let mut block = Block {
        ints: [0; 6],
        floats: regs.floats.map(|f| f as u64),
        stack: regs.stack.as_ptr(),
        words: regs.ns as u64,
        target: addr,
        result: [0; 16],
    };

    block.ints.copy_from_slice(&regs.ints[..6]);
    let p: *mut Block = &raw mut block;

    // SAFETY: the sequence restores `rsp`; `r12` (callee-saved) keeps the block address
    // across the call, `r13` the caller's stack pointer.
    unsafe {
        std::arch::asm!(
            "mov r13, rsp",
            "mov rcx, [r12 + {words}]",
            "lea rax, [rcx*8 + 15]",
            "and rax, -16",
            "sub rsp, rax",
            "and rsp, -16",
            "mov rsi, [r12 + {stack}]",
            "xor eax, eax",
            "2:",
            "cmp rax, rcx",
            "jae 3f",
            "mov rdx, [rsi + rax*8]",
            "mov [rsp + rax*8], rdx",
            "inc rax",
            "jmp 2b",
            "3:",
            "movsd xmm0, [r12 + {floats}]",
            "movsd xmm1, [r12 + {floats} + 8]",
            "movsd xmm2, [r12 + {floats} + 16]",
            "movsd xmm3, [r12 + {floats} + 24]",
            "movsd xmm4, [r12 + {floats} + 32]",
            "movsd xmm5, [r12 + {floats} + 40]",
            "movsd xmm6, [r12 + {floats} + 48]",
            "movsd xmm7, [r12 + {floats} + 56]",
            "mov rdi, [r12 + {ints}]",
            "mov rsi, [r12 + {ints} + 8]",
            "mov rdx, [r12 + {ints} + 16]",
            "mov rcx, [r12 + {ints} + 24]",
            "mov r8, [r12 + {ints} + 32]",
            "mov r9, [r12 + {ints} + 40]",
            // Variadic callees read the number of vector registers used from `al`.
            "mov eax, 8",
            "call qword ptr [r12 + {target}]",
            "fstp tbyte ptr [r12 + {result}]",
            "mov rsp, r13",
            words = const offset_of!(Block, words),
            stack = const offset_of!(Block, stack),
            floats = const offset_of!(Block, floats),
            ints = const offset_of!(Block, ints),
            target = const offset_of!(Block, target),
            result = const offset_of!(Block, result),
            in("r12") p,
            out("r13") _,
            clobber_abi("C"),
        );
    }
    block.result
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
    let _ = sig;
    // Only a result in `st(0)` brings a call here on x86-64.
    let Some((size, Some([piece]))) = ret else {
        return Err("unexpected long double call shape".into());
    };

    debug_assert_eq!(piece.ty, PieceTy::X87);
    // SAFETY: as this function's contract.
    let bytes = unsafe { call_raw(addr, regs) };
    let mut value = [0u8; 16];

    value[..10].copy_from_slice(&bytes[..10]);
    // SAFETY: the out-pointer addresses `size` (16) bytes.
    unsafe {
        std::ptr::copy_nonoverlapping(value.as_ptr(), out_ptr as *mut u8, size.min(16) as usize);
    };
    Ok(Rets::default())
}

// The Microsoft x64 convention has no x87 `long double`, so these calls never happen there.
#[cfg(all(test, not(windows)))]
mod tests {
    use super::super::tests::sig;
    use crate::ir::Ty;
    use crate::wide_float::{self, WideFloat};

    /// `(k: s64, x: long double, y: long double) -> long double`, returning `x + y + k` in
    /// `st(0)`; the two x87 arguments are in the caller's stack slots.
    #[unsafe(naked)]
    extern "C" fn x87_sum() {
        std::arch::naked_asm!(
            "fld tbyte ptr [rsp + 8]",
            "fld tbyte ptr [rsp + 24]",
            "faddp st(1), st",
            "mov [rsp - 8], rdi",
            "fild qword ptr [rsp - 8]",
            "faddp st(1), st",
            "ret",
        )
    }

    #[test]
    fn x87_arguments_and_result() {
        let fmt = WideFloat::X87;
        let one = wide_float::from_f64(fmt, 1.0);
        let x = wide_float::arith(
            fmt,
            wide_float::Arith::Div,
            &one,
            &wide_float::from_f64(fmt, 3.0),
        );
        let y = wide_float::from_f64(fmt, 2.0f64.powi(-62));
        let mut out = [0u8; 16];
        let args = [
            5,
            x.as_ptr() as u64,
            y.as_ptr() as u64,
            out.as_mut_ptr() as u64,
        ];
        let signature = sig(Ty::F80, &[false, true, true]);
        let plan = super::super::super::Plan::new(&signature);

        super::super::super::call_with(x87_sum as *const () as u64, &args, &signature, &plan)
            .unwrap();
        let sum = wide_float::arith(fmt, wide_float::Arith::Add, &x, &y);
        let want = wide_float::arith(
            fmt,
            wide_float::Arith::Add,
            &sum,
            &wide_float::from_f64(fmt, 5.0),
        );

        assert_eq!(out, want);
    }
}
