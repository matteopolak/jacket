//! The addresses native code calls: stubs, and the assembly they enter.
//!
//! The first `PER_BLOCK` stubs are part of this program (`built_in`), so only a program with
//! more procedure values than that needs executable memory from the host. Windows needs them there
//! too: `SetUnhandledExceptionFilter` ignores a filter that is not in a loaded program or library.
//!
//! The others are made at run time in blocks of 64 KiB of code followed by 64 KiB of data. Stub `k`
//! of a block (16 bytes) loads its own number and the address of `common` from the same offset in
//! the data half, and jumps. A block is written once, then its code is made executable and its data
//! read-only, so no page is ever writable and executable at once (arm64 macOS refuses that). Blocks
//! are never freed, and a new one is mapped whenever the others are used up.
//!
//! `common` saves the argument registers in a `Frame`, calls `callbacks::dispatch` with it and
//! the stub's number, and returns with the result registers the frame then holds.
#![allow(unsafe_code)]
use std::sync::Mutex;

use crate::interp::host_pages::{self, Access};

/// The argument registers and the stack of a native caller, and the result registers to return
/// with.
#[repr(C)]
pub(super) struct Frame {
    /// The integer argument registers (`x0`-`x7`, or `rdi`-`r9`). Unused on Windows x64,
    /// whose registers are in the slots `stack` addresses.
    pub(super) ints: [u64; 8],
    /// The low halves of the float argument registers.
    pub(super) floats: [u64; 8],
    /// The caller's stack arguments; on Windows x64 the positional slots, registers included.
    pub(super) stack: *const u64,
    /// `AArch64`'s result address register.
    pub(super) x8: u64,
    /// `rax`, `rdx`, or `x0`, `x1`.
    pub(super) out_ints: [u64; 2],
    /// `xmm0`, `xmm1`, or `d0`-`d3` (four for a C struct of floats on arm64).
    pub(super) out_floats: [u64; 4],
}

const STRIDE: usize = 16;

const SPAN: usize = 64 * 1024;

const PER_BLOCK: usize = SPAN / STRIDE;

/// The start of each block made at run time. A static because a stub's address is fixed and may
/// be called from any thread at any time.
static BLOCKS: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// The code of every stub made at run time: all of them are the same bytes.
#[cfg(target_arch = "x86_64")]
#[allow(
    clippy::disallowed_methods,
    reason = "host machine code, always little-endian"
)]
fn stub() -> [u8; STRIDE] {
    let mut code = [0xcc; STRIDE];

    // mov r11, [rip + SPAN - 7]
    code[..3].copy_from_slice(&[0x4c, 0x8b, 0x1d]);
    code[3..7].copy_from_slice(&(SPAN as u32 - 7).to_le_bytes());
    // jmp qword ptr [rip + SPAN + 8 - 13]
    code[7..9].copy_from_slice(&[0xff, 0x25]);
    code[9..13].copy_from_slice(&(SPAN as u32 - 5).to_le_bytes());

    code
}

#[cfg(target_arch = "aarch64")]
#[allow(
    clippy::disallowed_methods,
    reason = "host machine code, always little-endian"
)]
fn stub() -> [u8; STRIDE] {
    let load = |register: u32, offset: usize| 0x5800_0000 | (offset as u32 / 4) << 5 | register;
    let words = [
        load(17, SPAN),     // ldr x17, number
        load(16, SPAN + 4), // ldr x16, common
        0xd61f_0200,        // br x16
        0xd420_0000,        // brk #0
    ];
    let mut code = [0; STRIDE];

    for (bytes, word) in code.as_chunks_mut::<4>().0.iter_mut().zip(words) {
        *bytes = word.to_le_bytes();
    }

    code
}

