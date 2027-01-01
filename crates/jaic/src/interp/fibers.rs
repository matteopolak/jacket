//! Fibers under the interpreter (`fiber_init`, `fiber_switch`).
//!
//! A fiber here is a native stack of its own for the interpreter's Rust frames, plus an
//! `ExecState` (the interpreted value stack, call depth and trace state). Switching saves the
//! running `ExecState` into the record of the context being left, installs the one of the target,
//! and swaps the native stacks with the same assembly routine native code uses (`crate::fiber`).
//! The program's own stack memory (what `Fiber_Context` was given) is not used: interpreted frames
//! live on the value stack.
//!
//! Records are kept by the address of the `Fiber_Context` they stand for, so the program's
//! memory holds nothing the interpreter has to trust: a context that was never initialised and
//! is only switched away from (the thread's own stack) gets a record when it first leaves.
//!
//! A fiber never returns from its entry procedure (the stdlib switches away for good). A trap in
//! a fiber ends the program as it would anywhere else: the fiber hands it to the context that
//! started the chain it belongs to, whose `fiber_switch` returns it as an error.
#![allow(unsafe_code)]

#[cfg(all(
    any(unix, windows),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
use super::host_pages::{Committed, Reserved};
#[cfg(all(
    any(unix, windows),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
use super::threads_inline::SuspFrame;
use super::trap::TrapKind;
#[cfg(all(
    any(unix, windows),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
use super::{ExecState, FuncId, MAX_DEPTH, Trap, ValueStack};
use super::{Interp, Program, Res, ir};
#[cfg(all(
    any(unix, windows),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
use crate::fiber::Context;

/// Native stack for the interpreter's own frames in a fiber: address space the OS commits as the
/// fiber touches it, with an inaccessible guard at the low end. Windows commits it up front, which
/// costs commit charge but no memory until a page is touched, so a debug build keeps it small
/// there; a release build gets the same depth as everywhere else (a JSON document 256 levels deep
/// in a fiber needs about a thousand interpreted calls).
#[cfg(all(
    any(unix, windows),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
const NATIVE_STACK: Reserved = Reserved(if cfg!(debug_assertions) && cfg!(windows) {
    2 << 20
} else if cfg!(debug_assertions) {
    32 << 20
} else {
    4 << 20
});

/// Bytes at the low end of a native stack that fault when touched: a multiple of every page size.
#[cfg(all(
    any(unix, windows),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
const GUARD: Reserved = Reserved(64 << 10);

/// Native stack one interpreted call can use, at the very most: a tiny recursive call takes about
/// 800 bytes in a release build, and the paths through foreign calls and `#c_call` thunks more.
#[cfg(all(
    any(unix, windows),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
pub(super) const BYTES_PER_CALL: usize = if cfg!(debug_assertions) {
    24 << 10
} else {
    3_500
};

/// Interpreted call depth a fiber gets, set so that its native stack cannot run out first.
#[cfg(all(
    any(unix, windows),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
const FIBER_DEPTH: usize = (NATIVE_STACK.0 - GUARD.0) / BYTES_PER_CALL;

/// Native stack committed when a fiber starts, where the host charges for committed memory.
#[cfg(all(
    any(unix, windows),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
const INITIAL_NATIVE: Committed = Committed(128 << 10);

/// Native stack committed each time a fiber's calls get past the committed part.
#[cfg(all(
    any(unix, windows),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
const GROW_STEP: Committed = Committed(512 << 10);

/// Value stack committed when a fiber starts, where the host charges for committed memory; the
/// frames that reach past it commit more.
#[cfg(all(
    any(unix, windows),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
const INITIAL_VALUE: Committed = Committed(if cfg!(windows) {
    16 << 10
} else {
    VALUE_STACK.0
});

/// Value stack for interpreted frames, in the same mapping as the native stack.
#[cfg(all(
    any(unix, windows),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
const VALUE_STACK: Reserved = Reserved(512 << 10);

#[cfg(all(
    any(unix, windows),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
pub(super) struct FiberRec {
    ctx: Context,
    /// Saved while the fiber is not running; `None` while it is.
    exec: Option<ExecState>,
    /// The native stack the fiber runs on (empty for a context that was already running).
    native: Region,
    interp: *mut Interp,
    program: *const Program,
    entry: FuncId,
    data: u64,
    /// The address of this record's own `Fiber_Context`.
    key: u64,
    /// The context the thread started on when the chain of switches that led to this fiber began;
    /// 0 for that context itself. The fibers in between may be gone.
    root: u64,
    /// The interpreted frames of a fiber that is waiting for the compiler (`run_fiber`).
    parked: Vec<SuspFrame>,
    started: bool,
    /// The thread the fiber's native stack ran on: frames on it may hold that thread's state
    /// (its crash guards, its thread-locals), so only that thread may switch to it again.
    home: Option<std::thread::ThreadId>,
}

