//! IR interpreter. Runs `#run` code at compile time and whole programs in
//! scripting mode and in the browser.
//!
//! Memory is real: pointers are host addresses, globals and stack slots live
//! in host allocations, and foreign procedures are called natively (or
//! through `Host` shims where no dynamic linker exists, e.g. wasm). Procedure
//! values are tagged non-canonical addresses that only the interpreter can
//! call, except `#c_call` procedures under native linking, whose values are
//! C-callable thunks (`native/callbacks.rs`).

mod atomics;
mod code;
mod compile_calls;
pub mod unit_events;
pub(crate) use compile_calls::CompileCall;
#[cfg(not(target_arch = "wasm32"))]
mod crash;
mod errno;
pub use calls::CLOSED;
#[cfg(not(target_arch = "wasm32"))]
pub use crash::CRASH_STATUS;
mod addresses;
mod arith;
mod calls;
#[cfg(test)]
mod contention_tests;
mod debug;
mod debug_inspect;
mod debug_threads;
mod executable_path;
mod fibers;
mod foreign;
mod frames;
mod globals;
pub(crate) mod guard;
mod heap_arena;
mod host;
mod host_insts;
mod host_pages;
mod inline;
pub mod inspect;
mod intrinsics;
#[cfg(all(
    debug_assertions,
    any(unix, windows),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
pub mod native_frame;
use intrinsics::wide_int_is_fast;
mod ir_fallback;
mod lanes;
mod last_error;
pub mod line_cover;
mod memory;
mod native;
#[cfg(windows)]
pub(crate) use native::archive_has_no_dll;
pub mod note_watch;
mod platform;
mod posix;
mod probe;
mod proc_addr;
mod process;
pub mod profile;
mod read_only;
mod rets;
mod sandbox;
mod thread_sync;
#[cfg(not(target_arch = "wasm32"))]
mod threads;
mod threads_inline;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod threads_inline_tests;
mod trap;
mod window;
mod windows;
mod windows_memory;
mod windows_native;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

pub use heap_arena::has_heap_arena;
#[cfg(target_os = "macos")]
pub use native::main_thread;
pub use native::{
    add_library_dir, extra_library_dirs, homebrew_lib_dir, library_dirs, missing_library,
    set_library_dirs, set_missing_libraries,
};
pub use sandbox::{SandboxHost, SharedHost};
#[cfg(not(target_arch = "wasm32"))]
pub use threads::DEADLOCK_GRACE;

use self::addresses::AddressMap;
pub(super) use self::arith::{bin_total, cmp_shifted, divides, shift_of};
use self::arith::{conv, int_bin, mask};
use self::calls::{FrameExit, suspended};
use self::frames::{ExecState, Frame, ValueStack};
use self::globals::GlobalMem;
pub(crate) use self::globals::ZeroedBlock;
pub use self::host::{Effects, Hook, Host, LocationLayout, NativeHost, PendingDataGlobal};
pub use self::rets::Rets;
pub use self::trap::{Trap, TrapDetails, TrapFrame, TrapKind};
pub use self::window::Window;
use crate::fxhash::HashMap;
#[cfg(not(target_arch = "wasm32"))]
use crate::ir::Ty;
use crate::ir::{self, FuncId, GlobalId, Program};

/// Tag bits marking an interpreted procedure address.
pub const FUNC_TAG: u64 = 0xFEED_0000_0000_0000;

/// Tag bits for foreign procedures that have no native address.
pub const FOREIGN_TAG: u64 = 0xFEEE_0000_0000_0000;

const TAG_MASK: u64 = 0xFFFF_0000_0000_0000;

const STACK_SIZE: usize = 32 << 20;
const MAX_DEPTH: usize = 20_000;

/// Word `i` of a call's arguments (or of an incoming stack area), or 0 when the call passed fewer.
///
/// A Win32 or syscall declaration can pass fewer words than the callee reads (an optional
/// out-parameter the caller left off, a trailing flags word), so a missing word reads as 0, the
/// value of an argument the caller did not set, rather than failing the call.
#[inline]
fn word_or_zero(words: &[u64], i: usize) -> u64 {
    words.get(i).copied().unwrap_or(0)
}

type Res<T> = std::result::Result<T, Trap>;