/// Map and fill the block whose first stub is number `first`.
fn new_block(first: usize) -> Option<usize> {
    let base = host_pages::reserve(2 * SPAN)?;

    if !host_pages::commit(base, 2 * SPAN, Access::ReadWrite) {
        host_pages::release(base, 2 * SPAN);
        return None;
    }

    let code = stub();
    let common = cpu::common as *const () as u64;

    for k in 0..PER_BLOCK {
        // SAFETY: the block is committed read-write and both halves hold `PER_BLOCK` entries.
        unsafe {
            std::ptr::copy_nonoverlapping(code.as_ptr(), (base + k * STRIDE) as *mut u8, STRIDE);
            ((base + SPAN + k * STRIDE) as *mut [u64; 2]).write([(first + k) as u64, common]);
        }
    }

    if !host_pages::make_executable(base, SPAN)
        || !host_pages::protect(base + SPAN, SPAN, Access::Read)
    {
        host_pages::release(base, 2 * SPAN);
        return None;
    }

    Some(base)
}

/// One of the stubs that are part of this program. Each is a function of its own, found through
/// [`BUILT_IN`]: a tool that rewrites the program (BOLT) may move them or put code inside them.
#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
extern "C" fn built_in<const NUMBER: usize>() {
    std::arch::naked_asm!(
        "mov r11d, {number}",
        "jmp {common}",
        number = const NUMBER,
        common = sym cpu::common,
    )
}

/// One of the stubs that are part of this program. Each is a function of its own, found through
/// [`BUILT_IN`]: a tool that rewrites the program (BOLT) may move them or put code inside them.
#[cfg(target_arch = "aarch64")]
#[unsafe(naked)]
extern "C" fn built_in<const NUMBER: usize>() {
    std::arch::naked_asm!(
        "mov w17, #{number}",
        "b {common}",
        number = const NUMBER,
        common = sym cpu::common,
    )
}

type Planes = [[[extern "C" fn(); 16]; 16]; 16];

/// `built_in::<0>` to `built_in::<4095>`, as many as a block made at run time holds.
static BUILT_IN: Planes = {
    macro_rules! row {
        ($base:expr) => {
            row!(@ $base; 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15)
        };
        (@ $base:expr; $($i:literal)*) => {
            [$(built_in::<{ $base + $i }> as extern "C" fn()),*]
        };
    }

    macro_rules! plane {
        ($base:expr) => {
            plane!(@ $base; 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15)
        };
        (@ $base:expr; $($i:literal)*) => {
            [$(row!($base + 16 * $i)),*]
        };
    }

    macro_rules! planes {
        ($($i:literal)*) => {
            [$(plane!(256 * $i)),*]
        };
    }

    planes!(0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15)
};

/// The address of stub `number`, or `None` when the host gives no executable memory.
pub(super) fn address(number: usize) -> Option<u64> {
    let Some(mapped) = number.checked_sub(PER_BLOCK) else {
        return Some(BUILT_IN.as_flattened().as_flattened()[number] as usize as u64);
    };
    let mut blocks = BLOCKS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    while blocks.len() <= mapped / PER_BLOCK {
        let block = new_block((blocks.len() + 1) * PER_BLOCK)?;

        blocks.push(block);
    }

    Some((blocks[mapped / PER_BLOCK] + mapped % PER_BLOCK * STRIDE) as u64)
}

/// Entered from a stub with its number in `r11`, the stack as the caller left it.
#[cfg(all(target_arch = "x86_64", not(windows)))]
mod cpu {
    use std::mem::{offset_of, size_of};

    use super::Frame;
    use crate::interp::native::callbacks::dispatch;

    /// The frame's room, a multiple of 16.
    const ROOM: usize = size_of::<Frame>().next_multiple_of(16);

