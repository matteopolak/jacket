//! Turning a hardware fault in interpreted memory accesses into an error.
//!
//! Interpreted loads and stores use the program's own addresses directly (`memory.rs`), so a
//! wild pointer in `#run` code faults inside jaic. `guarded` runs a closure so that such a fault
//! comes back as a `Fault` instead of ending the process:
//!
//! - entering saves the callee-saved registers and the stack pointer in a `Guard` on the caller's
//!   stack (a few stores; nothing happens per load or store);
//! - the fault handler in `crash.rs` finds the innermost guard of the faulting thread, records
//!   the address, and edits the interrupted context so that returning from the handler lands in
//!   `jacket_guard_recover`, which restores those registers and returns `1` from `guard_run`, as
//!   if the closure had returned early. No stack unwinding runs: the frames in between are
//!   abandoned, so values they owned leak, and the caller must put any state they were in the
//!   middle of changing back (`Interp::call` restores its stacks).
//!
//! Nothing notes where a load or store runs; `code/fault.rs` finds the op that faulted from the
//! address and the registers in the `Fault`.
//!
//! Only SIGSEGV and SIGBUS on macOS and Linux, and access violations and failed page reads on
//! Windows, are recovered, on x86-64 and arm64; elsewhere `guarded` just runs the closure and a
//! fault is reported by `crash.rs` and ends the process.
#![allow(unsafe_code)]

/// A memory access that faulted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Fault {
    /// The address the access used, or `NO_ADDRESS`.
    pub address: crate::program_memory::HostAddr,
    /// Whether it was a store, when the processor says.
    pub write: Option<bool>,
    /// The general registers at the access, then zeros. The dispatch loop's cursor is one of
    /// them in an optimized build (`code/fault.rs`).
    pub registers: [u64; REGISTERS],
}

/// The address an x86-64 processor's fault has when the access was at one that no memory can have.
pub(crate) const NO_ADDRESS: crate::program_memory::HostAddr =
    crate::program_memory::HostAddr(if cfg!(windows) {
        u64::MAX
    } else {
        0
    });

/// The most general registers a supported processor has.
pub(crate) const REGISTERS: usize = 31;

#[cfg(all(
    any(target_os = "macos", target_os = "linux", windows),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
mod imp {
    use std::cell::Cell;
    use std::ffi::c_void;

    #[cfg(windows)]
    use windows_sys::Win32::System::Diagnostics::Debug::EXCEPTION_POINTERS;

    use super::{Fault, REGISTERS};

    /// Words `guard_run` saves.
    const SAVED: usize = if cfg!(all(windows, target_arch = "x86_64")) {
        30
    } else {
        24
    };

    #[repr(C)]
    struct Guard {
        regs: [u64; SAVED],
        previous: *mut Guard,
        fault: Fault,
        /// Where the stack was when the fault was taken: the frames from here up to
        /// `guard_run` are left without returning.
        faulted_at: u64,
    }

    /// The word of `Guard::regs` holding the stack pointer `guard_run` was called with.
    #[cfg(target_arch = "x86_64")]
    const SAVED_SP: usize = 6;
    #[cfg(target_arch = "aarch64")]
    const SAVED_SP: usize = 12;

    /// Bytes below the stack pointer a leaf frame may use.
    const BELOW_SP: u64 = 128;

    /// More stack than any thread has, past which the two ends are of different stacks (the
    /// fault was on a fiber's).
    const LARGEST_STACK: u64 = 1 << 30;

    thread_local! {
        // Constant-initialized without a destructor, so the fault handler may read it.
        static INNERMOST: Cell<*mut Guard> = const { Cell::new(std::ptr::null_mut()) };
    }

    #[cfg(target_arch = "aarch64")]
    #[unsafe(naked)]
    unsafe extern "C" fn guard_run(
        _regs: *mut [u64; SAVED],
        _f: extern "C" fn(*mut c_void),
        _data: *mut c_void,
    ) -> u64 {
        core::arch::naked_asm!(
            "stp x19, x20, [x0, #0]",
            "stp x21, x22, [x0, #16]",
            "stp x23, x24, [x0, #32]",
            "stp x25, x26, [x0, #48]",
            "stp x27, x28, [x0, #64]",
            "stp x29, x30, [x0, #80]",
            "mov x9, sp",
            "str x9, [x0, #96]",
            "stp d8, d9, [x0, #104]",
            "stp d10, d11, [x0, #120]",
            "stp d12, d13, [x0, #136]",
            "stp d14, d15, [x0, #152]",
            "stp x29, x30, [sp, #-16]!",
            "mov x29, sp",
            "mov x0, x2",
            "blr x1",
            "ldp x29, x30, [sp], #16",
            "mov x0, #0",
            "ret",
        )
    }

