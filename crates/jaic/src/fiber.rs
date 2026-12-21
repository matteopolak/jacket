//! The stack-switching code behind fibers (`crates/jaic/src/interp/mod.rs`).
//!
//! A fiber's saved state is a [`Context`] (`Fiber_Context` in `stdlib/Extensions/Io/fiber_context.jai`):
//! the stack pointer, with the callee-saved registers pushed on that stack, plus the stack bounds
//! that Windows keeps in the thread information block. Two routines, written once per CPU and
//! calling convention (`fiber/<cpu>-<abi>.s`), do all of it:
//!
//! - `jaic_fiber_switch(from, to)` pushes the callee-saved registers, stores the stack pointer in
//!   `from`, loads it from `to`, pops the registers it finds there and returns on the new stack;
//! - `jaic_fiber_prepare(top, entry, arg) -> sp` lays out the frame a switch pops for a new fiber, so
//!   the first switch to it calls `entry(arg)` on the stack that ends at `top`. `entry` never returns.
//!
//! The same text serves the LLVM backend, which puts it into every module that switches fibers (as
//! module assembly with local symbols: each object file has its own copy), and the interpreter,
//! which assembles it into `jaic` itself and runs its own interpretation state on separate native
//! stacks (`interp/fibers.rs`).
//!
//! The routine files call two assembler macros that a small prelude defines per use: `fiber_symbol`
//! (defines a routine's label: with the Mach-O underscore, and exported only in the host copy) and,
//! for `AArch64`, `fiber_save_tib` / `fiber_load_tib` (the Windows stack bounds; empty elsewhere).
//! The trampoline label has no local-label prefix, so one text serves ELF, Mach-O and COFF.
//!
//! ## The shared assembly
//!
//! The same assembly text is used twice:
//!
//! - inside `jaic`, assembled with `global_asm!` for the interpreter's native stacks (`fiber::host`);
//! - inside every compiled program, pasted into the LLVM module as module-level asm (`fiber::module_asm`), for every target the backend supports, including ones `jaic` itself isn't built for.
//!
//! Compiled programs contain no Rust, so a coroutine crate can't supply the switch routine. The caller also owns the stack and the context (which carries Windows stack bounds), which crates don't allow.
//!
//! powerpc64 is big-endian `ELFv1`, where a function's address is that of a descriptor in `.opd`. `powerpc64-elfv1.s` defines the code under the dotted names and a descriptor under each plain name. The first switch to a new fiber calls its entry through the descriptor `jaic_fiber_prepare` was given, so `entry` must be a Jai procedure's address. `lld` refuses `ELFv1`, so link powerpc64 programs with GNU `ld` (`tools/dev/linux_x64.sh`).
//!
//! ## Adding a target
//!
//! A new target needs a `.s` file and a case in `module_asm` and `host`. Keep the `Context` offsets (0, 8, 16, 24) in sync with the assembly. Tests: `fiber::tests`, `crates/jaic-llvm/tests/fiber_asm.rs`. Interpreter fiber stack sizes are constants in `interp/fibers.rs`.

/// What the routines save per fiber. The layout is `Fiber_Context`'s.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Context {
    /// The stack pointer while the fiber is not running.
    pub sp: u64,
    /// Lowest address of the stack (Windows `StackLimit`).
    pub stack_low: u64,
    /// One past the highest address (Windows `StackBase`).
    pub stack_high: u64,
    /// Windows `DeallocationStack`.
    pub stack_dealloc: u64,
}

/// Byte offsets of `Context`'s fields in a program whose pointers are `pointer_size` bytes
/// (`Fiber_Context` holds four pointers).
pub const fn offsets(pointer_size: u8) -> FieldOffsets {
    let step = pointer_size as u64;

    FieldOffsets {
        sp: 0,
        stack_low: step,
        stack_high: 2 * step,
        stack_dealloc: 3 * step,
    }
}

/// Where `Fiber_Context` keeps each field.
#[derive(Clone, Copy, Debug)]
pub struct FieldOffsets {
    /// Offset of `Context::sp`.
    pub sp: u64,
    /// Offset of `Context::stack_low`.
    pub stack_low: u64,
    /// Offset of `Context::stack_high`.
    pub stack_high: u64,
    /// Offset of `Context::stack_dealloc`.
    pub stack_dealloc: u64,
}

