//! What is worked out about a foreign procedure by its name, once, on its first call.
use super::answers;
use super::reach::{Reach, reach};
use super::{COVERAGE_MARK, ends_process};
use crate::interp::memory::MemoryCheck;
use crate::interp::thread_calls::Emulated;
#[cfg(not(target_arch = "wasm32"))]
use crate::interp::windows_native::WindowsCall;
use crate::interp::{Interp, StandIn};
use crate::ir::{ForeignId, Program};

/// C functions whose calls leave nothing observable outside the interpreter's memory, so a
/// compile-time run that made only these can be repeated (see `Interp::effects`).
const UNOBSERVABLE_SYMBOLS: &[&str] = &[
    "malloc",
    "calloc",
    "realloc",
    "free",
    "posix_memalign",
    "aligned_alloc",
    "memcpy",
    "memmove",
    "memset",
    "memcmp",
    "strlen",
    "strcmp",
    "strncmp",
];

/// Foreign procedures that never release memory, so the pages `probe` found accessible stay so.
const KEEPS_MEMORY_SYMBOLS: &[&str] = &[
    "malloc",
    "calloc",
    "posix_memalign",
    "aligned_alloc",
    "memcpy",
    "memmove",
    "memset",
    "memcmp",
    "memchr",
    "strlen",
    "strcmp",
    "strncmp",
    "strchr",
    "strrchr",
    "strstr",
    "strcpy",
    "strncpy",
    "getenv",
    "read",
    "write",
    "clock_gettime",
    "gettimeofday",
    "mach_absolute_time",
    "abs",
    "labs",
    "sqrt",
    "sqrtf",
    "sin",
    "sinf",
    "cos",
    "cosf",
    "tan",
    "tanf",
    "atan2",
    "atan2f",
    "pow",
    "powf",
    "floor",
    "ceil",
    "fmod",
    "log",
    "exp",
];

/// Is this a Linux `syscall(number, ...)` that never releases memory? `io_uring_enter` (426, the
/// same on every CPU with `io_uring`) runs once per scheduler poll in `Extensions/Io`, and the
/// completion-ring atomics after it would otherwise ask about their pages again, which means
/// reading all of `/proc/self/maps`: with thousands of fiber stacks that was most of the run.
pub(super) fn keeps_memory_syscall(symbol: &str, args: &[u64]) -> bool {
    const IO_URING_ENTER: u64 = 426;
    cfg!(target_os = "linux") && symbol == "syscall" && args.first() == Some(&IO_URING_ENTER)
}

/// What answers a foreign procedure's calls, found by its name on the first one.
#[derive(Clone, Copy, Default)]
pub(in crate::interp) struct ForeignTarget {
    /// The host's own stand-in for it.
    pub(super) stand_in: Option<StandIn>,
    pub(super) check: Option<MemoryCheck>,
    /// The procedure the thread schedulers answer.
    pub(super) thread: Option<Emulated>,
    /// What the machine does for a program of another system that calls it.
    #[cfg_attr(
        target_arch = "wasm32",
        expect(dead_code, reason = "the browser answers none")
    )]
    pub(super) answered: Option<answers::Answered>,
    /// What it does for a program of Windows.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) windows: Option<WindowsCall>,
}

/// What a foreign call does to the interpreter's view of the world (`Interp::foreign_effects`).
/// Set once the symbol has been looked at.
const CLASSIFIED: u8 = 1;

/// The call never releases memory.
pub(super) const KEEPS_MEMORY: u8 = 2;

/// The call can have effects outside the interpreter's memory.
pub(super) const OBSERVABLE: u8 = 4;

/// The call only computes from its arguments (`unit_events::is_pure_foreign`).
pub(super) const PURE: u8 = 8;

/// The symbol is one the interpreter may answer itself or watch (`is_special`): the others go
/// straight to native code.
pub(super) const SPECIAL: u8 = 16;

/// The call returns in a new process ([`FORKING_SYMBOLS`]).
pub(super) const FORKS: u8 = 32;

/// The C library procedures that return in a new process, with the result 0 there.
const FORKING_SYMBOLS: [&str; 4] = ["fork", "vfork", "forkpty", "daemon"];

/// The call is to the target's C library, of another OS than the host's, and the host
/// answers it (`Reach::Answered`, `answers`).
pub(super) const ANSWERED: u8 = 64;

/// The call is to the target's C library, of another POSIX OS than the host's, and runs
/// natively: `errno` passes through the program's own cell.
pub(super) const TRANSLATES_ERRNO: u8 = 128;

/// Is `symbol` one `call_foreign` treats specially by name, before native code runs: the
/// executable-path queries, thread and synchronisation procedures, and the calls that end or
/// crash the process?
pub(super) fn is_special(symbol: &str) -> bool {
    crate::interp::executable_path::handles(symbol)
        // The browser has no Win32 scheduler.
        || match Emulated::from_name(symbol) {
            Some(Emulated::Posix(_)) => true,
            Some(Emulated::Win32(_)) => cfg!(not(target_arch = "wasm32")),
            None => false,
        }
        || ends_process(symbol)
        || matches!(symbol, "abort" | "atexit" | COVERAGE_MARK)
}

impl Interp {
    /// What answers foreign procedure `id`'s calls; `foreign_effects` has looked at it.
    pub(super) fn foreign_target(&self, id: ForeignId) -> ForeignTarget {
        self.foreign_targets[id.0 as usize]
    }

    /// The flags (`KEEPS_MEMORY` and the others) of foreign procedure `id`, from its symbol the
    /// first time.
    #[inline]
    pub(super) fn foreign_effects(&mut self, program: &Program, id: ForeignId) -> u8 {
        match self.foreign_flags.get(id.0 as usize) {
            Some(&flags) if flags != 0 => flags,
            _ => self.classify_foreign(program, id),
        }
    }

    #[cold]
    fn classify_foreign(&mut self, program: &Program, id: ForeignId) -> u8 {
        let symbol = program.foreigns[id.0 as usize].symbol.as_str();
        let mut flags = CLASSIFIED;

        if KEEPS_MEMORY_SYMBOLS.contains(&symbol) {
            flags |= KEEPS_MEMORY;
        }

        if !UNOBSERVABLE_SYMBOLS.contains(&symbol) {
            flags |= OBSERVABLE;
        }

        if crate::interp::unit_events::is_pure_foreign(symbol) {
            flags |= PURE;
        }

        if is_special(symbol) {
            flags |= SPECIAL;
        }

        if FORKING_SYMBOLS.contains(&symbol) {
            flags |= FORKS;
        }

        match reach(program, &program.foreigns[id.0 as usize]) {
            Some(Reach::Answered) => flags |= ANSWERED,
            Some(Reach::Native | Reach::Renamed(_)) => flags |= TRANSLATES_ERRNO,
            _ => {}
        }

        if self.foreign_flags.len() <= id.0 as usize {
            self.foreign_flags.resize(id.0 as usize + 1, 0);
            self.foreign_targets
                .resize(id.0 as usize + 1, ForeignTarget::default());
        }

        self.foreign_flags[id.0 as usize] = flags;
        self.foreign_targets[id.0 as usize] = ForeignTarget {
            stand_in: self.host.stand_in(symbol),
            check: MemoryCheck::of(symbol),
            answered: answers::Answered::from_name(symbol),
            thread: Emulated::from_name(symbol),
            #[cfg(not(target_arch = "wasm32"))]
            windows: WindowsCall::from_name(symbol),
        };
        flags
    }
}