    /// Entered with the pointer to the saved registers in `x0`.
    #[cfg(target_arch = "aarch64")]
    #[unsafe(naked)]
    unsafe extern "C" fn recover(_regs: *mut [u64; SAVED]) -> ! {
        core::arch::naked_asm!(
            "ldp x19, x20, [x0, #0]",
            "ldp x21, x22, [x0, #16]",
            "ldp x23, x24, [x0, #32]",
            "ldp x25, x26, [x0, #48]",
            "ldp x27, x28, [x0, #64]",
            "ldp x29, x30, [x0, #80]",
            "ldr x9, [x0, #96]",
            "ldp d8, d9, [x0, #104]",
            "ldp d10, d11, [x0, #120]",
            "ldp d12, d13, [x0, #136]",
            "ldp d14, d15, [x0, #152]",
            "mov sp, x9",
            "mov x0, #1",
            "ret",
        )
    }

    #[cfg(all(not(windows), target_arch = "x86_64"))]
    #[unsafe(naked)]
    unsafe extern "C" fn guard_run(
        _regs: *mut [u64; SAVED],
        _f: extern "C" fn(*mut c_void),
        _data: *mut c_void,
    ) -> u64 {
        core::arch::naked_asm!(
            "mov [rdi], rbx",
            "mov [rdi + 8], rbp",
            "mov [rdi + 16], r12",
            "mov [rdi + 24], r13",
            "mov [rdi + 32], r14",
            "mov [rdi + 40], r15",
            "lea rax, [rsp + 8]",
            "mov [rdi + 48], rax",
            "mov rax, [rsp]",
            "mov [rdi + 56], rax",
            "push rbp",
            "mov rdi, rdx",
            "call rsi",
            "pop rbp",
            "xor eax, eax",
            "ret",
        )
    }

    /// Entered with the pointer to the saved registers in `rdi`.
    #[cfg(all(not(windows), target_arch = "x86_64"))]
    #[unsafe(naked)]
    unsafe extern "C" fn recover(_regs: *mut [u64; SAVED]) -> ! {
        core::arch::naked_asm!(
            "mov rbx, [rdi]",
            "mov rbp, [rdi + 8]",
            "mov r12, [rdi + 16]",
            "mov r13, [rdi + 24]",
            "mov r14, [rdi + 32]",
            "mov r15, [rdi + 40]",
            "mov rsp, [rdi + 48]",
            "mov eax, 1",
            "jmp [rdi + 56]",
        )
    }

    /// Windows also preserves `rdi`, `rsi` and `xmm6` to `xmm15`, and a callee may write the 32
    /// bytes above its return address.
    #[cfg(all(windows, target_arch = "x86_64"))]
    #[unsafe(naked)]
    unsafe extern "C" fn guard_run(
        _regs: *mut [u64; SAVED],
        _f: extern "C" fn(*mut c_void),
        _data: *mut c_void,
    ) -> u64 {
        core::arch::naked_asm!(
            "mov [rcx], rbx",
            "mov [rcx + 8], rbp",
            "mov [rcx + 16], r12",
            "mov [rcx + 24], r13",
            "mov [rcx + 32], r14",
            "mov [rcx + 40], r15",
            "lea rax, [rsp + 8]",
            "mov [rcx + 48], rax",
            "mov rax, [rsp]",
            "mov [rcx + 56], rax",
            "mov [rcx + 64], rdi",
            "mov [rcx + 72], rsi",
            "movups [rcx + 80], xmm6",
            "movups [rcx + 96], xmm7",
            "movups [rcx + 112], xmm8",
            "movups [rcx + 128], xmm9",
            "movups [rcx + 144], xmm10",
            "movups [rcx + 160], xmm11",
            "movups [rcx + 176], xmm12",
            "movups [rcx + 192], xmm13",
            "movups [rcx + 208], xmm14",
            "movups [rcx + 224], xmm15",
            "sub rsp, 40",
            "mov rcx, r8",
            "call rdx",
            "add rsp, 40",
            "xor eax, eax",
            "ret",
        )
    }