/// A running procedure and the location it was called from (`Interp::calls`).
type Call = (FuncId, Option<(u32, u32, u32)>);

/// Nanoseconds spent inside outermost compile-time calls (`#run`, metaprograms, macros),
/// summed over every interpreter; `-timings_raw` reports it as the `interp` phase.
static COMPILE_TIME_NANOS: AtomicU64 = AtomicU64::new(0);

static COMPILE_TIME_CALLS: AtomicU64 = AtomicU64::new(0);

/// Wall time compile-time code has spent running so far and how many outermost calls that
/// took. It includes any compilation the code itself triggers (a metaprogram building a
/// workspace), so it overlaps `front end`.
pub fn compile_time_spent() -> (std::time::Duration, u64) {
    (
        std::time::Duration::from_nanos(COMPILE_TIME_NANOS.load(Ordering::Relaxed)),
        COMPILE_TIME_CALLS.load(Ordering::Relaxed),
    )
}

/// A code `compiler_get_code` made.
pub struct MadeCode {
    /// Index into `Interp::codes`.
    pub id: usize,
    /// The code whose scope it takes.
    pub scope_from: usize,
    /// The text its spans point into, until the compiler adopts it.
    pub source: std::sync::Arc<str>,
    /// Every value its conversion read: a repeated run that reads the same makes the same code.
    pub fingerprint: Box<[u8]>,
}