#[cfg(all(
    any(unix, windows),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
#[allow(unsafe_code)]
// SAFETY: a record is plain memory owned by one interpreter: its stack region is unmapped by
// whichever thread drops it, and `fiber_switch` refuses to run a started fiber on any thread but
// the one it ran on (`home`), so moving the interpreter to another thread never resumes native
// frames there.
unsafe impl Send for FiberRec {
}

#[cfg(all(
    any(unix, windows),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
impl FiberRec {
    fn root(key: u64) -> Self {
        FiberRec {
            ctx: Context::default(),
            exec: None,
            native: Region::empty(),
            interp: std::ptr::null_mut(),
            program: std::ptr::null(),
            entry: FuncId(0),
            data: 0,
            key,
            root: 0,
            parked: Vec::new(),
            started: true,
            home: Some(std::thread::current().id()),
        }
    }
}

/// A stack's worth of address space, mapped with its guard. Unmapped when dropped.
#[cfg(all(
    any(unix, windows),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
struct Region {
    base: *mut u8,
    len: usize,
    /// Lowest address of the native stack that is committed. Everything from here up to the value
    /// stack is usable; below it, down to the guard, is address space not yet backed (Windows).
    committed_low: usize,
}

#[cfg(all(
    any(unix, windows),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
impl Region {
    fn empty() -> Self {
        Region {
            base: std::ptr::null_mut(),
            len: 0,
            committed_low: 0,
        }
    }
}

#[cfg(all(
    any(unix, windows),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
impl Region {
    /// `len` bytes of fresh stack whose lowest `GUARD` bytes stay inaccessible, so running
    /// off the end faults instead of writing into a neighbour.
    fn new(size: Reserved) -> Option<Self> {
        let len = size.0;

        use super::host_pages::{self, Access};
        let base = host_pages::reserve(len)?;
        // Windows charges committed memory against the system limit whether or not it is touched,
        // so only the top of the native stack is committed up front there and `grow` does the rest
        // as calls get deeper. Other hosts back pages when they are first used.
        let committed_low = if cfg!(windows) {
            (base + len - VALUE_STACK.0 - INITIAL_NATIVE.0).max(base + GUARD.0)
        } else {
            base + GUARD.0
        };

        let committed_high = base + len - VALUE_STACK.0 + INITIAL_VALUE.0;

        if !host_pages::commit(
            committed_low,
            committed_high - committed_low,
            Access::ReadWrite,
        ) {
            host_pages::release(base, len);
            return None;
        }

        Some(Region {
            base: base as *mut u8,
            len,
            committed_low,
        })
    }

    /// Drops what `AddressSanitizer` remembers of the frames that were on this stack. A fiber never
    /// returns, so its frames stay marked, and the next fiber's frames would land on those marks.
    fn forget_frames(&self) {
        if self.len > 0 {
            let low = self.committed_low;

            super::shadow::unpoison(low, self.base as usize + self.len - low);
        }
    }

    /// Lowest address the native stack may grow to: just above the guard.
    fn floor(&self) -> usize {
        self.base as usize + GUARD.0
    }

    /// Address the native stack grows down from: where the value stack starts.
    fn top(&self) -> usize {
        self.base as usize + self.len - VALUE_STACK.0
    }

    /// How many interpreted calls fit in the committed native stack, with `GUARD` bytes spare, as
    /// `FIBER_DEPTH` counts them. A fully committed stack gives `FIBER_DEPTH`.
    fn capacity(&self) -> usize {
        ((self.top() - self.committed_low).saturating_sub(GUARD.0) / BYTES_PER_CALL)
            .min(FIBER_DEPTH)
    }

    /// Commits `GROW_STEP` more bytes of native stack, or all that is left. `false` when there is
    /// nothing left or the system refuses.
    fn grow(&mut self) -> bool {
        use super::host_pages::{self, Access};
        let floor = self.floor();

        if self.committed_low <= floor {
            return false;
        }

        let low = self.committed_low.saturating_sub(GROW_STEP.0).max(floor);

        if !host_pages::commit(low, self.committed_low - low, Access::ReadWrite) {
            return false;
        }

        self.committed_low = low;
        true
    }
}

