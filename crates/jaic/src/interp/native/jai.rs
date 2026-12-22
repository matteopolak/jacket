//! Calls of a Jai-convention procedure that has more than one result.
//!
//! Arguments are plain C scalars. Results are at most two integers or pointers and two floats
//! (`Compiler::results_in_memory` passes the rest through out-pointers, which are parameters),
//! each in the next result register of its class: `rax`, `rdx` and `xmm0`, `xmm1` on x86-64,
//! `x0`, `x1` and `d0`, `d1` on arm64. No C prototype returns, say, two integers and a float,
//! so the call is made by hand.
#![allow(unsafe_code)]
#![cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
use super::{PACKED_STACK, Regs};
use crate::abi::Arch;
use crate::interp::Rets;
use crate::ir::{Sig, Ty};
use crate::layout::DataLayout;

/// `bits` as a value of `ty` holds them: nothing above its width.
pub(super) fn narrow(ty: Ty, bits: u64) -> u64 {
    match ty {
        Ty::I8 => bits & 0xff,
        Ty::I16 => bits & 0xffff,
        Ty::I32 | Ty::F32 => bits & 0xffff_ffff,
        _ => bits,
    }
}

/// What the call sequences read and write.
#[repr(C)]
struct Block {
    /// The integer argument registers; on Windows x64 the four positional ones.
    ints: [u64; 8],
    floats: [u64; 8],
    stack: *const u64,
    words: u64,
    target: u64,
    out_ints: [u64; 2],
    out_floats: [u64; 2],
}

/// Call the Jai-convention procedure at `addr`, which has several results.
pub(super) fn call(arch: Arch, addr: u64, args: &[u64], sig: &Sig) -> Result<Rets, String> {
    let params = |i: usize| sig.params.get(i).copied().unwrap_or(Ty::I64);
    let mut block = Block {
        ints: [0; 8],
        floats: [0; 8],
        stack: std::ptr::null(),
        words: 0,
        target: addr,
        out_ints: [0; 2],
        out_floats: [0; 2],
    };
    // Kept until the call returns.
    let mut regs = Regs::new(false);

    if arch == Arch::Win64 {
        // Positional: each of the first four is in both register files.
        let registers = args.len().min(4);

        block.ints[..registers].copy_from_slice(&args[..registers]);
        block.floats[..registers].copy_from_slice(&args[..registers]);

        if args.len() > 4 {
            block.stack = args[4..].as_ptr();
            block.words = args.len() as u64 - 4;
        }
    } else {
        let host = DataLayout::host();

        for (i, &a) in args.iter().enumerate() {
            let ty = params(i);
            let full = if ty.is_float() {
                regs.nf == 8
            } else {
                regs.ni == regs.int_avail
            };

            if full && PACKED_STACK && ty.size(&host) < 8 {
                regs.packed(a, ty.size(&host) as usize)?;
            } else if ty.is_float() {
                regs.float(a)?;
            } else {
                regs.int(a)?;
            }
        }

        block.ints = regs.ints;
        block.floats = regs.floats.map(|f| f as u64);
        block.stack = regs.stack.as_ptr();
        block.words = regs.ns as u64;
    }

    // SAFETY: the program declared `addr` as a procedure of `sig`, and the block holds its
    // arguments where that signature's caller puts them.
    unsafe { sequence(&mut block) };
    let (mut ni, mut nf) = (0, 0);
    let rets: Vec<u64> = sig
        .returns
        .iter()
        .map(|&t| {
            if t.is_float() {
                nf += 1;
                narrow(t, block.out_floats[nf - 1])
            } else {
                ni += 1;
                narrow(t, block.out_ints[ni - 1])
            }
        })
        .collect();

    Ok(Rets::from(rets))
}

/// Load the registers and stack words from `block`, call, and store the result registers.
///
/// SAFETY: `block.target` is a procedure whose arguments `block` holds.
#[cfg(all(target_arch = "x86_64", not(windows)))]
unsafe fn sequence(block: &mut Block) {
    use std::mem::offset_of;

    let p: *mut Block = block;

    // SAFETY: the sequence restores `rsp`; `r12` (callee-saved) keeps the block address
    // across the call, `r13` the caller's stack pointer. The x87 stack is left empty.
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
            "call qword ptr [r12 + {target}]",
            "mov [r12 + {out_ints}], rax",
            "mov [r12 + {out_ints} + 8], rdx",
            "movsd [r12 + {out_floats}], xmm0",
            "movsd [r12 + {out_floats} + 8], xmm1",
            "mov rsp, r13",
            words = const offset_of!(Block, words),
            stack = const offset_of!(Block, stack),
            floats = const offset_of!(Block, floats),
            ints = const offset_of!(Block, ints),
            target = const offset_of!(Block, target),
            out_ints = const offset_of!(Block, out_ints),
            out_floats = const offset_of!(Block, out_floats),
            in("r12") p,
            out("r13") _,
            clobber_abi("C"),
        );
    }
}