    /// Entered with the pointer to the saved registers in `rcx`.
    #[cfg(all(windows, target_arch = "x86_64"))]
    #[unsafe(naked)]
    unsafe extern "C" fn recover(_regs: *mut [u64; SAVED]) -> ! {
        core::arch::naked_asm!(
            "mov rbx, [rcx]",
            "mov rbp, [rcx + 8]",
            "mov r12, [rcx + 16]",
            "mov r13, [rcx + 24]",
            "mov r14, [rcx + 32]",
            "mov r15, [rcx + 40]",
            "mov rsp, [rcx + 48]",
            "mov rdi, [rcx + 64]",
            "mov rsi, [rcx + 72]",
            "movups xmm6, [rcx + 80]",
            "movups xmm7, [rcx + 96]",
            "movups xmm8, [rcx + 112]",
            "movups xmm9, [rcx + 128]",
            "movups xmm10, [rcx + 144]",
            "movups xmm11, [rcx + 160]",
            "movups xmm12, [rcx + 176]",
            "movups xmm13, [rcx + 192]",
            "movups xmm14, [rcx + 208]",
            "movups xmm15, [rcx + 224]",
            "mov eax, 1",
            "jmp [rcx + 56]",
        )
    }

    struct Job<F, R> {
        f: Option<F>,
        out: Option<R>,
        panic: Option<Box<dyn std::any::Any + Send>>,
    }