/// The symbols the assembly defines (without the Mach-O underscore).
pub const SWITCH: &str = "jaic_fiber_switch";

/// Name of the assembly routine that prepares a new fiber's context to start running a procedure.
pub const PREPARE: &str = "jaic_fiber_prepare";

/// The ELF note that keeps the linker from making the stack executable.
const ELF_NOTE: &str = include_str!("fiber/gnu-stack-note.s");

/// The text for `arch`, to put into a module that switches fibers: the symbols are local to the
/// module, so every object file of a program may carry a copy. `macho` selects the Mach-O symbol
/// prefix; `windows` and `macho` otherwise pick the object format by the architecture.
pub fn module_asm(arch: crate::abi::Arch, macho: bool) -> Option<String> {
    let symbols = if macho {
        include_str!("fiber/symbols-local-macho.s")
    } else {
        include_str!("fiber/symbols-local.s")
    };

    routines(arch, symbols, macho)
}

/// The routines for `arch` after the `symbols` prelude.
fn routines(arch: crate::abi::Arch, symbols: &str, macho: bool) -> Option<String> {
    use crate::abi::Arch;
    let no_tib = include_str!("fiber/aarch64-no-tib.s");
    let (tib, routines, elf) = match arch {
        Arch::X86_64 => ("", include_str!("fiber/x86_64-sysv.s"), !macho),
        Arch::Win64 => ("", include_str!("fiber/x86_64-win64.s"), false),
        Arch::Aarch64 => (no_tib, include_str!("fiber/aarch64-aapcs64.s"), !macho),
        Arch::Win64Arm => (
            include_str!("fiber/aarch64-win64-tib.s"),
            include_str!("fiber/aarch64-aapcs64.s"),
            false,
        ),
        Arch::X86 => ("", include_str!("fiber/i386-sysv.s"), !macho),
        Arch::Arm32 => ("", include_str!("fiber/arm-aapcs32.s"), !macho),
        Arch::S390x => ("", include_str!("fiber/s390x-elf.s"), true),
        Arch::PowerPc64 => ("", include_str!("fiber/powerpc64-elfv1.s"), true),
        // No fiber switch for these yet: `fibers` is refused on them.
        Arch::Wasm | Arch::Avr => return None,
    };
    let note = if elf {
        ELF_NOTE
    } else {
        ""
    };

    Some(format!("{symbols}{tib}{routines}{note}"))
}

/// The routines as machine code, for a backend with no assembler (Cranelift): the System V
/// x86-64, Microsoft x64 and AAPCS64 (no thread information block) text of `fiber/`, assembled. A routine's
/// bytes are position-independent; `prepare`'s include the trampoline it points the new frame
/// at. The `host` test checks them against the text the host assembles.
pub mod code {
    /// `jaic_fiber_switch` of `fiber/x86_64-sysv.s`.
    pub const X86_64_SWITCH: [u8; 27] = [
        0x55, // pushq %rbp
        0x53, // pushq %rbx
        0x41, 0x54, // pushq %r12
        0x41, 0x55, // pushq %r13
        0x41, 0x56, // pushq %r14
        0x41, 0x57, // pushq %r15
        0x48, 0x89, 0x27, // movq %rsp, (%rdi)
        0x48, 0x8b, 0x26, // movq (%rsi), %rsp
        0x41, 0x5f, // popq %r15
        0x41, 0x5e, // popq %r14
        0x41, 0x5d, // popq %r13
        0x41, 0x5c, // popq %r12
        0x5b, // popq %rbx
        0x5d, // popq %rbp
        0xc3, // ret
    ];