/// As above for Microsoft x64: four positional registers, each in both files, 32 bytes of home
/// space, then the stack words.
#[cfg(all(target_arch = "x86_64", windows))]
unsafe fn sequence(block: &mut Block) {
    use std::mem::offset_of;

    let p: *mut Block = block;

    // SAFETY: as the System V sequence.
    unsafe {
        std::arch::asm!(
            "mov r13, rsp",
            "mov rcx, [r12 + {words}]",
            "lea rax, [rcx*8 + 32 + 15]",
            "and rax, -16",
            "sub rsp, rax",
            "and rsp, -16",
            "mov rdx, [r12 + {stack}]",
            "xor eax, eax",
            "2:",
            "cmp rax, rcx",
            "jae 3f",
            "mov r8, [rdx + rax*8]",
            "mov [rsp + rax*8 + 32], r8",
            "inc rax",
            "jmp 2b",
            "3:",
            "movsd xmm0, [r12 + {floats}]",
            "movsd xmm1, [r12 + {floats} + 8]",
            "movsd xmm2, [r12 + {floats} + 16]",
            "movsd xmm3, [r12 + {floats} + 24]",
            "mov rcx, [r12 + {ints}]",
            "mov rdx, [r12 + {ints} + 8]",
            "mov r8, [r12 + {ints} + 16]",
            "mov r9, [r12 + {ints} + 24]",
            "call qword ptr [r12 + {target}]",
            "mov [r12 + {out_ints}], rax",
            "mov [r12 + {out_ints} + 8], rdx",
            "movsd [r12 + {out_floats}], xmm0",
            "movsd [r12 + {out_floats} + 8], xmm1",
            "mov rsp, r13",
            words = const offset_of!(Block, words),
            stack = const offset_of!(Block, stack),
            floats = const offset_of!(Block, floats),
            ints = const offset_of!(Block, ints),
            target = const offset_of!(Block, target),
            out_ints = const offset_of!(Block, out_ints),
            out_floats = const offset_of!(Block, out_floats),
            in("r12") p,
            out("r13") _,
            clobber_abi("C"),
        );
    }
}

#[cfg(target_arch = "aarch64")]
unsafe fn sequence(block: &mut Block) {
    use std::mem::offset_of;

    let p: *mut Block = block;

    // SAFETY: the sequence restores `sp`; `x21` (callee-saved) keeps the block address across
    // the call, `x22` the caller's stack pointer.
    unsafe {
        std::arch::asm!(
            "mov x22, sp",
            "ldr x10, [x21, #{words}]",
            "lsl x11, x10, #3",
            "add x11, x11, #15",
            "and x11, x11, #-16",
            "sub x11, x22, x11",
            "mov sp, x11",
            "ldr x12, [x21, #{stack}]",
            "mov x9, #0",
            "2:",
            "cmp x9, x10",
            "b.hs 3f",
            "ldr x13, [x12, x9, lsl #3]",
            "str x13, [x11, x9, lsl #3]",
            "add x9, x9, #1",
            "b 2b",
            "3:",
            "ldp d0, d1, [x21, #{floats}]",
            "ldp d2, d3, [x21, #{floats} + 16]",
            "ldp d4, d5, [x21, #{floats} + 32]",
            "ldp d6, d7, [x21, #{floats} + 48]",
            "ldr x16, [x21, #{target}]",
            "ldp x0, x1, [x21, #{ints}]",
            "ldp x2, x3, [x21, #{ints} + 16]",
            "ldp x4, x5, [x21, #{ints} + 32]",
            "ldp x6, x7, [x21, #{ints} + 48]",
            "blr x16",
            "stp x0, x1, [x21, #{out_ints}]",
            "stp d0, d1, [x21, #{out_floats}]",
            "mov sp, x22",
            words = const offset_of!(Block, words),
            stack = const offset_of!(Block, stack),
            floats = const offset_of!(Block, floats),
            ints = const offset_of!(Block, ints),
            target = const offset_of!(Block, target),
            out_ints = const offset_of!(Block, out_ints),
            out_floats = const offset_of!(Block, out_floats),
            in("x21") p,
            out("x22") _,
            clobber_abi("C"),
        );
    }
}