    extern "C" fn run<F: FnOnce() -> R, R>(data: *mut c_void) {
        // SAFETY: `data` is the `Job` `guarded` passed, alive for the whole call.
        let job = unsafe { &mut *data.cast::<Job<F, R>>() };

        let Some(f) = job.f.take() else {
            return;
        };

        // A panic must not unwind through `guard_run`'s frame: it is carried across and resumed.
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
            Ok(out) => job.out = Some(out),
            Err(payload) => job.panic = Some(payload),
        }
    }

    pub(crate) fn guarded<F: FnOnce() -> R, R>(f: F) -> Result<R, Box<Fault>> {
        crate::interp::crash::install();
        let mut job = Job {
            f: Some(f),
            out: None,
            panic: None,
        };
        let mut guard = Guard {
            regs: [0; SAVED],
            previous: INNERMOST.with(Cell::get),
            fault: Fault::default(),
            faulted_at: 0,
        };
        let guard_ptr: *mut Guard = &raw mut guard;

        INNERMOST.with(|g| g.set(guard_ptr));
        let f_ptr: extern "C" fn(*mut c_void) = run::<F, R>;
        // SAFETY: `run` takes the job pointer; the registers buffer is this guard's.
        let status = unsafe {
            guard_run(
                &raw mut (*guard_ptr).regs,
                f_ptr,
                (&raw mut job).cast::<c_void>(),
            )
        };

        INNERMOST.with(|g| g.set(guard.previous));

        if status == 0 {
            if let Some(payload) = job.panic {
                std::panic::resume_unwind(payload);
            }

            return Ok(job.out.expect("the guarded closure ran"));
        }

        // Before anything else calls into that stack.
        // SAFETY: the handler wrote the field through the pointer stored in `INNERMOST`.
        let faulted_at = unsafe { std::ptr::read_volatile(&raw const (*guard_ptr).faulted_at) };
        let low = faulted_at.saturating_sub(BELOW_SP);
        let skipped = guard.regs[SAVED_SP].saturating_sub(low);

        if skipped < LARGEST_STACK {
            crate::interp::shadow::unpoison(low as usize, skipped as usize);
        }

        // SAFETY: the handler wrote the field through the pointer stored in `INNERMOST`.
        Err(Box::new(unsafe {
            std::ptr::read_volatile(&raw const (*guard_ptr).fault)
        }))
    }

    /// If the thread has a guard, record the fault and arrange for the interrupted context to
    /// resume in `recover`. `context` is the `ucontext_t` the kernel passed the handler, on
    /// Windows the `EXCEPTION_POINTERS`.
    pub(crate) fn redirect(address: usize, context: *mut c_void) -> bool {
        let guard = INNERMOST.with(Cell::get);

        if guard.is_null() || context.is_null() {
            return false;
        }

        // SAFETY: `guard` is live while it is `INNERMOST`; `context` is the kernel's.
        unsafe {
            let resume = recover as *const () as usize;
            // Before the context is changed.
            let registers = registers(context);
            let (write, sp) = set_resume(context, resume, &raw mut (*guard).regs as usize);

            std::ptr::write_volatile(&raw mut (*guard).faulted_at, sp);

            std::ptr::write_volatile(
                &raw mut (*guard).fault,
                Fault {
                    address: crate::program_memory::HostAddr(address as u64),
                    write,
                    registers,
                },
            );
        }
        true
    }

    /// The general registers the context holds, laid out as `set_resume` describes.
    #[cfg(not(windows))]
    unsafe fn registers(context: *mut c_void) -> [u64; REGISTERS] {
        let count = if cfg!(target_arch = "aarch64") {
            REGISTERS
        } else {
            16
        };
        let mut registers = [0; REGISTERS];

        // SAFETY: `context` is the kernel's `ucontext_t`, laid out as `set_resume` describes.
        unsafe {
            let context = context.cast::<u8>();
            let first = if cfg!(target_os = "macos") {
                std::ptr::read_unaligned(context.add(48).cast::<*mut u8>()).add(16)
            } else if cfg!(target_arch = "aarch64") {
                context.add(176 + 8)
            } else {
                context.add(40)
            };

            for (i, register) in registers.iter_mut().take(count).enumerate() {
                *register = std::ptr::read_unaligned(first.add(i * 8).cast::<u64>());
            }
        }

        registers
    }

    #[cfg(windows)]
    unsafe fn registers(context: *mut c_void) -> [u64; REGISTERS] {
        // SAFETY: Windows passed the handler these pointers.
        let context = unsafe { &*(*context.cast::<EXCEPTION_POINTERS>()).ContextRecord };

        #[cfg(target_arch = "aarch64")]
        {
            // SAFETY: both sides of the union are the 31 registers.
            unsafe { context.Anonymous.X }
        }

        #[cfg(target_arch = "x86_64")]
        {
            let held = [
                context.Rax,
                context.Rcx,
                context.Rdx,
                context.Rbx,
                context.Rsp,
                context.Rbp,
                context.Rsi,
                context.Rdi,
                context.R8,
                context.R9,
                context.R10,
                context.R11,
                context.R12,
                context.R13,
                context.R14,
                context.R15,
            ];
            let mut registers = [0; REGISTERS];

            registers[..held.len()].copy_from_slice(&held);
            registers
        }
    }

    /// Make the context resume at `pc` with the first argument register holding `arg`; returns
    /// whether the faulting access was a store, when known, and the stack pointer it had.
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    unsafe fn set_resume(context: *mut c_void, pc: usize, arg: usize) -> (Option<bool>, u64) {
        // `ucontext_t`: the pointer to the `mcontext` is at offset 48; it holds the exception
        // state (far, esr, exception: 16 bytes) and then x0..x28, fp, lr, sp, pc.
        // SAFETY: `context` is the kernel's `ucontext_t`, laid out as described above.
        unsafe {
            let mcontext = std::ptr::read_unaligned(context.cast::<u8>().add(48).cast::<*mut u8>());
            let esr = std::ptr::read_unaligned(mcontext.add(8).cast::<u32>());

            let sp = std::ptr::read_unaligned(mcontext.add(264).cast::<u64>());

            std::ptr::write_unaligned(mcontext.add(16).cast::<usize>(), arg);
            std::ptr::write_unaligned(mcontext.add(272).cast::<usize>(), pc);
            // A data abort (class 0x24 or 0x25) has the write-not-read bit at 6.
            (
                matches!(esr >> 26, 0x24 | 0x25).then_some(esr & 0x40 != 0),
                sp,
            )
        }
    }

    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    unsafe fn set_resume(context: *mut c_void, pc: usize, arg: usize) -> (Option<bool>, u64) {
        // `ucontext_t`'s `mcontext` is at offset 176: fault address, x0..x30, sp, pc.
        // SAFETY: `context` is the kernel's `ucontext_t`, laid out as described above.
        unsafe {
            let mcontext = context.cast::<u8>().add(176);

            let sp = std::ptr::read_unaligned(mcontext.add(8 + 31 * 8).cast::<u64>());

            std::ptr::write_unaligned(mcontext.add(8).cast::<usize>(), arg);
            std::ptr::write_unaligned(mcontext.add(8 + 31 * 8 + 8).cast::<usize>(), pc);
            // The records after the registers (`_aarch64_ctx`: magic, size) hold the exception
            // syndrome when the kernel has one; the list ends with a zero magic.
            let mut record = mcontext.add(288);

            for _ in 0..16 {
                let magic = std::ptr::read_unaligned(record.cast::<u32>());
                let size = std::ptr::read_unaligned(record.add(4).cast::<u32>()) as usize;

                if magic == 0 || size < 8 {
                    break;
                }

                if magic == 0x4553_5201 {
                    let esr = std::ptr::read_unaligned(record.add(8).cast::<u64>());
                    let write = matches!(esr >> 26, 0x24 | 0x25).then_some(esr & 0x40 != 0);

                    return (write, sp);
                }

                record = record.add(size);
            }

            (None, sp)
        }
    }

    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    unsafe fn set_resume(context: *mut c_void, pc: usize, arg: usize) -> (Option<bool>, u64) {
        // `ucontext_t`: the pointer to the `mcontext` is at offset 48; it holds the exception
        // state (trapno: u16, cpu: u16, err: u32, faultvaddr: u64) and then rax, rbx, rcx, rdx,
        // rdi, rsi, rbp, rsp, r8..r15, rip.
        // SAFETY: `context` is the kernel's `ucontext_t`, laid out as described above.
        unsafe {
            let mcontext = std::ptr::read_unaligned(context.cast::<u8>().add(48).cast::<*mut u8>());
            let trapno = std::ptr::read_unaligned(mcontext.cast::<u16>());
            let err = std::ptr::read_unaligned(mcontext.add(4).cast::<u32>());

            let sp = std::ptr::read_unaligned(mcontext.add(16 + 7 * 8).cast::<u64>());

            std::ptr::write_unaligned(mcontext.add(16 + 4 * 8).cast::<usize>(), arg);
            std::ptr::write_unaligned(mcontext.add(16 + 16 * 8).cast::<usize>(), pc);
            // A page fault (trap 14) has the write bit at 1 of its error code.
            ((trapno == 14).then_some(err & 2 != 0), sp)
        }
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    unsafe fn set_resume(context: *mut c_void, pc: usize, arg: usize) -> (Option<bool>, u64) {
        // `ucontext_t`'s general registers start at offset 40: REG_RDI is 8, REG_RIP 16 and
        // REG_RSP 15, REG_ERR 19 (bit 1 set for a write).
        // SAFETY: `context` is the kernel's `ucontext_t`, laid out as described above.
        unsafe {
            #[expect(
                clippy::cast_ptr_alignment,
                reason = "every access below is read_unaligned or write_unaligned"
            )]
            let gregs = context.cast::<u8>().add(40).cast::<u64>();
            let err = std::ptr::read_unaligned(gregs.add(19));
            let sp = std::ptr::read_unaligned(gregs.add(15));

            std::ptr::write_unaligned(gregs.add(8), arg as u64);
            std::ptr::write_unaligned(gregs.add(16), pc as u64);
            (Some(err & 2 != 0), sp)
        }
    }

    #[cfg(windows)]
    unsafe fn set_resume(pointers: *mut c_void, pc: usize, arg: usize) -> (Option<bool>, u64) {
        // SAFETY: Windows passed the handler these pointers.
        let (record, context) = unsafe {
            let pointers = &*pointers.cast::<EXCEPTION_POINTERS>();

            (&*pointers.ExceptionRecord, &mut *pointers.ContextRecord)
        };

        #[cfg(target_arch = "aarch64")]
        let sp = {
            context.Anonymous.Anonymous.X0 = arg as u64;
            context.Pc = pc as u64;
            context.Sp
        };
        #[cfg(target_arch = "x86_64")]
        let sp = {
            context.Rcx = arg as u64;
            context.Rip = pc as u64;
            context.Rsp
        };

        // What the first parameter says the access was: 0 a read, 1 a write, 8 a fetch.
        let write = match record.ExceptionInformation[0] {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        };

        (write, sp)
    }
}