    /// `jaic_fiber_prepare` of `fiber/x86_64-sysv.s`, padded to 16 bytes, then the trampoline.
    pub const X86_64_PREPARE: [u8; 72] = [
        0x48, 0x83, 0xe7, 0xf0, // andq $-16, %rdi
        0x48, 0x8d, 0x05, 0x35, 0x00, 0x00, 0x00, // leaq trampoline(%rip), %rax
        0x48, 0x89, 0x47, 0xf8, // movq %rax, -8(%rdi)
        0x48, 0xc7, 0x47, 0xf0, 0x00, 0x00, 0x00, 0x00, // movq $0, -16(%rdi)
        0x48, 0xc7, 0x47, 0xe8, 0x00, 0x00, 0x00, 0x00, // movq $0, -24(%rdi)
        0x48, 0x89, 0x77, 0xe0, // movq %rsi, -32(%rdi)
        0x48, 0x89, 0x57, 0xd8, // movq %rdx, -40(%rdi)
        0x48, 0xc7, 0x47, 0xd0, 0x00, 0x00, 0x00, 0x00, // movq $0, -48(%rdi)
        0x48, 0xc7, 0x47, 0xc8, 0x00, 0x00, 0x00, 0x00, // movq $0, -56(%rdi)
        0x48, 0x8d, 0x47, 0xc8, // leaq -56(%rdi), %rax
        0xc3, // ret
        0x0f, 0x1f, 0x40, 0x00, // nopl (%rax)
        0x4c, 0x89, 0xef, // trampoline: movq %r13, %rdi
        0x41, 0xff, 0xd4, // callq *%r12
        0x0f, 0x0b, // ud2
    ];

    /// `jaic_fiber_switch` of `fiber/x86_64-win64.s`.
    pub const WIN64_SWITCH: [u8; 249] = [
        0x55, // pushq %rbp
        0x53, // pushq %rbx
        0x57, // pushq %rdi
        0x56, // pushq %rsi
        0x41, 0x54, // pushq %r12
        0x41, 0x55, // pushq %r13
        0x41, 0x56, // pushq %r14
        0x41, 0x57, // pushq %r15
        0x48, 0x81, 0xec, 0xa8, 0x00, 0x00, 0x00, // subq $0xa8, %rsp
        0x0f, 0x11, 0x34, 0x24, // movups %xmm6, (%rsp)
        0x0f, 0x11, 0x7c, 0x24, 0x10, // movups %xmm7, 0x10(%rsp)
        0x44, 0x0f, 0x11, 0x44, 0x24, 0x20, // movups %xmm8, 0x20(%rsp)
        0x44, 0x0f, 0x11, 0x4c, 0x24, 0x30, // movups %xmm9, 0x30(%rsp)
        0x44, 0x0f, 0x11, 0x54, 0x24, 0x40, // movups %xmm10, 0x40(%rsp)
        0x44, 0x0f, 0x11, 0x5c, 0x24, 0x50, // movups %xmm11, 0x50(%rsp)
        0x44, 0x0f, 0x11, 0x64, 0x24, 0x60, // movups %xmm12, 0x60(%rsp)
        0x44, 0x0f, 0x11, 0x6c, 0x24, 0x70, // movups %xmm13, 0x70(%rsp)
        0x44, 0x0f, 0x11, 0xb4, 0x24, 0x80, 0x00, 0x00, 0x00, // movups %xmm14, 0x80(%rsp)
        0x44, 0x0f, 0x11, 0xbc, 0x24, 0x90, 0x00, 0x00, 0x00, // movups %xmm15, 0x90(%rsp)
        0x65, 0x48, 0x8b, 0x04, 0x25, 0x08, 0x00, 0x00, 0x00, // movq %gs:0x8, %rax
        0x48, 0x89, 0x41, 0x10, // movq %rax, 0x10(%rcx)
        0x65, 0x48, 0x8b, 0x04, 0x25, 0x10, 0x00, 0x00, 0x00, // movq %gs:0x10, %rax
        0x48, 0x89, 0x41, 0x08, // movq %rax, 0x8(%rcx)
        0x65, 0x48, 0x8b, 0x04, 0x25, 0x78, 0x14, 0x00, 0x00, // movq %gs:0x1478, %rax
        0x48, 0x89, 0x41, 0x18, // movq %rax, 0x18(%rcx)
        0x48, 0x89, 0x21, // movq %rsp, (%rcx)
        0x48, 0x8b, 0x22, // movq (%rdx), %rsp
        0x48, 0x8b, 0x42, 0x10, // movq 0x10(%rdx), %rax
        0x65, 0x48, 0x89, 0x04, 0x25, 0x08, 0x00, 0x00, 0x00, // movq %rax, %gs:0x8
        0x48, 0x8b, 0x42, 0x08, // movq 0x8(%rdx), %rax
        0x65, 0x48, 0x89, 0x04, 0x25, 0x10, 0x00, 0x00, 0x00, // movq %rax, %gs:0x10
        0x48, 0x8b, 0x42, 0x18, // movq 0x18(%rdx), %rax
        0x65, 0x48, 0x89, 0x04, 0x25, 0x78, 0x14, 0x00, 0x00, // movq %rax, %gs:0x1478
        0x0f, 0x10, 0x34, 0x24, // movups (%rsp), %xmm6
        0x0f, 0x10, 0x7c, 0x24, 0x10, // movups 0x10(%rsp), %xmm7
        0x44, 0x0f, 0x10, 0x44, 0x24, 0x20, // movups 0x20(%rsp), %xmm8
        0x44, 0x0f, 0x10, 0x4c, 0x24, 0x30, // movups 0x30(%rsp), %xmm9
        0x44, 0x0f, 0x10, 0x54, 0x24, 0x40, // movups 0x40(%rsp), %xmm10
        0x44, 0x0f, 0x10, 0x5c, 0x24, 0x50, // movups 0x50(%rsp), %xmm11
        0x44, 0x0f, 0x10, 0x64, 0x24, 0x60, // movups 0x60(%rsp), %xmm12
        0x44, 0x0f, 0x10, 0x6c, 0x24, 0x70, // movups 0x70(%rsp), %xmm13
        0x44, 0x0f, 0x10, 0xb4, 0x24, 0x80, 0x00, 0x00, 0x00, // movups 0x80(%rsp), %xmm14
        0x44, 0x0f, 0x10, 0xbc, 0x24, 0x90, 0x00, 0x00, 0x00, // movups 0x90(%rsp), %xmm15
        0x48, 0x81, 0xc4, 0xa8, 0x00, 0x00, 0x00, // addq $0xa8, %rsp
        0x41, 0x5f, // popq %r15
        0x41, 0x5e, // popq %r14
        0x41, 0x5d, // popq %r13
        0x41, 0x5c, // popq %r12
        0x5e, // popq %rsi
        0x5f, // popq %rdi
        0x5b, // popq %rbx
        0x5d, // popq %rbp
        0xc3, // retq
    ];