/// The compile-time interpreter: runs IR procedures against a simulated address space, sending
/// output and platform requests to a `Host`.
pub struct Interp {
    /// How the program's data is laid out in memory.
    layout: crate::layout::DataLayout,
    /// The host region program addresses are offsets into, for a target whose pointers are
    /// narrower than the host's; `None` when program addresses are host addresses.
    window: Option<std::sync::Arc<Window>>,
    /// How program addresses map to host memory and how wide they are.
    addresses: AddressMap,
    /// The host's heap for the program, where a freed block is known (`heap_arena`).
    heap: heap_arena::HeapView,
    /// Whether program memory holds multi-byte values in the other byte order than the host:
    /// loads and stores of integers and floats swap their bytes.
    swap_bytes: bool,
    /// Loads and stores of program memory at host addresses.
    memory: crate::program_memory::ProgramMemory,
    /// Blocks of program memory the interpreter made for the program to read (names, tables)
    /// and keeps until it is dropped.
    kept: Vec<ZeroedBlock>,
    stack: ValueStack,
    sp: u64,
    globals: Vec<Option<GlobalMem>>,
    /// start address -> (end, global) for address lookups.
    ranges: BTreeMap<u64, (u64, GlobalId)>,
    /// Where the `read_only` globals live: memory interpreted code may not write.
    read_only: read_only::ReadOnlyData,
    /// Each procedure's frame layout and code, built on its first call. Frames are boxed and
    /// never freed while the interpreter lives (one replaced moves to `retired`), so a
    /// running procedure's frame stays where it is.
    frames: Vec<Option<Box<Frame>>>,
    #[allow(clippy::vec_box)] // The boxes are what keeps the frames in place.
    retired: Vec<Box<Frame>>,
    /// Resolved foreign symbols by `ForeignId` (0 = not resolved yet).
    foreign_addrs: Vec<u64>,
    /// What each foreign procedure's calls do (`foreign_effects`); 0 until looked at.
    foreign_flags: Vec<u8>,
    /// What the run in progress did that a cached module could not replay (`unit_events`).
    pub unit_events: unit_events::UnitEvents,
    /// How each foreign procedure is called, made on its first native call.
    foreign_plans: Vec<Option<std::sync::Arc<foreign::ForeignPlan>>>,
    /// How many of the program's libraries `load_required_libraries` has looked at.
    libraries_loaded: usize,
    libraries: HashMap<usize, Result<Option<native::Library>, String>>,
    windows: windows_native::NativeWindows,
    /// What compile-time calls to the C library of another POSIX OS than the host's keep.
    #[cfg(unix)]
    posix: posix::native::NativePosix,
    /// `#compiler` procedures handled by the compiler, indexed by `FuncId` (checked on every call).
    pub hooks: Vec<Option<Hook>>,
    pub(crate) public_bindings: Vec<crate::build::public_api::Binding>,
    pub(crate) public_api_state: crate::build::public_api::State,
    pub(crate) host: Box<dyn Host>,
    depth: usize,
    /// See `ExecState::depth_deficit` and `native_growth`.
    depth_deficit: usize,
    native_growth: usize,
    /// The procedures running, outermost first, each with the location it was called from:
    /// what a crash in native code reports (`crash.rs`).
    calls: Vec<Call>,
    loc: Option<(u32, u32, u32)>,
    /// Inside procedures without a stack trace node (`Some`): the location of the call that
    /// entered them from a traced procedure. A traced call made there reports that line for
    /// the caller's node, not a line of the untraced callee's source.
    trace_loc: Option<Option<(u32, u32, u32)>>,
    /// True while evaluating compile-time code (`#compile_time`).
    pub compile_time: bool,
    /// The executable `jaic` would write for the program `jaic -interp` is running: what the
    /// program's own executable-path queries return (not `jaic`'s path), so paths relative to
    /// the executable (`../assets`) work the same in both. `None`: no substitution.
    pub run_executable: Option<String>,
    /// The arguments `jaic -interp` hands the program (`argv`): what its Windows command-line
    /// query (`GetCommandLineW`) returns while `run_executable` is set, not `jaic`'s own.
    pub run_arguments: Vec<String>,
    /// `run_arguments` as a Windows command line, made on the first query and kept for the
    /// rest of the process, as the OS keeps its own.
    run_command_line: Option<u64>,
    /// The table `get_type_table()` gives compile-time code: address and count of descriptor
    /// pointers, kept in program memory (earlier ones stay for runs still using them).
    pub ct_type_table: (u64, u64),
    /// `compiler_set_type_info_flags` calls (type descriptor global, flags) not applied yet.
    pub pending_type_flags: Vec<(GlobalId, u32)>,
    /// This interpreter belongs to a host twin. A `Compiler`-module operation that reads or
    /// changes state the target program owns (type table, type info flags, global data) sets
    /// `twin_declined` and traps, so the run is repeated on the target compiler.
    pub in_host_twin: bool,
    pub twin_declined: bool,
    /// Declaration of each struct whose descriptor exists: file path, line, column
    /// (`compiler_get_struct_location`).
    pub struct_locations: crate::fxhash::HashMap<GlobalId, (std::sync::Arc<str>, i64, i64)>,
    /// Workspace registry for the `Compiler` module, when the embedder has one. Not an owner:
    /// the registry owns compilers (and an observer's kept ones) that point back here, so the
    /// embedder that created it holds the only strong handle.
    workspaces_ref: Option<crate::shared::WeakShared<crate::build::Workspaces>>,
    /// Bodies of the compiler's `Code` values, by `CodeId`.
    pub codes: Vec<std::sync::Arc<crate::ast::CodeBody>>,
    /// Codes made by compile-time code (`compiler_get_code`). The compiler adopts them lazily.
    pub made_codes: Vec<MadeCode>,
    /// Data globals made by `register_data_global` that the compiler has not yet bound to a global
    /// with `adopt_data_global`.
    pub pending_data_globals: Vec<PendingDataGlobal>,
    data_segment_tags: HashMap<GlobalId, u16>,
    /// The codes the current compile-time run made, in order, and how many of them its
    /// current attempt has made again: a repeated run (`export_request`) replays the earlier
    /// attempt, so its `compiler_get_code` calls give the codes the earlier one got.
    pub run_codes: (Vec<usize>, usize),
    /// Codes handed to `compiler_get_nodes`, newest last: the scopes a made code without
    /// its own scope falls back on for names its insertion site does not have.
    pub nodes_codes: Vec<usize>,
    /// Observable effects so far: output, foreign calls, workspace changes. A compile-time
    /// run is repeated (to serve `export_request`) only while this has not changed.
    pub effects: u64,
    /// Reads of what is outside the program and not a foreign call: the clock, the compiler's
    /// own state. A run that made any cannot be answered from an earlier one.
    pub ambient: u64,
    /// `effects` when the current compile-time run started; `None` outside one.
    pub run_effects: Option<u64>,
    /// The procedures the running program registered with `atexit`, first registered first.
    exit_hooks: Vec<FuncId>,
    /// Set with a trap when `compiler_get_nodes` needs the compiler to export a code with
    /// resolved names and types (the compiler does, then runs the code again).
    pub export_request: Option<usize>,
    /// The function a trap found without a body (the compiler may lower it and run again).
    pub missing_func: Option<FuncId>,
    defer_missing_bodies: bool,
    /// By file index, the files whose procedures compile-time code may not enter (an untrusted
    /// workspace's own); empty when none are refused.
    refused_files: Vec<bool>,
    callable_request: Option<(FuncId, bool)>,
    /// The `#dynamic_specialize` site and argument address compile-time code waits at, and then
    /// the `Type` the compiler answered with, for the instruction to return when it runs again.
    specialize_request: Option<(u32, u64)>,
    specialized: Option<u64>,
    inspected_callables: crate::fxhash::HashSet<FuncId>,
    ready_callables: crate::fxhash::HashSet<FuncId>,
    /// Those typed exports (root record, node records), by code index, in the order the
    /// run asks for them: each `compiler_get_nodes` call gets nodes of its own, which it may
    /// edit. `code_export_cursor` counts the ones this run took; it starts over on each run.
    pub code_exports: HashMap<usize, Vec<(i64, Vec<i64>)>>,
    pub code_export_cursor: HashMap<usize, usize>,
    /// Set in the child process after compile-time code calls `fork`.
    forked_child: bool,
    /// Stack trace node data per procedure (`Stack_Trace_Procedure_Info`), built on first call.
    /// `Stack_Trace_Procedure_Info` addresses by `FuncId` (0 = not made yet).
    trace_infos: Vec<u64>,
    /// Which procedures need no stack trace node (`stack_trace::QuietCache`).
    quiet: crate::stack_trace::QuietCache,
    /// The bodies of `inline` procedures, ready to build into their callers (`inline.rs`).
    inline_bodies: inline::Bodies,
    /// Threads of the running program and the gate C callbacks enter through: made by the
    /// first thread, lock or thunk (`threads::Shared`).
    native: platform::NativeState,
    /// Raised while a thread waits for the baton. The running thread offers it at its next
    /// step (`tick`), so only a program with a second interpreted thread pays for a check at
    /// each block (`multi`).
    baton_wanted: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Basic blocks run since the last preemption check (`threads::preempt`).
    /// Threads of the running program when the host schedules them cooperatively.
    isched: Option<Box<threads_inline::InlineSched>>,
    /// More than one thread exists: `run` offers the baton to the others now and then.
    multi: bool,
    /// `Interp::call`s (and C callbacks) running: the sandbox scheduler switches threads only
    /// in the outermost one, where every Rust frame of a thread is resumable.
    call_nesting: u32,
    /// While a thread suspends (`TrapKind::Suspended`): the op where the innermost `run_code`
    /// stopped, for `exec` to save.
    suspend_at: Option<usize>,
    /// The frames of the suspending thread saved so far, innermost first.
    captured: Vec<threads_inline::SuspFrame>,
    /// Steps left to run before execution traps (editors bound compile-time code).
    pub step_budget: Option<u64>,
    /// When set, each top-level compile-time evaluation starts with this many steps in
    /// `step_budget` (`begin_evaluation`) instead of drawing on what the last one left.
    pub eval_steps: Option<u64>,
    /// This interpreter runs for a compile-time evaluation of another one (a workspace a
    /// metaprogram drives): its evaluations draw on the budget it was handed, not their own.
    pub nested_eval: bool,
    /// How many times the budget ran out. Sema reads it to tell a run that was cut off (which
    /// would be cut off again) from one that merely waits for something.
    pub budget_traps: u64,
    /// The pages of program memory the compiler found accessible (see `probe`).
    probe: Box<probe::Probe>,
    /// Blocks and instructions run in the current frame (`-profile`, see `profile`).
    frame_blocks: u64,
    frame_insts: u64,
    profile: Option<Box<profile::Counts>>,
    /// The value of each procedure in interpreted code, by `FuncId` (0 = not decided yet):
    /// see `proc_value`.
    proc_values: Vec<u64>,
    /// Thunk address -> procedure, for every thunk this interpreter made.
    thunk_funcs: HashMap<u64, FuncId>,
    /// The procedures of `thunk_funcs`, in the order their thunks were made.
    /// Thunks made since the last foreign call, which C has not been able to see yet. One that
    /// starts a Jai thread (`pthread_create`, `CreateThread`) leaves the list, since the
    /// scheduler runs it; the next foreign call hands the rest to C (`hand_thunks_to_c`).
    /// Value stacks for procedures C calls back, reused.
    /// Fibers by the address of their `Fiber_Context` (`fibers.rs`).
    #[cfg(all(
        any(unix, windows),
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    fibers: HashMap<u64, Box<fibers::FiberRec>>,
    /// A trap a fiber ended in, for the context that started it to return.
    #[cfg(all(
        any(unix, windows),
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    fiber_trap: Option<Trap>,
    /// `release_code` ran: no code runs anymore.
    closed: bool,
    /// Calls asked of the interpreter after it was closed, each of which trapped.
    refused_calls: u64,
    /// The lines run, for `-interp -coverage`; `None` when it is off.
    lines: Option<Box<line_cover::Lines>>,
    /// Which notes the program reads, for the editor; `None` when nothing asked
    /// (`watch_notes`).
    pub note_watch: Option<Box<note_watch::NoteWatch>>,
    /// The debugger attached to this process (`-debug_compile_time`); `None` without one.
    debug: Option<Box<debug::DebugState>>,
}