    #[unsafe(naked)]
    pub(super) extern "C" fn common() {
        std::arch::naked_asm!(
            "push rbp",
            "mov rbp, rsp",
            "sub rsp, {room}",
            "mov [rsp + {ints}], rdi",
            "mov [rsp + {ints} + 8], rsi",
            "mov [rsp + {ints} + 16], rdx",
            "mov [rsp + {ints} + 24], rcx",
            "mov [rsp + {ints} + 32], r8",
            "mov [rsp + {ints} + 40], r9",
            "movsd [rsp + {floats}], xmm0",
            "movsd [rsp + {floats} + 8], xmm1",
            "movsd [rsp + {floats} + 16], xmm2",
            "movsd [rsp + {floats} + 24], xmm3",
            "movsd [rsp + {floats} + 32], xmm4",
            "movsd [rsp + {floats} + 40], xmm5",
            "movsd [rsp + {floats} + 48], xmm6",
            "movsd [rsp + {floats} + 56], xmm7",
            "lea rax, [rbp + 16]",
            "mov [rsp + {stack}], rax",
            "mov rdi, r11",
            "mov rsi, rsp",
            "call {dispatch}",
            "mov rax, [rsp + {out_ints}]",
            "mov rdx, [rsp + {out_ints} + 8]",
            "movsd xmm0, [rsp + {out_floats}]",
            "movsd xmm1, [rsp + {out_floats} + 8]",
            "leave",
            "ret",
            room = const ROOM,
            ints = const offset_of!(Frame, ints),
            floats = const offset_of!(Frame, floats),
            stack = const offset_of!(Frame, stack),
            out_ints = const offset_of!(Frame, out_ints),
            out_floats = const offset_of!(Frame, out_floats),
            dispatch = sym dispatch,
        )
    }
}

/// As the System V `common`. The four argument registers are spilled to the caller's home area,
/// which is contiguous with its stack arguments.
#[cfg(all(target_arch = "x86_64", windows))]
mod cpu {
    use std::mem::{offset_of, size_of};

    use super::Frame;
    use crate::interp::native::callbacks::dispatch;

    /// `dispatch`'s 32-byte home area, then the frame; with the return address, 16-aligned.
    const ROOM: usize = (32 + size_of::<Frame>()).next_multiple_of(16) + 8;

    #[unsafe(naked)]
    pub(super) extern "C" fn common() {
        std::arch::naked_asm!(
            ".seh_proc {name}",
            "mov [rsp + 8], rcx",
            "mov [rsp + 16], rdx",
            "mov [rsp + 24], r8",
            "mov [rsp + 32], r9",
            "sub rsp, {room}",
            ".seh_stackalloc {room}",
            ".seh_endprologue",
            "movsd [rsp + 32 + {floats}], xmm0",
            "movsd [rsp + 32 + {floats} + 8], xmm1",
            "movsd [rsp + 32 + {floats} + 16], xmm2",
            "movsd [rsp + 32 + {floats} + 24], xmm3",
            "lea rax, [rsp + {room} + 8]",
            "mov [rsp + 32 + {stack}], rax",
            "mov rcx, r11",
            "lea rdx, [rsp + 32]",
            "call {dispatch}",
            "mov rax, [rsp + 32 + {out_ints}]",
            "mov rdx, [rsp + 32 + {out_ints} + 8]",
            "movsd xmm0, [rsp + 32 + {out_floats}]",
            "movsd xmm1, [rsp + 32 + {out_floats} + 8]",
            "add rsp, {room}",
            "ret",
            ".seh_endproc",
            name = sym common,
            room = const ROOM,
            floats = const offset_of!(Frame, floats),
            stack = const offset_of!(Frame, stack),
            out_ints = const offset_of!(Frame, out_ints),
            out_floats = const offset_of!(Frame, out_floats),
            dispatch = sym dispatch,
        )
    }
}

/// Entered from a stub with its number in `x17`. `hint #34` is `bti c`. The
/// `.seh` lines give Windows the unwind data, one for each instruction of the prologue and epilogue.
#[cfg(target_arch = "aarch64")]
mod cpu {
    use std::mem::{offset_of, size_of};

    use super::Frame;
    use crate::interp::native::callbacks::dispatch;

    const ROOM: usize = size_of::<Frame>().next_multiple_of(16);