    /// `jaic_fiber_prepare` of `fiber/x86_64-win64.s`, padded to 16 bytes, then the trampoline.
    pub const WIN64_PREPARE: [u8; 92] = [
        0x48, 0x83, 0xe1, 0xf0, // andq $-0x10, %rcx
        0x48, 0x8d, 0x05, 0x45, 0x00, 0x00, 0x00, // leaq 0x45(%rip), %rax
        0x48, 0x89, 0x41, 0xf8, // movq %rax, -0x8(%rcx)
        0x48, 0xc7, 0x41, 0xf0, 0x00, 0x00, 0x00, 0x00, // movq $0x0, -0x10(%rcx)
        0x48, 0xc7, 0x41, 0xe8, 0x00, 0x00, 0x00, 0x00, // movq $0x0, -0x18(%rcx)
        0x48, 0xc7, 0x41, 0xe0, 0x00, 0x00, 0x00, 0x00, // movq $0x0, -0x20(%rcx)
        0x48, 0xc7, 0x41, 0xd8, 0x00, 0x00, 0x00, 0x00, // movq $0x0, -0x28(%rcx)
        0x48, 0x89, 0x51, 0xd0, // movq %rdx, -0x30(%rcx)
        0x4c, 0x89, 0x41, 0xc8, // movq %r8, -0x38(%rcx)
        0x48, 0xc7, 0x41, 0xc0, 0x00, 0x00, 0x00, 0x00, // movq $0x0, -0x40(%rcx)
        0x48, 0xc7, 0x41, 0xb8, 0x00, 0x00, 0x00, 0x00, // movq $0x0, -0x48(%rcx)
        0x48, 0x8d, 0x81, 0x10, 0xff, 0xff, 0xff, // leaq -0xf0(%rcx), %rax
        0xc3, // retq
        0x90, // nop
        0x4c, 0x89, 0xe9, // trampoline: movq %r13, %rcx
        0x48, 0x83, 0xec, 0x20, // subq $0x20, %rsp
        0x41, 0xff, 0xd4, // callq *%r12
        0x0f, 0x0b, // ud2
    ];

