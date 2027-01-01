//! The interface an embedder supplies to the interpreter, and the host that runs on the real machine.
use super::globals::ZeroedBlock;
use super::sandbox::StandIn;
use crate::ir::{self};

/// Compiler-host operations for metaprograms and explicit private runtime transports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hook {
    /// Index into the interpreter's `public_bindings`.
    PublicCompiler(usize),
    UnsupportedCompiler(ir::FuncId),
    /// `write_string(s: string, to_standard_error: bool)`
    WriteString,
    /// `write_strings(strings: ..string, to_standard_error: bool)`
    WriteStrings,
    DebugBreak,
    /// `() -> s64`: nanoseconds on the compiler host's monotonic clock. Compile-time code runs on
    /// the host whatever target is selected, so the clock identifiers of the target's C library
    /// (`clock_gettime`'s differ between Linux and macOS) cannot be passed to the host's.
    HostMonotonicNanos,
    /// `compile_time_service(service: string, request: string, response: *string) -> s64`: asks
    /// a compile-time service (`crate::service`) through `Host::service`.
    Service,
    /// `compile_time_unknown(message: string)`: ends the compile-time call with a result that is
    /// not known here (a service was unavailable or pending). An error in a build; the language
    /// server drops it, as it does code an untrusted workspace may not run.
    Unknown,
    /// A runtime-opted-in assertion callback: a failed
    /// `assert`, reported by the compiler as a runtime error (`Trap::assertion`) rather than
    /// printed by the runtime. `context` says whether it takes a context pointer.
    AssertionFailed {
        context: bool,
        location: LocationLayout,
    },
    /// A retained private syntax metadata query; the flag says whether the
    /// procedure takes a context pointer.
    Meta(crate::build::MetaOp, bool),
    /// A vector operation (a procedure whose body is one loop over the lanes, as
    /// `Extensions/SIMD` writes them): the call is answered with the operation on the vectors in
    /// memory, without entering the procedure. The `ir::LaneSpec`, packed.
    Lanes(u32),
}

impl Hook {
    pub(super) fn active(self, compile_time: bool) -> bool {
        compile_time
            || !matches!(
                self,
                Self::PublicCompiler(_)
                    | Self::UnsupportedCompiler(_)
                    | Self::Meta(..)
                    | Self::Service
                    | Self::Unknown
            )
    }

    /// The hook behind the `#compiler` procedure `name`, if the interpreter provides one.
    /// `takes_context` says whether the procedure takes the implicit context pointer.
    #[must_use]
    pub fn for_compiler_proc(name: &str, takes_context: bool) -> Option<Self> {
        match name {
            "write_string" => Some(Self::WriteString),
            "write_strings" => Some(Self::WriteStrings),
            "compile_time_debug_break" => Some(Self::DebugBreak),
            "compile_time_host_monotonic_nanoseconds" => Some(Self::HostMonotonicNanos),
            "compile_time_service" => Some(Self::Service),
            "compile_time_unknown" => Some(Self::Unknown),
            "__jaic_syntax_int" => Some(Self::Meta(crate::build::MetaOp::SyntaxInt, takes_context)),
            "__jaic_syntax_string" => Some(Self::Meta(
                crate::build::MetaOp::SyntaxString,
                takes_context,
            )),
            "__jaic_syntax_child" => {
                Some(Self::Meta(crate::build::MetaOp::SyntaxChild, takes_context))
            }
            _ => None,
        }
    }
}

/// Byte offsets of a `Source_Code_Location`'s fields, from the Preload's declaration
/// (`Compiler::location_layout`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocationLayout {
    pub path: u64,
    pub line: u64,
    pub column: u64,
}


/// A foreign procedure a program calls: the name it was declared with, and what
/// [`Host::stand_in`] said of it.
#[derive(Clone, Copy, Debug)]
pub struct ForeignCall<'a> {
    pub symbol: &'a str,
    pub stand_in: Option<StandIn>,
}

/// Where program output and platform services go.
pub trait Host: Send {
    /// Writes `bytes` of program output to standard error when `to_stderr` is set, else to standard
    /// output.
    fn write(&mut self, bytes: &[u8], to_stderr: bool);

    /// A provider for a fresh isolated compile-time interpreter. Embedders with
    /// a workspace factory use that instead. An unavailable provider is an
    /// explicit unsupported operation, never a fallback to native execution.
    fn isolated_host(&self) -> Option<Box<dyn Host>> {
        None
    }

    /// What this host does for the foreign procedure named `symbol`, found once per procedure
    /// and handed back on each call. `None` for one the sandbox has no stand-in for; a host
    /// that wraps a `SandboxHost` passes the question on.
    fn stand_in(&mut self, symbol: &str) -> Option<StandIn>;

    /// Implement a foreign procedure without native linking. `None` = not provided.
    fn foreign(
        &mut self,
        call: ForeignCall<'_>,
        args: &[u64],
        sig: &ir::Sig,
    ) -> Option<Result<Vec<u64>, String>>;

    /// Whether `foreign` may answer any symbol; a host that never does says no, and the
    /// interpreter skips asking on every call.
    fn answers_foreign(&self) -> bool {
        true
    }

    /// The address of a foreign variable (a C global such as `stdin`) the host provides. `None` =
    /// not provided.
    fn foreign_data(&mut self, _symbol: &str) -> Option<u64> {
        None
    }

    /// The program's memory is a window of host memory (its pointers are narrower than the
    /// host's): everything the host hands the program must come from it.
    fn attach_window(&mut self, _window: &std::sync::Arc<super::Window>) {
    }

    /// Where the heap this host hands the program is, so the interpreter can refuse an access
    /// to a block the program freed.
    fn heap_view(&self) -> super::heap_arena::HeapView {
        super::heap_arena::HeapView::NONE
    }