#[cfg(all(
    any(unix, windows),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
impl Drop for Region {
    fn drop(&mut self) {
        self.forget_frames();

        if self.len > 0 {
            super::host_pages::release(self.base as usize, self.len);
        }
    }
}

/// The unsupported-host message (wasm32 builds of the compiler, CPUs without the assembly).
#[cfg(not(all(
    any(unix, windows),
    any(target_arch = "x86_64", target_arch = "aarch64")
)))]
impl Interp {
    pub(super) fn fiber_intrinsic(
        &mut self,
        _program: &Program,
        _op: ir::Intrinsic,
        _a: &[u64],
    ) -> Res<()> {
        self.trap("fibers are not supported by the interpreter on this host")
    }

    /// The call depth reached its limit: a stack overflow.
    pub(super) fn depth_exhausted(&mut self) -> Res<()> {
        self.trap_of(
            TrapKind::StackOverflow,
            "stack overflow (recursion too deep)",
        )
    }
}

#[cfg(all(
    any(unix, windows),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
impl Interp {
    /// The saved stacks of the fibers that are not running.
    pub(super) fn fiber_stacks(&self) -> Vec<(Vec<super::Call>, Option<super::debug::Loc>)> {
        let mut keys: Vec<&u64> = self.fibers.keys().collect();

        keys.sort();
        keys.into_iter()
            .filter_map(|key| self.fibers[key].exec.as_ref())
            .map(|exec| (exec.calls.clone(), exec.loc))
            .collect()
    }

    /// The call depth reached the limit of what is committed (or `MAX_DEPTH`). In a fiber whose
    /// native stack is not all committed yet this commits more and goes on; otherwise it is a
    /// stack overflow.
    pub(super) fn depth_exhausted(&mut self) -> Res<()> {
        if self.native_growth != 0 {
            // SAFETY: the address is of the running fiber's region, in its boxed record, which the
            // map keeps while the fiber runs (`fiber_init`).
            let region = unsafe { &mut *(self.native_growth as *mut Region) };

            if region.grow() {
                self.depth_deficit = FIBER_DEPTH - region.capacity();
                return Ok(());
            }
        }

        self.trap_of(
            TrapKind::StackOverflow,
            "stack overflow (recursion too deep)",
        )
    }

    /// `Intrinsic::FiberInit` `(context, stack, size, entry, data)` and `Intrinsic::FiberSwitch`
    /// `(from, to)`.
    pub(super) fn fiber_intrinsic(
        &mut self,
        program: &Program,
        op: ir::Intrinsic,
        a: &[u64],
    ) -> Res<()> {
        if !self.host.native_linking() {
            return self.trap("fibers are not available in the sandbox (WebAssembly) host");
        }

        match op {
            ir::Intrinsic::FiberInit => self.fiber_init(program, a[0], a[3], a[4]),
            ir::Intrinsic::FiberFree => {
                // The running fiber's record stays: its stack is in use.
                if self.fibers.get(&a[0]).is_some_and(|r| r.exec.is_some()) {
                    self.fibers.remove(&a[0]);
                }

                Ok(())
            }
            _ => self.fiber_switch(program, a[0], a[1]),
        }
    }

    fn fiber_init(&mut self, program: &Program, key: u64, entry: u64, data: u64) -> Res<()> {
        if key < 4096 {
            return self.null_trap("fiber_init through a null pointer");
        }

        let Some(entry) = self.func_of(entry) else {
            return self.trap("fiber_init needs an interpreted entry procedure");
        };
        // A pooled fiber's context is initialised again: keep its memory.
        let native = match self.fibers.remove(&key) {
            Some(mut old) if old.native.len > 0 => {
                std::mem::replace(&mut old.native, Region::empty())
            }
            _ => match Region::new(Reserved(GUARD.0 + NATIVE_STACK.0 + VALUE_STACK.0)) {
                Some(region) => region,
                None => return self.trap("fiber_init: could not map a stack for the interpreter"),
            },
        };

        native.forget_frames();
        // The region is the guard, the native stack and, above them, the value stack.
        let low = native.base as u64;
        let top = low + (GUARD.0 + NATIVE_STACK.0) as u64;
        let value_stack = ValueStack::borrowed(
            crate::program_memory::HostAddr(top),
            INITIAL_VALUE,
            VALUE_STACK,
        );
        let mut rec = Box::new(FiberRec {
            ctx: Context::default(),
            exec: Some(ExecState {
                stack: value_stack,
                depth: MAX_DEPTH - FIBER_DEPTH,
                ..ExecState::default()
            }),
            native,
            interp: self,
            program,
            entry,
            data,
            key,
            root: 0,
            parked: Vec::new(),
            started: false,
            home: None,
        });
        let arg = &raw const *rec as u64;
        // SAFETY: `top` ends a stack this record owns, and `fiber_main` never returns.
        let sp = unsafe { crate::fiber::host::jaic_fiber_prepare(top, fiber_main, arg) };

        rec.ctx = Context {
            sp,
            stack_low: low,
            stack_high: top,
            stack_dealloc: low,
        };
        // The fiber's calls count against what is committed; `grow_native_stack` commits more.
        let growth = &raw mut rec.native;
        // SAFETY: `rec` is boxed, so the region keeps its address until the fiber is initialised again.
        let deficit = FIBER_DEPTH - unsafe { (*growth).capacity() };

        if let Some(exec) = rec.exec.as_mut() {
            exec.native_growth = growth as usize;
            exec.depth_deficit = deficit;
        }

        self.fibers.insert(key, rec);
        Ok(())
    }