    /// `jaic_fiber_switch` of `fiber/aarch64-aapcs64.s`.
    pub const AARCH64_SWITCH: [u8; 108] = [
        0xff, 0x83, 0x02, 0xd1, // sub sp, sp, #160
        0xf3, 0x53, 0x00, 0xa9, // stp x19, x20, [sp, #0]
        0xf5, 0x5b, 0x01, 0xa9, // stp x21, x22, [sp, #16]
        0xf7, 0x63, 0x02, 0xa9, // stp x23, x24, [sp, #32]
        0xf9, 0x6b, 0x03, 0xa9, // stp x25, x26, [sp, #48]
        0xfb, 0x73, 0x04, 0xa9, // stp x27, x28, [sp, #64]
        0xfd, 0x7b, 0x05, 0xa9, // stp x29, x30, [sp, #80]
        0xe8, 0x27, 0x06, 0x6d, // stp d8, d9, [sp, #96]
        0xea, 0x2f, 0x07, 0x6d, // stp d10, d11, [sp, #112]
        0xec, 0x37, 0x08, 0x6d, // stp d12, d13, [sp, #128]
        0xee, 0x3f, 0x09, 0x6d, // stp d14, d15, [sp, #144]
        0xe9, 0x03, 0x00, 0x91, // mov x9, sp
        0x09, 0x00, 0x00, 0xf9, // str x9, [x0]
        0x29, 0x00, 0x40, 0xf9, // ldr x9, [x1]
        0x3f, 0x01, 0x00, 0x91, // mov sp, x9
        0xf3, 0x53, 0x40, 0xa9, // ldp x19, x20, [sp, #0]
        0xf5, 0x5b, 0x41, 0xa9, // ldp x21, x22, [sp, #16]
        0xf7, 0x63, 0x42, 0xa9, // ldp x23, x24, [sp, #32]
        0xf9, 0x6b, 0x43, 0xa9, // ldp x25, x26, [sp, #48]
        0xfb, 0x73, 0x44, 0xa9, // ldp x27, x28, [sp, #64]
        0xfd, 0x7b, 0x45, 0xa9, // ldp x29, x30, [sp, #80]
        0xe8, 0x27, 0x46, 0x6d, // ldp d8, d9, [sp, #96]
        0xea, 0x2f, 0x47, 0x6d, // ldp d10, d11, [sp, #112]
        0xec, 0x37, 0x48, 0x6d, // ldp d12, d13, [sp, #128]
        0xee, 0x3f, 0x49, 0x6d, // ldp d14, d15, [sp, #144]
        0xff, 0x83, 0x02, 0x91, // add sp, sp, #160
        0xc0, 0x03, 0x5f, 0xd6, // ret
    ];