/// Empty read-only data for a program whose memory is `window` (or host memory).
fn read_only_in(window: Option<&std::sync::Arc<Window>>) -> read_only::ReadOnlyData {
    window.map_or_else(
        read_only::ReadOnlyData::default,
        read_only::ReadOnlyData::in_window,
    )
}

impl Interp {
    /// The workspace registry compile-time code reaches the `Compiler` module through, while
    /// its owner is alive.
    pub fn workspaces(&self) -> Option<crate::build::SharedWorkspaces> {
        self.workspaces_ref.as_ref()?.upgrade()
    }

    /// Reach the `Compiler` module through `workspaces` without keeping it alive.
    pub fn link_workspaces(&mut self, workspaces: &crate::build::SharedWorkspaces) {
        self.workspaces_ref = Some(crate::shared::Shared::downgrade(workspaces));
    }

    /// Cut the link to the workspace registry.
    pub fn unlink_workspaces(&mut self) {
        self.workspaces_ref = None;
    }

    /// An interpreter that runs on this machine's own services.
    pub fn native(layout: crate::layout::DataLayout) -> Self {
        Self::new(Box::new(NativeHost), layout)
    }

    /// How the program's data is laid out in memory.
    pub fn data_layout(&self) -> &crate::layout::DataLayout {
        &self.layout
    }