    #[unsafe(naked)]
    pub(super) extern "C" fn common() {
        std::arch::naked_asm!(
            #[cfg(windows)]
            ".seh_proc {name}",
            "hint #34",
            #[cfg(windows)]
            ".seh_nop",
            "stp x29, x30, [sp, #-16]!",
            #[cfg(windows)]
            ".seh_save_fplr_x 16",
            "mov x29, sp",
            #[cfg(windows)]
            ".seh_set_fp",
            "sub sp, sp, #{room}",
            #[cfg(windows)]
            ".seh_stackalloc {room}",
            #[cfg(windows)]
            ".seh_endprologue",
            "stp x0, x1, [sp, #{ints}]",
            "stp x2, x3, [sp, #{ints} + 16]",
            "stp x4, x5, [sp, #{ints} + 32]",
            "stp x6, x7, [sp, #{ints} + 48]",
            "stp d0, d1, [sp, #{floats}]",
            "stp d2, d3, [sp, #{floats} + 16]",
            "stp d4, d5, [sp, #{floats} + 32]",
            "stp d6, d7, [sp, #{floats} + 48]",
            "add x9, x29, #16",
            "str x9, [sp, #{stack}]",
            "str x8, [sp, #{x8}]",
            "mov x0, x17",
            "mov x1, sp",
            "bl {dispatch}",
            "ldp x0, x1, [sp, #{out_ints}]",
            "ldp d0, d1, [sp, #{out_floats}]",
            "ldp d2, d3, [sp, #{out_floats} + 16]",
            #[cfg(windows)]
            ".seh_startepilogue",
            "mov sp, x29",
            #[cfg(windows)]
            ".seh_set_fp",
            "ldp x29, x30, [sp], #16",
            #[cfg(windows)]
            ".seh_save_fplr_x 16",
            #[cfg(windows)]
            ".seh_endepilogue",
            "ret",
            #[cfg(windows)]
            ".seh_endproc",
            #[cfg(windows)]
            name = sym common,
            room = const ROOM,
            ints = const offset_of!(Frame, ints),
            floats = const offset_of!(Frame, floats),
            stack = const offset_of!(Frame, stack),
            x8 = const offset_of!(Frame, x8),
            out_ints = const offset_of!(Frame, out_ints),
            out_floats = const offset_of!(Frame, out_floats),
            dispatch = sym dispatch,
        )
    }
}

#[cfg(all(test, any(target_arch = "x86_64", target_arch = "aarch64")))]
mod tests {
    use super::{PER_BLOCK, STRIDE};

    /// Windows ignores an exception filter that is in no loaded image.
    #[cfg(windows)]
    #[test]
    fn the_first_stubs_are_part_of_this_program() {
        unsafe extern "system" {
            fn RtlPcToFileHeader(pc: *const u8, image: *mut *const u8) -> *const u8;
        }

        for number in [0, PER_BLOCK - 1] {
            let stub = super::address(number).unwrap() as *const u8;
            let mut image = std::ptr::null();

            // SAFETY: a lookup in the loaded images; `image` takes the base address.
            assert!(!unsafe { RtlPcToFileHeader(stub, &raw mut image) }.is_null());
        }
    }

    #[test]
    fn each_stub_has_its_own_address_and_later_ones_are_mapped() {
        let built_in: std::collections::BTreeSet<u64> = (0..PER_BLOCK)
            .map(|number| super::address(number).unwrap())
            .collect();

        assert_eq!(built_in.len(), PER_BLOCK);

        let mapped = super::address(PER_BLOCK).unwrap();

        assert!(!built_in.contains(&mapped));
        assert_eq!(super::address(PER_BLOCK + 1), Some(mapped + STRIDE as u64));
    }

    /// Windows unwinds a function it has no data for as a leaf, which `common` is not: an
    /// exception or a debugger could not get from a callback back to its C caller.
    #[cfg(windows)]
    #[test]
    fn the_entry_the_stubs_jump_to_has_unwind_data() {
        unsafe extern "system" {
            fn RtlLookupFunctionEntry(pc: usize, image: *mut usize, history: *mut u8) -> *const u8;
        }

        let mut image = 0;
        let pc = super::cpu::common as *const () as usize + 8;
        // SAFETY: a lookup in the loaded images' tables; `image` takes the base address.
        let entry = unsafe { RtlLookupFunctionEntry(pc, &raw mut image, std::ptr::null_mut()) };

        assert!(!entry.is_null());
    }
}