    fn fiber_switch(&mut self, program: &Program, from: u64, to: u64) -> Res<()> {
        if from < 4096 || to < 4096 {
            return self.null_trap("fiber_switch through a null pointer");
        }

        // Run again after the compiler answered what a fiber further down the chain waited for:
        // go back into that fiber.
        let to = self.fiber_resume.take().unwrap_or(to);

        if from == to {
            return Ok(());
        }

        let this: *mut Interp = self;
        let here = std::thread::current().id();
        let Some(target) = self.fibers.get_mut(&to) else {
            return self.trap("fiber_switch to a context that fiber_init never set up");
        };

        if target.home.is_some_and(|home| home != here) {
            return self.trap("fiber_switch to a fiber that ran on another thread");
        }

        let Some(exec) = target.exec.take() else {
            return self.trap("fiber_switch to a fiber that is running");
        };

        target.interp = this;
        target.program = program;

        let started = std::mem::replace(&mut target.started, true);

        target.home = Some(here);

        let to_ctx: *mut Context = &raw mut target.ctx;
        let state = self.take_exec_state();
        let leaving = self
            .fibers
            .entry(from)
            .or_insert_with(|| Box::new(FiberRec::root(from)));

        leaving.exec = Some(state);
        leaving.home = Some(here);
        let from_ctx: *mut Context = &raw mut leaving.ctx;
        let root = if leaving.root == 0 {
            from
        } else {
            leaving.root
        };

        if !started && let Some(target) = self.fibers.get_mut(&to) {
            target.root = root;
        }

        self.put_exec_state(exec);
        // SAFETY: both contexts belong to boxed records, which the map keeps until a fiber is
        // initialised again, and `to` holds a prepared or saved stack.
        unsafe { crate::fiber::host::jaic_fiber_switch(from_ctx, to_ctx) };

        // Running again: whoever switched here installed this fiber's state first.
        self.switched_back()
    }

    /// Runs the entry procedure of the fiber `key` until it ends, which is always a failure.
    /// Code a fiber reaches that the compiler has not built yet (a procedure's body, the struct
    /// of a `#dynamic_specialize`) does not end it: its frames stay where they are while the
    /// compiler, which runs below the chain of fibers, does the work.
    fn run_fiber(&mut self, program: &Program, key: u64, entry: FuncId, data: u64) -> Trap {
        let mut result = self.exec(program, entry, &[data]);

        loop {
            let Err(trap) = result else {
                return Trap::new(
                    "a fiber's entry procedure returned; it must switch to another fiber for good instead",
                );
            };

            if !matches!(
                trap.kind,
                Some(
                    TrapKind::CompileDependency(_)
                        | TrapKind::Specialize
                        | TrapKind::TypeTable
                        | TrapKind::CodeExport
                )
            ) {
                return trap;
            }

            let frames = std::mem::take(&mut self.captured);

            if let Err(trap) = self.wait_for_compiler(key, frames, trap) {
                return trap;
            }

            let Some(rec) = self.fibers.get_mut(&key) else {
                return Trap::new("a fiber was freed while it waited for the compiler");
            };
            let frames = std::mem::take(&mut rec.parked);

            // No frames: the entry procedure itself was what was missing.
            result = if frames.is_empty() {
                self.exec(program, entry, &[data])
            } else {
                self.resume_frames(program, frames)
            };
        }
    }