    /// Compile time is over and the program is about to run unbounded (`jaic -interp`): the
    /// budget of compile-time runs, and what the last of them left, no longer apply. A budget
    /// that was set stays counted, so the steps still look for a stop request, but cannot run
    /// out. A host that bounds the running program (the browser) keeps its budget instead.
    ///
    /// ```
    /// let mut interp = jaic::interp::Interp::native(jaic::layout::DataLayout::host());
    /// interp.eval_steps = Some(10);
    /// interp.begin_evaluation();
    /// interp.end_compile_time_budget();
    /// assert_eq!(
    ///     (interp.eval_steps, interp.step_budget),
    ///     (None, Some(u64::MAX))
    /// );
    /// ```
    pub fn end_compile_time_budget(&mut self) {
        self.eval_steps = None;

        if self.step_budget.is_some() {
            self.step_budget = Some(u64::MAX);
        }
    }

    /// A top-level compile-time evaluation starts: it gets its own `eval_steps` when the
    /// interpreter has them. Returns the steps left, to measure the cost against.
    pub fn begin_evaluation(&mut self) -> Option<u64> {
        if let Some(limit) = self.eval_steps
            && !self.nested_eval
        {
            self.step_budget = Some(limit);
        }

        self.step_budget
    }

    /// Hand `other` (an interpreter that runs part of the evaluation going on here) the
    /// budget: what is left, and whether its evaluations are nested in this one's.
    pub fn lend_budget(&self, other: &mut Interp, nested: bool) {
        other.step_budget = self.step_budget;
        other.eval_steps = self.eval_steps;
        other.nested_eval = nested || self.nested_eval;
        other.budget_traps = 0;
    }