    /// Why this host runs no foreign code, said in place of a missing library's message.
    fn foreign_refusal(&self) -> Option<&'static str> {
        None
    }

    /// Whether foreign symbols may be resolved through the native dynamic linker.
    fn native_linking(&self) -> bool;

    /// Run threads on the interpreter's own stack, one after another (no OS threads); see
    /// `threads_inline.rs`. The sandbox says yes.
    fn cooperative_threads(&self) -> bool {
        false
    }

    /// Move the virtual clock forward (sleeping). Hosts with a real clock ignore it.
    fn advance_clock(&mut self, _nanoseconds: u64) {
    }

    /// The virtual clock's reading, nanoseconds since the epoch, if the host has one.
    fn virtual_now_ns(&mut self) -> Option<u64> {
        None
    }

    /// Asked when `Interp::step_budget` runs out: a new budget to go on with, or `None` to stop
    /// with "execution budget exhausted". The browser host refills it after the program waited
    /// for the page (an animation frame), so the budget bounds the work between two waits.
    fn refill_budget(&mut self) -> Option<u64> {
        None
    }

    /// The bytes of bulk work (memory handed out and cleared, copied or filled) the host did since
    /// it was last asked; the interpreter charges them to its step budget.
    fn take_work(&mut self) -> u64 {
        0
    }

    /// Asked now and then while code runs: whether the embedder wants execution to stop (the
    /// wall-clock limit of an editor's check passed). Execution then traps with
    /// `TrapKind::Stopped`, and so does every later run on the host. Takes `&self` so the
    /// compiler can ask between bodies without borrowing the interpreter mutably.
    fn stop_requested(&self) -> bool {
        false
    }

    /// What a `syscall` returns in code that has no native linking: its number, then its
    /// arguments. Nothing of it reaches the system unless the host says so.
    fn sandbox_syscall(&mut self, args: &[u64; 7]) -> u64 {
        let _ = args;
        u64::MAX
    }

    /// While `on`, code reaches nothing outside the host: it starts no program, asks no
    /// service and reads no environment, whatever the host offers otherwise.
    fn confine(&mut self, on: bool) {
        let _ = on;
    }

    /// What compile-time code asked of this host that a sandbox fakes or refuses, so far.
    fn effects(&self) -> Effects {
        Effects::default()
    }

    /// Whether programs the code starts run for real.
    fn spawns_processes(&self) -> bool {
        false
    }

    /// How the last program compile-time code started was spelled, when the host starts them.
    fn last_command(&self) -> Option<String> {
        None
    }

    /// The directory relative paths start from, when the host keeps its own (`chdir` in a
    /// sandbox); `None` is the process's.
    fn working_directory(&self) -> Option<String> {
        None
    }

    /// The host's name for `path` as compile-time code spells it (`sandbox::host_path`).
    fn host_path(&self, path: &str) -> std::path::PathBuf {
        super::host_path(path)
    }

    /// Asks the compile-time service `service` (a path; relative ones start at the working
    /// directory). Hosts without services say it is unavailable.
    fn service(&mut self, _service: &str, _request: &[u8]) -> crate::service::ServiceReply {
        crate::service::ServiceReply::unavailable("compile-time services are not available here")
    }
}

/// How often compile-time code asked its host for something a sandbox answers with a stand-in
/// or cannot do. Counts only grow, so what one run asked is the difference of two readings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Effects {
    /// Reads of the clock.
    pub clock: u64,
    /// Attempts to start a process (or make the pipes for one).
    pub process: u64,
    /// Reads of the environment the sandbox answered as unset.
    pub environment: u64,
    /// Programs started for real.
    pub spawned: u64,
    /// Programs the host killed for running too long.
    pub timed_out: u64,
    /// Runs the host ended because their programs wrote more than it reads.
    pub capped: u64,
}

/// Writes to the process's stdout/stderr and links natively.
pub struct NativeHost;

/// A real allocation registered by a compile-time global-data API call. The
/// compiler adopts its storage after the active interpreter call returns.
pub struct PendingDataGlobal {
    pub(super) storage: ZeroedBlock,
    pub size: u64,
    pub align: u64,
    pub read_only: bool,
    pub segment_tag: u16,
}

impl PendingDataGlobal {
    /// The address of the storage.
    pub fn address(&self) -> u64 {
        self.storage.addr()
    }
}

impl Host for NativeHost {
    fn isolated_host(&self) -> Option<Box<dyn Host>> {
        Some(Box::new(NativeHost))
    }

    fn write(&mut self, bytes: &[u8], to_stderr: bool) {
        use std::io::Write;
        crate::progress::before_output();

        #[cfg(windows)]
        if super::console_out::write(bytes, to_stderr) {
            return;
        }

        if to_stderr {
            let _ = std::io::stderr().write_all(bytes);
        } else {
            let mut out = std::io::stdout();
            let _ = out.write_all(bytes);
            let _ = out.flush();
        }
    }

    fn stand_in(&mut self, _symbol: &str) -> Option<StandIn> {
        None
    }

    fn foreign(
        &mut self,
        _call: ForeignCall<'_>,
        _args: &[u64],
        _sig: &ir::Sig,
    ) -> Option<Result<Vec<u64>, String>> {
        None
    }

    fn answers_foreign(&self) -> bool {
        false
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn service(&mut self, service: &str, request: &[u8]) -> crate::service::ServiceReply {
        let path = crate::service::resolve(service, None);
        crate::service::Services::global().call(&path, request.to_vec())
    }

    fn native_linking(&self) -> bool {
        // Windows: `interp/native/windows.rs` (x64 and arm64).
        cfg!(any(
            unix,
            all(
                windows,
                any(target_arch = "x86_64", target_arch = "aarch64")
            )
        ))
    }
}