    /// `jaic_fiber_switch` of `fiber/aarch64-aapcs64.s` with the Windows thread environment block
    /// macros of `fiber/aarch64-win64-tib.s` (`jaic_fiber_prepare` is `AARCH64_PREPARE`: it
    /// touches no thread state).
    pub const AARCH64_WIN_SWITCH: [u8; 164] = [
        0xff, 0x83, 0x02, 0xd1, // sub sp, sp, #0xa0
        0xf3, 0x53, 0x00, 0xa9, // stp x19, x20, [sp]
        0xf5, 0x5b, 0x01, 0xa9, // stp x21, x22, [sp, #0x10]
        0xf7, 0x63, 0x02, 0xa9, // stp x23, x24, [sp, #0x20]
        0xf9, 0x6b, 0x03, 0xa9, // stp x25, x26, [sp, #0x30]
        0xfb, 0x73, 0x04, 0xa9, // stp x27, x28, [sp, #0x40]
        0xfd, 0x7b, 0x05, 0xa9, // stp x29, x30, [sp, #0x50]
        0xe8, 0x27, 0x06, 0x6d, // stp d8, d9, [sp, #0x60]
        0xea, 0x2f, 0x07, 0x6d, // stp d10, d11, [sp, #0x70]
        0xec, 0x37, 0x08, 0x6d, // stp d12, d13, [sp, #0x80]
        0xee, 0x3f, 0x09, 0x6d, // stp d14, d15, [sp, #0x90]
        0x4a, 0x06, 0x40, 0xf9, // ldr x10, [x18, #0x8]
        0x0a, 0x08, 0x00, 0xf9, // str x10, [x0, #0x10]
        0x4a, 0x0a, 0x40, 0xf9, // ldr x10, [x18, #0x10]
        0x0a, 0x04, 0x00, 0xf9, // str x10, [x0, #0x8]
        0x0b, 0x8f, 0x82, 0xd2, // mov x11, #0x1478
        0x4a, 0x6a, 0x6b, 0xf8, // ldr x10, [x18, x11]
        0x0a, 0x0c, 0x00, 0xf9, // str x10, [x0, #0x18]
        0xe9, 0x03, 0x00, 0x91, // mov x9, sp
        0x09, 0x00, 0x00, 0xf9, // str x9, [x0]
        0x29, 0x00, 0x40, 0xf9, // ldr x9, [x1]
        0x3f, 0x01, 0x00, 0x91, // mov sp, x9
        0x2a, 0x08, 0x40, 0xf9, // ldr x10, [x1, #0x10]
        0x4a, 0x06, 0x00, 0xf9, // str x10, [x18, #0x8]
        0x2a, 0x04, 0x40, 0xf9, // ldr x10, [x1, #0x8]
        0x4a, 0x0a, 0x00, 0xf9, // str x10, [x18, #0x10]
        0x0b, 0x8f, 0x82, 0xd2, // mov x11, #0x1478
        0x2a, 0x0c, 0x40, 0xf9, // ldr x10, [x1, #0x18]
        0x4a, 0x6a, 0x2b, 0xf8, // str x10, [x18, x11]
        0xf3, 0x53, 0x40, 0xa9, // ldp x19, x20, [sp]
        0xf5, 0x5b, 0x41, 0xa9, // ldp x21, x22, [sp, #0x10]
        0xf7, 0x63, 0x42, 0xa9, // ldp x23, x24, [sp, #0x20]
        0xf9, 0x6b, 0x43, 0xa9, // ldp x25, x26, [sp, #0x30]
        0xfb, 0x73, 0x44, 0xa9, // ldp x27, x28, [sp, #0x40]
        0xfd, 0x7b, 0x45, 0xa9, // ldp x29, x30, [sp, #0x50]
        0xe8, 0x27, 0x46, 0x6d, // ldp d8, d9, [sp, #0x60]
        0xea, 0x2f, 0x47, 0x6d, // ldp d10, d11, [sp, #0x70]
        0xec, 0x37, 0x48, 0x6d, // ldp d12, d13, [sp, #0x80]
        0xee, 0x3f, 0x49, 0x6d, // ldp d14, d15, [sp, #0x90]
        0xff, 0x83, 0x02, 0x91, // add sp, sp, #0xa0
        0xc0, 0x03, 0x5f, 0xd6, // ret
    ];