#[cfg(not(all(
    any(target_os = "macos", target_os = "linux", windows),
    any(target_arch = "x86_64", target_arch = "aarch64")
)))]
mod imp {
    use super::Fault;

    pub(crate) fn guarded<R>(f: impl FnOnce() -> R) -> Result<R, Box<Fault>> {
        Ok(f())
    }

    #[cfg(any(target_os = "macos", target_os = "linux", windows))]
    pub(crate) fn redirect(_address: usize, _context: *mut std::ffi::c_void) -> bool {
        false
    }
}

pub(crate) use imp::guarded;
// Only the fault handler of `crash.rs` redirects faults.
#[cfg(any(target_os = "macos", target_os = "linux", windows))]
pub(crate) use imp::redirect;

#[cfg(all(
    test,
    all(
        any(target_os = "macos", target_os = "linux", windows),
        any(target_arch = "x86_64", target_arch = "aarch64")
    )
))]
mod tests {
    use std::sync::atomic::AtomicUsize;
    use std::sync::atomic::Ordering::Relaxed;

    use super::*;

    fn read(address: usize) -> u64 {
        // SAFETY: deliberately wild; the guard recovers from it.
        unsafe { std::ptr::read_volatile(address as *const u64) }
    }

    fn write(address: usize) {
        // SAFETY: deliberately wild; the guard recovers from it.
        unsafe { std::ptr::write_volatile(address as *mut u64, 1) }
    }