    /// Take back what `lend_budget` lent, with the exhaustions that happened meanwhile.
    pub fn take_back_budget(&mut self, other: &Interp) {
        self.step_budget = other.step_budget;
        self.budget_traps += other.budget_traps;
    }

    /// Runs the program's host calls on `host`, which gets the program's address window.
    pub fn set_host(&mut self, mut host: Box<dyn Host>) {
        if let Some(window) = &self.window {
            host.attach_window(window);
        }

        self.heap = host.heap_view();
        self.host = host;
    }

    /// The pointer size of the program's address space in bytes, 8 when it is the host's: the
    /// width `proc_addr` encodes procedure values for.
    pub(super) fn proc_width(&self) -> u8 {
        self.addresses.pointer_size()
    }

    /// An interpreter whose program memory is laid out as `layout` says.
    pub fn new(mut host: Box<dyn Host>, layout: crate::layout::DataLayout) -> Self {
        if host.native_linking() {
            native::waits::prepare();
        }

        let window = layout.is_narrow().then(|| {
            Window::shared(layout.pointer_size).expect(
                "cannot reserve address space for a program with narrow pointers: it needs 3 GiB of virtual memory",
            )
        });

        if let Some(window) = &window {
            host.attach_window(window);
        }

        let heap = host.heap_view();
        let read_only = read_only_in(window.as_ref());
        let addresses = window.as_ref().map_or(AddressMap::HOST, |w| w.addresses());
        // SAFETY: the interpreter passes `memory` only addresses the program formed (after
        // `AddressMap::host`) and its own allocations of program memory, and every thread that
        // runs interpreted code has the crash handler (`crash`, `guard`) to turn a fault into a trap.
        #[allow(unsafe_code)]
        let memory = unsafe { crate::program_memory::ProgramMemory::new() };

        Self {
            layout,
            window,
            memory,
            swap_bytes: matches!(layout.endian, crate::layout::Endian::Big)
                != cfg!(target_endian = "big"),
            addresses,
            heap,
            kept: Vec::new(),
            stack: ValueStack::default(),
            sp: 0,
            globals: Vec::new(),
            ranges: BTreeMap::new(),
            read_only,
            frames: Vec::new(),
            retired: Vec::new(),
            foreign_addrs: Vec::new(),
            libraries: HashMap::default(),
            windows: windows_native::NativeWindows::default(),
            #[cfg(unix)]
            posix: posix::native::NativePosix::default(),
            hooks: Vec::new(),
            public_bindings: Vec::new(),
            public_api_state: crate::build::public_api::State::default(),
            host,
            depth: 0,
            depth_deficit: 0,
            native_growth: 0,
            calls: Vec::new(),
            loc: None,
            trace_loc: None,
            compile_time: true,
            foreign_flags: Vec::new(),
            unit_events: unit_events::UnitEvents::default(),
            foreign_plans: Vec::new(),
            libraries_loaded: 0,
            run_executable: None,
            run_arguments: Vec::new(),
            run_command_line: None,
            ct_type_table: (0, 0),
            pending_type_flags: Vec::new(),
            in_host_twin: false,
            twin_declined: false,
            struct_locations: crate::fxhash::HashMap::default(),
            workspaces_ref: None,
            codes: Vec::new(),
            made_codes: Vec::new(),
            pending_data_globals: Vec::new(),
            data_segment_tags: HashMap::default(),
            run_codes: (Vec::new(), 0),
            nodes_codes: Vec::new(),
            effects: 0,
            ambient: 0,
            run_effects: None,
            exit_hooks: Vec::new(),
            export_request: None,
            missing_func: None,
            defer_missing_bodies: false,
            refused_files: Vec::new(),
            callable_request: None,
            specialize_request: None,
            specialized: None,
            inspected_callables: crate::fxhash::HashSet::default(),
            ready_callables: crate::fxhash::HashSet::default(),
            code_exports: HashMap::default(),
            code_export_cursor: HashMap::default(),
            forked_child: false,
            trace_infos: Vec::new(),
            quiet: crate::stack_trace::QuietCache::default(),
            inline_bodies: inline::Bodies::default(),
            baton_wanted: std::sync::Arc::default(),
            native: platform::NativeState::default(),
            isched: None,
            multi: false,
            call_nesting: 0,
            suspend_at: None,
            captured: Vec::new(),
            step_budget: None,
            eval_steps: None,
            nested_eval: false,
            budget_traps: 0,
            probe: Box::default(),
            frame_blocks: 0,
            frame_insts: 0,
            profile: profile::enabled().then(Default::default),
            proc_values: Vec::new(),
            thunk_funcs: HashMap::default(),
            #[cfg(all(
                any(unix, windows),
                any(target_arch = "x86_64", target_arch = "aarch64")
            ))]
            fibers: HashMap::default(),
            #[cfg(all(
                any(unix, windows),
                any(target_arch = "x86_64", target_arch = "aarch64")
            ))]
            fiber_trap: None,
            closed: false,
            refused_calls: 0,
            lines: line_cover::enabled().then(Default::default),
            note_watch: None,
            debug: debug::DebugState::attached(),
        }
    }

    /// Start noting which notes the program reads (see `note_watch`).
    pub fn watch_notes(&mut self) {
        if self.note_watch.is_none() {
            self.note_watch = Some(Box::default());
        }
    }

    /// Whether `addr..addr + len` may hold a watched note's text.
    #[inline(always)]
    fn near_note(&self, addr: u64, len: u64) -> bool {
        self.note_watch.as_ref().is_some_and(|w| w.near(addr, len))
    }

    /// The program read `addr..addr + len`, which may hold watched notes' text, at `self.loc`.
    #[cold]
    #[inline(never)]
    fn note_read(&mut self, addr: u64, len: u64) {
        let stack: Vec<note_watch::Loc> = self
            .loc
            .into_iter()
            .chain(self.calls.iter().rev().filter_map(|c| c.1))
            .collect();

        if let Some(watch) = self.note_watch.as_mut() {
            watch.read(addr, len, &stack);
        }
    }

    /// Stop running code for good: every later call traps. Drops the procedures' frames (their
    /// bodies were released), the value stacks and the globals' memory (a global asked for
    /// again is made anew); nothing may be running.
    /// `release_code` ran: no code runs anymore.
    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// How many calls were asked of it after it closed (see `is_closed`): an editor check that
    /// made one answers for a compile that would have run the code.
    pub fn refused_calls(&self) -> u64 {
        self.refused_calls
    }

    pub fn release_code(&mut self) {
        self.closed = true;
        self.windows = windows_native::NativeWindows::default();
        self.frames = Vec::new();
        self.retired = Vec::new();
        self.globals = Vec::new();
        self.ranges = BTreeMap::new();

        if self.window.is_some() {
            self.read_only.clear();
        } else {
            self.read_only = read_only::ReadOnlyData::default();
        }

        self.ct_type_table = (0, 0);
        self.stack = ValueStack::default();
        self.sp = 0;
        #[cfg(all(
            any(unix, windows),
            any(target_arch = "x86_64", target_arch = "aarch64")
        ))]
        {
            self.fibers = HashMap::default();
        }
        self.native.forget_callback_stacks();
    }

    /// Merge this interpreter's `-profile` counts into the process table (see `profile`).
    pub fn flush_profile(&mut self) {
        if let Some(lines) = self.lines.as_mut() {
            lines.flush();
        }

        if let Some(counts) = self.profile.as_mut() {
            counts.flush();
        }
    }
}

/// Leave a process forked by compile-time code without running the parent's cleanup.
fn exit_forked_child(code: i32) -> ! {
    process::exit_now(code)
}

impl Interp {
    /// The process exits next: flush the profile and stop the Jai threads without joining them.
    /// A thread blocked in C (a helper waiting on a semaphore) would keep `shutdown` waiting
    /// forever, while a native program's exit just ends it.
    pub fn stop_for_exit(&mut self) {
        self.flush_profile();

        self.native.stop_threads();
    }

    /// Stop for good: flush the profile, stop and join the Jai threads, and make the thunks C
    /// may still hold fail with a message instead of running a dead interpreter. Calling it
    /// again does nothing more.
    pub fn shutdown(&mut self) {
        self.flush_profile();

        self.native.close_threads();
    }
}

impl Drop for Interp {
    fn drop(&mut self) {
        self.shutdown();
    }
}