    /// `jaic_fiber_prepare` of `fiber/aarch64-aapcs64.s`, then the trampoline.
    pub const AARCH64_PREPARE: [u8; 68] = [
        0x00, 0xec, 0x7c, 0x92, // and x0, x0, #0xfffffffffffffff0
        0x00, 0x80, 0x02, 0xd1, // sub x0, x0, #160
        0x1f, 0x7c, 0x01, 0xa9, // stp xzr, xzr, [x0, #16]
        0x1f, 0x7c, 0x02, 0xa9, // stp xzr, xzr, [x0, #32]
        0x1f, 0x7c, 0x03, 0xa9, // stp xzr, xzr, [x0, #48]
        0x1f, 0x7c, 0x04, 0xa9, // stp xzr, xzr, [x0, #64]
        0x1f, 0x7c, 0x06, 0xa9, // stp xzr, xzr, [x0, #96]
        0x1f, 0x7c, 0x07, 0xa9, // stp xzr, xzr, [x0, #112]
        0x1f, 0x7c, 0x08, 0xa9, // stp xzr, xzr, [x0, #128]
        0x1f, 0x7c, 0x09, 0xa9, // stp xzr, xzr, [x0, #144]
        0x01, 0x08, 0x00, 0xa9, // stp x1, x2, [x0, #0]
        0x69, 0x00, 0x00, 0x10, // adr x9, trampoline
        0x1f, 0x24, 0x05, 0xa9, // stp xzr, x9, [x0, #80]
        0xc0, 0x03, 0x5f, 0xd6, // ret
        0xe0, 0x03, 0x14, 0xaa, // trampoline: mov x0, x20
        0x60, 0x02, 0x3f, 0xd6, // blr x19
        0x00, 0x00, 0x20, 0xd4, // brk #0
    ];
}

/// The routines linked into `jaic` for the interpreter (the host's own architecture only).
#[allow(unsafe_code)]
#[cfg(all(
    not(target_arch = "wasm32"),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
pub mod host {
    use super::Context;

    #[cfg(all(target_arch = "x86_64", target_os = "macos"))]
    std::arch::global_asm!(
        include_str!("fiber/symbols-host-macho.s"),
        include_str!("fiber/x86_64-sysv.s"),
        options(att_syntax)
    );

    #[cfg(all(target_arch = "x86_64", unix, not(target_os = "macos")))]
    std::arch::global_asm!(
        include_str!("fiber/symbols-host.s"),
        include_str!("fiber/x86_64-sysv.s"),
        include_str!("fiber/gnu-stack-note.s"),
        options(att_syntax)
    );

    #[cfg(all(target_arch = "x86_64", windows))]
    std::arch::global_asm!(
        include_str!("fiber/symbols-host.s"),
        include_str!("fiber/x86_64-win64.s"),
        options(att_syntax)
    );

    #[cfg(all(target_arch = "aarch64", target_os = "macos"))]
    std::arch::global_asm!(
        include_str!("fiber/symbols-host-macho.s"),
        include_str!("fiber/aarch64-no-tib.s"),
        include_str!("fiber/aarch64-aapcs64.s"),
    );

    #[cfg(all(target_arch = "aarch64", unix, not(target_os = "macos")))]
    std::arch::global_asm!(
        include_str!("fiber/symbols-host.s"),
        include_str!("fiber/aarch64-no-tib.s"),
        include_str!("fiber/aarch64-aapcs64.s"),
        include_str!("fiber/gnu-stack-note.s"),
    );

    #[cfg(all(target_arch = "aarch64", windows))]
    std::arch::global_asm!(
        include_str!("fiber/symbols-host.s"),
        include_str!("fiber/aarch64-win64-tib.s"),
        include_str!("fiber/aarch64-aapcs64.s"),
    );

    unsafe extern "C" {
        /// Save the running fiber into `from` and run `to`; returns when something switches back.
        pub fn jaic_fiber_switch(from: *mut Context, to: *mut Context);

        /// The stack pointer to store in a `Context` so the first switch to it calls `entry(arg)`
        /// on the stack ending at `top`.
        pub fn jaic_fiber_prepare(top: u64, entry: extern "C" fn(u64) -> !, arg: u64) -> u64;
    }
}

#[cfg(all(
    test,
    not(target_arch = "wasm32"),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
#[allow(unsafe_code)]
mod tests {
    use std::sync::atomic::{AtomicPtr, AtomicU64, Ordering};

    use super::{Context, host};

    static MAIN: AtomicPtr<Context> = AtomicPtr::new(std::ptr::null_mut());
    static CHILD: AtomicPtr<Context> = AtomicPtr::new(std::ptr::null_mut());
    static SEEN: AtomicU64 = AtomicU64::new(0);