    /// Address space this process reserved with no access: an access to it faults at that very
    /// address under every memory layout, including a sanitizer's, where a made-up address may
    /// be the sanitizer's own memory.
    struct NoAccess {
        base: usize,
        len: usize,
    }

    impl NoAccess {
        fn new() -> Self {
            let len = 4 * crate::interp::host_pages::granularity();
            let base = crate::interp::host_pages::reserve(len).expect("reserve address space");

            Self {
                base,
                len,
            }
        }
    }

    impl Drop for NoAccess {
        fn drop(&mut self) {
            crate::interp::host_pages::release(self.base, self.len);
        }
    }

    #[test]
    fn a_closure_that_does_not_fault_returns_its_value() {
        assert_eq!(guarded(|| 7), Ok(7));
    }

    #[test]
    fn a_wild_read_and_write_come_back_as_faults() {
        let wild = NoAccess::new();
        let fault = guarded(|| read(wild.base)).unwrap_err();

        assert_eq!(
            fault.address,
            crate::program_memory::HostAddr(wild.base as u64)
        );
        let fault = guarded(|| write(wild.base + 8)).unwrap_err();

        assert_eq!(
            fault.address,
            crate::program_memory::HostAddr((wild.base + 8) as u64)
        );
        // The processor reports the direction on these targets.
        assert_eq!(fault.write, Some(true));
    }

    #[test]
    fn the_thread_keeps_running_and_guards_nest() {
        let wild = NoAccess::new();
        let outer_address = wild.base + wild.len / 2;
        let inner = guarded(|| {
            let before = String::from("kept");
            let inner = guarded(|| read(wild.base));

            assert!(inner.is_err());
            // The outer guard is still armed after the inner one recovered.
            let outer = read(outer_address);
            (before, outer)
        });

        assert_eq!(
            inner.unwrap_err().address,
            crate::program_memory::HostAddr(outer_address as u64)
        );

        for _ in 0..100 {
            assert!(guarded(|| read(wild.base + wild.len - 8)).is_err());
        }
    }

    /// Past the largest frame `AddressSanitizer` moves to its own stack, so an array this large
    /// and its redzones are on the real one.
    const FRAME: usize = 80 * 1024;

    /// Where the array of the first `read_below` frame ends, and that of the last one starts.
    static HELD_END: AtomicUsize = AtomicUsize::new(0);
    static HELD_START: AtomicUsize = AtomicUsize::new(0);

    /// Faults under `depth` frames that each hold an array.
    #[inline(never)]
    #[expect(
        clippy::large_stack_arrays,
        reason = "a frame this large is what stays on the real stack"
    )]
    fn read_below(depth: usize, address: usize) -> u64 {
        let mut held = [1u8; FRAME];
        let held = std::hint::black_box(&mut held);
        let start = held.as_ptr() as usize;

        HELD_END
            .compare_exchange(0, start + FRAME, Relaxed, Relaxed)
            .ok();
        HELD_START.store(start, Relaxed);
        let value = if depth == 0 {
            read(address)
        } else {
            read_below(depth - 1, address)
        };

        value + u64::from(held[depth])
    }

    /// Recovery jumps over frames without returning from them. Under `AddressSanitizer` their
    /// redzones must not stay marked, or whatever uses that stack next is reported.
    #[test]
    fn the_stack_a_fault_skipped_is_left_unmarked() {
        let wild = NoAccess::new();

        assert!(guarded(|| read_below(4, wild.base)).is_err());

        // The arrays and the redzones around them.
        let low = HELD_START.load(Relaxed) - 16;
        let len = HELD_END.load(Relaxed) + 16 - low;

        assert!(!crate::interp::shadow::marked(low, len));
    }

    #[test]
    fn panics_pass_through_the_guard() {
        let caught = std::panic::catch_unwind(|| {
            let _ = guarded(|| panic!("through"));
        });

        assert!(caught.is_err());
    }
}