    /// Hands `trap`, which only the compiler can answer, to the context the chain of fibers
    /// started in, and returns when that context's `fiber_switch` runs again. `frames` are the
    /// fiber `key`'s, kept for it until then. Fails with `trap` when there is no such context.
    fn wait_for_compiler(&mut self, key: u64, frames: Vec<SuspFrame>, trap: Trap) -> Res<()> {
        let Some(root) = self.root_of(key) else {
            return Err(trap);
        };
        let mine = self.take_exec_state();
        let rec = self
            .fibers
            .get_mut(&key)
            .expect("a running fiber has a record");

        rec.parked = frames;
        rec.exec = Some(mine);
        let my_ctx: *mut Context = &raw mut rec.ctx;

        self.fiber_resume = Some(key);
        self.fiber_trap = Some(trap);
        let root = self.fibers.get_mut(&root).expect("root_of found it");
        let root_ctx: *mut Context = &raw mut root.ctx;
        let exec = root.exec.take().expect("root_of found it suspended");

        self.put_exec_state(exec);
        // SAFETY: as in `fiber_switch`; the root is suspended in its own `fiber_switch`, and
        // switches back here, having installed this fiber's state.
        unsafe { crate::fiber::host::jaic_fiber_switch(my_ctx, root_ctx) };

        self.switched_back()
    }

    /// What a context that was switched to learns: how a fiber ended, when one did.
    fn switched_back(&mut self) -> Res<()> {
        if let Some(payload) = self.fiber_panic.take() {
            std::panic::resume_unwind(payload);
        }

        match self.fiber_trap.take() {
            Some(trap) => Err(trap),
            None => Ok(()),
        }
    }

    /// The suspended context that the chain of switches to the fiber `key` started in.
    fn root_of(&self, key: u64) -> Option<u64> {
        let root = self.fibers.get(&key)?.root;

        self.fibers
            .get(&root)
            .is_some_and(|r| r.exec.is_some())
            .then_some(root)
    }

    /// The fiber `key` ended in a trap or a panic: report it from the context the chain of fibers
    /// started in, and never come back.
    fn fiber_died(&mut self, key: u64, end: std::thread::Result<Trap>) -> ! {
        let Some(at) = self.root_of(key) else {
            // The panic hook has reported a panic already.
            let Ok(trap) = end else {
                std::process::exit(101);
            };

            crate::progress::release();
            eprintln!("error in a fiber: {}", trap.message);
            std::process::exit(1);
        };

        match end {
            Ok(trap) => self.fiber_trap = Some(trap),
            Err(payload) => self.fiber_panic = Some(payload),
        }

        let mine = self.take_exec_state();
        let root = self.fibers.get_mut(&at).expect("root checked above");
        let root_ctx: *mut Context = &raw mut root.ctx;
        let exec = root.exec.take().expect("root checked above");

        self.put_exec_state(exec);
        drop(mine);
        let me = self
            .fibers
            .get_mut(&key)
            .expect("a running fiber has a record");
        let my_ctx: *mut Context = &raw mut me.ctx;

        // SAFETY: as in `fiber_switch`; the root is suspended in its own `fiber_switch`.
        unsafe { crate::fiber::host::jaic_fiber_switch(my_ctx, root_ctx) };
        std::process::abort()
    }
}

/// First code of a fiber on its own native stack: runs the entry procedure.
#[cfg(all(
    any(unix, windows),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn fiber_main(rec: u64) -> ! {
    // SAFETY: `rec` is the address of the boxed record `fiber_init` made and the map keeps.
    let (interp, program, entry, data, key) = unsafe {
        let rec = &*(rec as *const FiberRec);
        (rec.interp, rec.program, rec.entry, rec.data, rec.key)
    };

    // SAFETY: the interpreter and program outlive every fiber that runs.
    let (interp, program) = unsafe { (&mut *interp, &*program) };

    // Nothing below this frame can unwind: a panic is carried to the context the chain of fibers
    // started in, and goes on there.
    let end = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        interp.run_fiber(program, key, entry, data)
    }));

    interp.fiber_died(key, end)
}

#[cfg(all(
    test,
    any(unix, windows),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
mod tests {
    use super::*;
    use crate::program_memory::HostAddr;