    /// Records its argument, then hands control back to the test each time it is resumed.
    extern "C" fn counting_entry(arg: u64) -> ! {
        let mut turn = 0;

        loop {
            turn += 1;
            SEEN.store(arg + turn, Ordering::SeqCst);
            // SAFETY: both contexts outlive the test and only this thread touches them.
            unsafe {
                host::jaic_fiber_switch(CHILD.load(Ordering::SeqCst), MAIN.load(Ordering::SeqCst));
            }
        }
    }

    /// `prepare` lays out a frame that the first `switch` runs as `entry(arg)`, and later
    /// switches resume the fiber where it left off (callee-saved registers and the loop counter
    /// survive).
    #[test]
    fn a_prepared_fiber_runs_and_resumes() {
        let mut stack = vec![0u8; 64 * 1024];
        let low = stack.as_mut_ptr() as u64;
        let high = low + stack.len() as u64;
        let mut main = Context::default();
        let mut child = Context {
            stack_low: low,
            stack_high: high,
            stack_dealloc: low,
            ..Context::default()
        };

        MAIN.store(&raw mut main, Ordering::SeqCst);
        CHILD.store(&raw mut child, Ordering::SeqCst);
        // SAFETY: `stack` is a live allocation whose end is `high`; `counting_entry` never
        // returns; `main` and `child` stay alive and are used from this thread only.
        unsafe {
            child.sp = host::jaic_fiber_prepare(high, counting_entry, 100);

            for turn in 1..=3 {
                host::jaic_fiber_switch(&raw mut main, &raw mut child);
                assert_eq!(SEEN.load(Ordering::SeqCst), 100 + turn);
            }
        }
        assert!(
            child.sp > low && child.sp < high,
            "the saved pointer is on the fiber's stack"
        );
    }

    /// `code` holds exactly what the host assembles from the same text.
    #[test]
    #[cfg(any(not(windows), target_arch = "x86_64"))]
    fn the_machine_code_copies_match_the_assembled_routines() {
        #[cfg(all(target_arch = "x86_64", windows))]
        let (switch, prepare) = (
            &super::code::WIN64_SWITCH[..],
            &super::code::WIN64_PREPARE[..],
        );
        #[cfg(all(target_arch = "x86_64", not(windows)))]
        let (switch, prepare) = (
            &super::code::X86_64_SWITCH[..],
            &super::code::X86_64_PREPARE[..],
        );
        #[cfg(target_arch = "aarch64")]
        let (switch, prepare) = (
            &super::code::AARCH64_SWITCH[..],
            &super::code::AARCH64_PREPARE[..],
        );
        let at = |f: *const u8, n: usize| {
            // SAFETY: the routines are in this executable's text, which is readable and at least
            // as long as each copy (the routines and the trampoline follow one another).
            unsafe { std::slice::from_raw_parts(f, n) }.to_vec()
        };

        assert_eq!(
            at(host::jaic_fiber_switch as *const u8, switch.len()),
            switch
        );
        assert_eq!(
            at(host::jaic_fiber_prepare as *const u8, prepare.len()),
            prepare
        );
    }

    #[test]
    fn every_target_has_module_text_defining_both_routines() {
        use crate::abi::Arch;

        for (arch, macho) in [
            (Arch::X86_64, false),
            (Arch::X86_64, true),
            (Arch::Win64, false),
            (Arch::Aarch64, false),
            (Arch::Aarch64, true),
            (Arch::Win64Arm, false),
            (Arch::X86, false),
            (Arch::Arm32, false),
            (Arch::S390x, false),
            (Arch::PowerPc64, false),
        ] {
            let text = super::module_asm(arch, macho).unwrap();

            for routine in [super::SWITCH, super::PREPARE] {
                assert!(
                    text.contains(&format!("fiber_symbol {routine}")),
                    "{arch:?} lacks {routine}"
                );
            }

            assert_eq!(
                text.contains(".note.GNU-stack"),
                matches!(
                    arch,
                    Arch::X86_64
                        | Arch::Aarch64
                        | Arch::X86
                        | Arch::Arm32
                        | Arch::S390x
                        | Arch::PowerPc64
                ) && !macho
            );
        }

        assert!(super::module_asm(Arch::Wasm, false).is_none());
    }
}