    /// A fiber's region commits only part of its native stack on Windows, so a thousand fibers do
    /// not need a thousand full stacks of commit charge; `grow` commits the rest as calls go deeper,
    /// and a fully grown stack holds `FIBER_DEPTH` calls.
    #[test]
    fn a_native_stack_grows_to_its_full_depth() {
        let mut region = Region::new(Reserved(GUARD.0 + NATIVE_STACK.0 + VALUE_STACK.0)).unwrap();
        let initial = region.capacity();

        assert!(initial > 0, "a new fiber must be able to call");

        if cfg!(windows) {
            assert!(
                initial < FIBER_DEPTH,
                "Windows commits the native stack as it is used"
            );
        }

        let mut steps = 0;

        while region.grow() {
            steps += 1;
            assert!(region.capacity() >= initial);
        }

        assert_eq!(region.capacity(), FIBER_DEPTH);
        assert_eq!(region.committed_low, region.floor());
        assert_eq!(steps > 0, cfg!(windows));

        // SAFETY: the lowest usable byte of the native stack is committed now.
        unsafe { (region.floor() as *mut u8).write(1) };
    }

    /// A value stack that starts with part of its memory committed commits the rest as frames
    /// reach it, and ends at its reservation.
    #[test]
    fn a_value_stack_grows_into_its_reservation() {
        use super::super::host_pages::{self, Access};
        const BYTES: usize = 256 << 10;

        let base = host_pages::reserve(BYTES).unwrap();

        assert!(host_pages::commit(base, 16 << 10, Access::ReadWrite));
        let mut stack =
            ValueStack::borrowed(HostAddr(base as u64), Committed(16 << 10), Reserved(BYTES));

        assert!(stack.grow_to(40 << 10, Committed(16 << 10)));
        assert_eq!(stack.len() * 8, 48 << 10);
        // SAFETY: the words up to `len` are committed.
        unsafe { (base as *mut u8).add((48 << 10) - 1).write(1) };

        assert!(stack.grow_to(BYTES as u64, Committed(16 << 10)));
        assert_eq!(stack.len() * 8, BYTES);
        assert!(!stack.grow_to(BYTES as u64 + 1, Committed(16 << 10)));
        host_pages::release(base, BYTES);
    }

    /// A call that runs inside another frame's op may commit more of a stack: what that frame
    /// compares its loads and stores with stays the same, and memory past the live frames stays dead.
    #[test]
    fn a_growing_value_stack_leaves_the_checks_of_a_running_frame_alone() {
        use super::super::host_pages::{self, Access};
        const BYTES: usize = 256 << 10;

        let base = host_pages::reserve(BYTES).unwrap();

        assert!(host_pages::commit(base, 16 << 10, Access::ReadWrite));
        let mut interp = Interp::native(crate::layout::DataLayout::host());

        interp.stack =
            ValueStack::borrowed(HostAddr(base as u64), Committed(16 << 10), Reserved(BYTES));
        interp.sp = 64;
        let checks = interp.frame_checks();

        assert!(interp.stack.grow_to(20 << 10, Committed(16 << 10)));
        interp.assert_frame_checks(&checks);
        assert!(interp.dead_stack(HostAddr((base + BYTES - 8) as u64)));
        assert!(!interp.dead_stack(HostAddr((base + BYTES) as u64)));
        interp.stack = ValueStack::default();
        host_pages::release(base, BYTES);
    }

    /// A panic in a fiber goes on in the context that switched to it, as one outside a fiber does,
    /// so the thread ends instead of staying on the fiber's stack.
    #[test]
    fn a_panic_in_a_fiber_goes_on_where_the_fiber_was_started() {
        const THREAD: u64 = 0x5000;
        const FIBER: u64 = 0x6000;
        const ENTRY: u64 = 0x7000;

        let mut interp = Interp::native(crate::layout::DataLayout::host());
        let sig = crate::ir::Sig {
            params: vec![crate::ir::Ty::Ptr],
            returns: Vec::new(),
            conv: crate::ir::Conv::C,
            c_varargs: false,
            c_fixed: 1,
            c_abi: None,
        };
        let mut entry = crate::ir::Builder::new("entry".into(), sig).finish();

        // Code that goes to a block it does not have is a bug in the compiler, which panics.
        entry.blocks[0].term = crate::ir::Term::Jump(crate::ir::BlockId(9));
        let program = Program {
            funcs: vec![Some(entry)],
            ..Program::default()
        };

        interp.thunk_funcs.insert(ENTRY, FuncId(0));
        assert!(interp.fiber_init(&program, FIBER, ENTRY, 0).is_ok());

        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            interp.fiber_switch(&program, THREAD, FIBER)
        }));

        assert!(panicked.is_err());
    }
}
