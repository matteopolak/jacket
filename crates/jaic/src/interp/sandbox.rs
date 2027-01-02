//! The sandbox host: program output captured in memory and a small libc for runs that have no
//! dynamic linker (the browser playground, `jaic -interp -os wasm`).
//!
//! Everything here is virtual and deterministic: a clock that advances by a microsecond per query
//! (and by the requested time on `nanosleep`), a file system that overlays in-memory writes on a
//! read-only [`FileSystem`](crate::sema::FileSystem) (the playground's workspace and bundled stdlib), a working directory,
//! `FILE*`/descriptor/`DIR*` handles, and the number parsing and `localtime` helpers the standard
//! library calls. Thread primitives are not here: they need the interpreter (`threads_inline.rs`).
//!
//! The editor and linter run compile-time code on this host, which links nothing native, so the step
//! budget is enough to stop a runaway `#run` and no watchdog is needed for foreign calls. A host with
//! native calls would be bounded only by the budget: run it in a helper process rather than abandon a
//! thread, which leaves interpreter and C library state unknown. Keep the `sysconf` numbers in step with
//! `stdlib/internal/bindings/posix`, since a failed page-size query can recurse through a program's
//! allocating assert handler until the budget stops it.

use std::cell::Cell;
use std::collections::BTreeMap;

#[cfg(windows)]
pub(super) use super::files::virtual_files::from_windows;
pub(super) use super::files::virtual_files::{absolute, host_path, join};
use super::{HashMap, Host, ZeroedBlock, ir};
use crate::interp::{ForeignCall, word_or_zero};

#[cfg(any(unix, windows))]
mod child_limits;
#[cfg(unix)]
mod children;
pub(super) mod guest;
mod memory;
mod numeric;
mod objc;
mod process;
pub(super) use process::host_entropy;
mod sockets;
mod stdin;
pub(super) mod symbols;
#[cfg(test)]
mod tests;
mod time;
mod virtual_memory;
#[cfg(windows)]
mod win_children;
mod windows;

use std::sync::Arc;

use guest::{copy, fill, read_bytes, read_u8, write_bytes, write_u32};
use symbols::{LibcFn, SandboxCall};

use super::errno::Errno;
use super::files::calls::{self, CLibrary, FileCall, World};
use super::files::virtual_files::VirtualFiles;
use super::posix::PosixAbi;
use crate::sema::SharedFs;
use crate::shared::Shared;

/// The sandbox's description of one foreign procedure ([`Host::stand_in`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StandIn(SandboxCall);

/// What a `SandboxHost` offers that reaches outside it: services, the real environment and
/// real programs.
type Outside = (
    Option<Arc<dyn crate::service::ServiceProvider>>,
    Option<EnvironmentReader>,
    bool,
);

/// Reads a variable of the environment the sandbox's code is to see.
type EnvironmentReader = fn(&str) -> Option<Vec<u8>>;

/// Collects output in memory and implements a small libc for sandboxed runs.
#[derive(Default)]
pub struct SandboxHost {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    /// Write order across the two streams: `(to_stderr, bytes)` runs, adjacent runs merged.
    pub order: Vec<(bool, usize)>,
    allocations: HashMap<u64, (ZeroedBlock, usize)>,
    /// Bytes handed out, copied or filled since `take_work`.
    work: u64,
    /// The program's window, when its pointers are narrower than the host's: where everything
    /// the stand-ins hand the program comes from.
    window: Option<std::sync::Arc<super::Window>>,
    mappings: BTreeMap<u64, virtual_memory::Mapping>,
    /// Bytes held by `mappings`, capped at `map_limit` or `virtual_memory::MAX_MAPPED_BYTES`.
    mapped_bytes: u64,
    /// A lower cap than `MAX_MAPPED_BYTES` on the bytes `mappings` may hold.
    map_limit: Option<u64>,
    /// Virtual clock ticks (nanoseconds) handed out by `clock_gettime`; the sandbox has no real
    /// time source on wasm32, so every query advances this by one microsecond.
    clock_ns: u64,
    files: VirtualFiles,
    /// The C library's streams and open directories.
    library: CLibrary,
    /// Pre-opened listeners and the connections they accepted, by descriptor (`-os wasm` runs).
    sockets: HashMap<i64, sockets::Socket>,
    /// Variables the program sees whatever `environment` says (`LISTEN_FDS`).
    extra_environment: HashMap<String, String>,
    /// Darwin POSIX layouts and configuration query numbers for host-target metaprograms.
    darwin_files: bool,
    /// The CPU whose C library records the program uses; `None` is Linux x86-64's, which the
    /// stdlib's wasm records share.
    cpu: Option<crate::target::TargetCpu>,
    errno_cell: u64,
    /// Windows' `GetLastError`.
    windows: super::windows::WindowsCalls,
    /// The "C" `setlocale` returns, in program memory; 0 until first asked for.
    locale_name: u64,
    /// `strerror` results by error number; they stay valid for the whole run, like libc's.
    error_texts: HashMap<u64, u64>,
    stdin: stdin::Stdin,
    objc: objc::Objc,
    /// Compile-time services, when the embedder offers them (the language server in a trusted
    /// workspace). `None` answers every call as unavailable.
    pub services: Option<Arc<dyn crate::service::ServiceProvider>>,
    /// Said when the code calls a foreign procedure nothing here stands in for.
    pub foreign_refusal: Option<&'static str>,
    /// The embedder's reader of the real environment, for `getenv` (the language server in a
    /// trusted workspace hands over the machine's). `None`: every variable is unset.
    pub environment: Option<EnvironmentReader>,
    /// The embedder's wall clock, in nanoseconds since 1970 (the language server hands over
    /// the machine's, the playground the page's). It answers the readings that are not steady,
    /// with the time slept added. `None`: the virtual clock, which starts at a fixed time.
    pub wall_clock: Option<fn() -> u64>,
    /// The embedder's clock that only goes forward, in nanoseconds, for the readings that are.
    /// `None`: the virtual clock, so the two drift apart when only `wall_clock` is given.
    pub steady_clock: Option<fn() -> u64>,
    /// The `struct tm` that `gmtime` and `localtime` return, once one of them is called.
    calendar: u64,
    /// Programs the code starts run for real (the language server in a trusted workspace);
    /// otherwise starting one is refused and counted. Only on Unix.
    pub run_processes: bool,
    #[cfg(unix)]
    children: children::Children,
    #[cfg(windows)]
    win: win_children::WinChildren,
    /// What compile-time code asked that this host fakes or refuses (see `Effects`).
    effects: super::host::Effects,
    /// `services`, `environment` and `run_processes` as they were, while confined.
    confined: Option<Outside>,
    /// `getenv` results by (name, value); they stay valid for the whole run, like libc's.
    environment_texts: HashMap<(String, Vec<u8>), u64>,
    /// When the wall-clock limit started and how long it is (`stop_after`).
    time_limit: Option<(crate::platform::Stopwatch, std::time::Duration)>,
    /// The limit passed: every interpreter on this host stops (`Host::stop_requested`).
    stopped: Cell<bool>,
    /// Times the host was asked whether to stop (`has_stopped`).
    polls: Cell<u64>,
    /// Stop once asked this many times (`stop_after_polls`).
    poll_limit: Option<u64>,
}

impl SandboxHost {
    /// Select the POSIX ABI of code running on this host, including file records and
    /// `sysconf` query numbers. Wasm uses the library's Linux-compatible ABI.
    /// Call before running a different target's code.
    pub fn set_file_target(&mut self, os: crate::target::TargetOs) {
        self.darwin_files = matches!(
            os,
            crate::target::TargetOs::MacOS | crate::target::TargetOs::IOS
        );
    }

    /// Select the CPU whose C library records (`struct stat`) the guest uses.
    pub fn set_cpu(&mut self, cpu: crate::target::TargetCpu) {
        self.cpu = Some(cpu);
    }

    /// Stop all code running on this host `limit` from now: the check it belongs to has a
    /// wall-clock limit. Does nothing on a host without a clock (the browser's).
    pub fn stop_after(&mut self, limit: std::time::Duration) {
        if crate::platform::HAS_CLOCK {
            self.time_limit = Some((crate::platform::Stopwatch::start(), limit));
        }
    }

    /// Ends the limit of `stop_after` or `stop_after_polls` without stopping anything: the check
    /// it bounded is over, and what runs on this host later (a hover finishing an entity the
    /// check left unevaluated) must not fail for the time that has passed since. A host that
    /// already stopped stays stopped.
    pub fn end_time_limit(&mut self) {
        self.time_limit = None;
        self.poll_limit = None;
    }

    /// Stop all code running on this host once it was asked `polls` times whether to stop.
    /// Replaces the clock with a count, so a test of where the compiler asks can say exactly
    /// when the answer turns to yes.
    pub fn stop_after_polls(&mut self, polls: u64) {
        self.poll_limit = Some(polls);
    }

    /// How many times the host was asked whether to stop.
    pub fn polls(&self) -> u64 {
        self.polls.get()
    }

    /// Whether the limit set by `stop_after` or `stop_after_polls` has passed.
    pub fn has_stopped(&self) -> bool {
        let polls = self.polls.get() + 1;

        self.polls.set(polls);

        if self.poll_limit.is_some_and(|limit| polls > limit) {
            self.stopped.set(true);
        }

        if !self.stopped.get()
            && let Some((since, limit)) = self.time_limit
        {
            self.stopped.set(since.elapsed() >= limit);
        }

        self.stopped.get()
    }

    /// Free the blocks compile-time code allocated and never freed. Only once no code runs on
    /// this host again (`Interp::release_code` on every interpreter using it): pointers to
    /// them are left dangling in program memory.
    pub fn release_memory(&mut self) {
        #[cfg(unix)]
        self.children.kill_all();
        #[cfg(windows)]
        self.win.kill_all();
        self.allocations = HashMap::default();
        self.windows = super::windows::WindowsCalls::default();
    }

    /// Back the sandbox's file system with `base` (read-only) and start in `cwd`.
    pub fn with_files(base: SharedFs, cwd: &str) -> Self {
        SandboxHost {
            files: VirtualFiles::with_base(base, cwd),
            ..SandboxHost::default()
        }
    }

    /// A zeroed 16-byte aligned block, or null when the request cannot be met (like `malloc`;
    /// an infallible allocation would abort the whole compiler on `alloc(1 << 60)`).
    fn alloc(&mut self, size: usize) -> u64 {
        let Some(block) = ZeroedBlock::in_heap(self.window.as_ref(), size, 16) else {
            return 0;
        };

        self.work = self.work.saturating_add(size as u64);

        let addr = block.addr();

        self.allocations.insert(addr, (block, size));
        addr
    }

    /// The C library ABI the program is answered in.
    fn abi(&self) -> PosixAbi {
        PosixAbi::new(self.darwin_files, self.cpu)
    }

    /// Set `errno` to the error Linux numbers `code`, in the program's numbering; returns -1.
    fn set_errno(&mut self, code: Errno) -> u64 {
        if self.errno_cell == 0 {
            self.errno_cell = self.alloc(8);
        }

        write_u32(self.errno_cell, self.abi().errno(code).0);
        u64::MAX
    }

    /// A file call's result, with `errno` set when it failed; `None` when there is none here.
    fn file_call(&mut self, call: FileCall, args: &[u64]) -> Option<u64> {
        Some(match calls::answer(self, call, args)? {
            Ok(value) => value,
            Err(failed) => {
                self.set_errno(failed.errno);
                failed.returns
            }
        })
    }
}

impl World for SandboxHost {
    type Files = VirtualFiles;

    fn files(&mut self) -> &mut VirtualFiles {
        &mut self.files
    }

    fn library(&mut self) -> &mut CLibrary {
        &mut self.library
    }

    fn abi(&self) -> PosixAbi {
        self.abi()
    }

    fn block(&mut self, size: usize) -> Option<u64> {
        Some(self.alloc(size)).filter(|&address| address != 0)
    }

    fn release(&mut self, address: u64) {
        self.allocations.remove(&address);
    }

    // `free` is answered here too.
    fn allocation(&mut self, size: usize) -> Option<u64> {
        self.block(size)
    }

    fn output(&mut self, bytes: &[u8], error: bool) {
        Host::write(self, bytes, error);
    }
}

fn cstr(ptr: u64) -> String {
    String::from_utf8_lossy(&cbytes(ptr)).into_owned()
}

/// The bytes of the zero-terminated string at `ptr`; none for a null pointer.
fn cbytes(ptr: u64) -> Vec<u8> {
    if ptr == 0 {
        return Vec::new();
    }

    let mut bytes = Vec::new();
    let mut p = ptr;

    loop {
        let b = read_u8(p);

        if b == 0 {
            break;
        }

        bytes.push(b);
        p += 1;
    }

    bytes
}

impl Host for SandboxHost {
    fn heap_view(&self) -> super::heap_arena::HeapView {
        match self.window {
            None => super::heap_arena::Arena::shared()
                .map_or(super::heap_arena::HeapView::default(), |a| a.view()),
            Some(_) => super::heap_arena::HeapView::default(),
        }
    }

    fn attach_window(&mut self, window: &std::sync::Arc<super::Window>) {
        self.window = Some(window.clone());
    }

    fn stop_requested(&self) -> bool {
        self.has_stopped()
    }

    fn take_work(&mut self) -> u64 {
        std::mem::take(&mut self.work)
    }

    fn write(&mut self, bytes: &[u8], to_stderr: bool) {
        if bytes.is_empty() {
            return;
        }

        if to_stderr {
            self.stderr.extend_from_slice(bytes);
        } else {
            self.stdout.extend_from_slice(bytes);
        }

        match self.order.last_mut() {
            Some((stream, len)) if *stream == to_stderr => *len += bytes.len(),
            _ => self.order.push((to_stderr, bytes.len())),
        }
    }

    fn stand_in(&mut self, symbol: &str) -> Option<StandIn> {
        SandboxCall::lookup(symbol).map(StandIn)
    }

    fn foreign(
        &mut self,
        call: ForeignCall<'_>,
        args: &[u64],
        sig: &ir::Sig,
    ) -> Option<Result<Vec<u64>, String>> {
        let (area, time, file, process, mapping) = match call.stand_in?.0 {
            SandboxCall::Windows(fun) => {
                return self.windows_foreign(fun, args, sig).map(|r| Ok(vec![r]));
            }
            SandboxCall::Objc(fun) => return Some(Ok(vec![self.objc_foreign(fun, args)])),
            SandboxCall::Library {
                area,
                time,
                file,
                process,
                mapping,
            } => (area, time, file, process, mapping),
        };

        // Linux arm64 reaches the stat family through syscall(2)
        // (stdlib/internal/bindings/posix/files/stat.jai); its other numbers are another area's.
        if file == Some(FileCall::SystemCall)
            && let Some(value) = self.file_call(FileCall::SystemCall, args)
        {
            return Some(Ok(vec![value]));
        }

        let arg = |i: usize| word_or_zero(args, i);
        // Each area answers the procedures it implements and passes on the rest. The standard
        // input, sockets and children's pipes come before the files: they take descriptors too.
        let served = area.and_then(|fun| {
            self.stdin_foreign(fun, args)
                .or_else(|| self.memory_call(fun, arg))
                .or_else(|| self.numeric_call(fun, arg))
                .or_else(|| self.socket_call(fun, arg))
                .or_else(|| self.child_call(fun, arg))
                .map(Ok)
                .or_else(|| self.process_call(fun, arg))
        });
        let served = served
            .or_else(|| self.mapping_call(mapping?, args).map(Ok))
            .or_else(|| self.spawn_call(process?, args).map(Ok))
            .or_else(|| self.time_call(time?, args).map(Ok))
            .or_else(|| self.file_call(file?, args).map(Ok))?;

        Some(served.map(|value| vec![value]))
    }

    fn foreign_data(&mut self, symbol: &str) -> Option<u64> {
        self.stdin_variable(symbol)
            .or_else(|| self.environment_variable(symbol))
    }

    fn foreign_refusal(&self) -> Option<&'static str> {
        self.foreign_refusal
    }

    fn native_linking(&self) -> bool {
        false
    }

    fn cooperative_threads(&self) -> bool {
        true
    }

    fn advance_clock(&mut self, nanoseconds: u64) {
        self.clock_ns = self.clock_ns.saturating_add(nanoseconds);
    }

    fn virtual_now_ns(&mut self) -> Option<u64> {
        Some(self.clock_ns + 1_700_000_000u64 * 1_000_000_000)
    }

    fn working_directory(&self) -> Option<String> {
        self.files
            .cwd_if_set()
            .map(|cwd| host_path(cwd).to_string_lossy().into_owned())
    }

    fn host_path(&self, path: &str) -> std::path::PathBuf {
        host_path(path).into_owned()
    }

    fn effects(&self) -> super::host::Effects {
        self.effects
    }

    fn spawns_processes(&self) -> bool {
        self.run_processes
    }

    fn sandbox_syscall(&mut self, args: &[u64; 7]) -> u64 {
        // A sketch's own code reaches nothing: the run counts as one that wanted to.
        if self.confined.is_some() {
            self.effects.process += 1;
            return u64::MAX;
        }

        self.memory_syscall(args)
    }

    fn confine(&mut self, on: bool) {
        if on {
            let outside = (
                self.services.take(),
                self.environment.take(),
                std::mem::take(&mut self.run_processes),
            );

            self.confined.get_or_insert(outside);
        } else if let Some((services, environment, processes)) = self.confined.take() {
            self.services = services;
            self.environment = environment;
            self.run_processes = processes;
        }
    }

    fn last_command(&self) -> Option<String> {
        #[cfg(unix)]
        return self.last_command().map(str::to_owned);
        #[cfg(windows)]
        return self.win_last_command();
        #[cfg(not(any(unix, windows)))]
        None
    }

    fn service(&mut self, service: &str, request: &[u8]) -> crate::service::ServiceReply {
        let Some(services) = &self.services else {
            return crate::service::ServiceReply::unavailable(
                "compile-time services are not available here",
            );
        };
        let base = self.files.cwd_if_set().map(host_path);

        services.ask(&crate::service::resolve(service, base.as_deref()), request)
    }
}

/// Shares a [`SandboxHost`] with the embedder so output can be read after the run (and so
/// metaprogram workspaces write to the same buffers).
pub struct SharedHost(pub Shared<SandboxHost>);

impl Host for SharedHost {
    fn heap_view(&self) -> super::heap_arena::HeapView {
        self.0.borrow().heap_view()
    }

    fn attach_window(&mut self, window: &std::sync::Arc<super::Window>) {
        self.0.borrow_mut().attach_window(window);
    }

    fn write(&mut self, bytes: &[u8], to_stderr: bool) {
        self.0.borrow_mut().write(bytes, to_stderr);
    }

    fn stand_in(&mut self, symbol: &str) -> Option<StandIn> {
        self.0.borrow_mut().stand_in(symbol)
    }

    fn foreign(
        &mut self,
        call: ForeignCall<'_>,
        args: &[u64],
        sig: &ir::Sig,
    ) -> Option<Result<Vec<u64>, String>> {
        self.0.borrow_mut().foreign(call, args, sig)
    }

    fn foreign_data(&mut self, symbol: &str) -> Option<u64> {
        self.0.borrow_mut().foreign_data(symbol)
    }

    fn foreign_refusal(&self) -> Option<&'static str> {
        self.0.borrow().foreign_refusal
    }

    fn native_linking(&self) -> bool {
        false
    }

    fn cooperative_threads(&self) -> bool {
        true
    }

    fn advance_clock(&mut self, nanoseconds: u64) {
        self.0.borrow_mut().advance_clock(nanoseconds);
    }

    fn virtual_now_ns(&mut self) -> Option<u64> {
        self.0.borrow_mut().virtual_now_ns()
    }

    fn working_directory(&self) -> Option<String> {
        self.0.borrow().working_directory()
    }

    fn host_path(&self, path: &str) -> std::path::PathBuf {
        Host::host_path(&*self.0.borrow(), path)
    }

    fn effects(&self) -> super::host::Effects {
        self.0.borrow().effects
    }

    fn spawns_processes(&self) -> bool {
        self.0.borrow().run_processes
    }

    fn confine(&mut self, on: bool) {
        Host::confine(&mut *self.0.borrow_mut(), on);
    }

    fn sandbox_syscall(&mut self, args: &[u64; 7]) -> u64 {
        Host::sandbox_syscall(&mut *self.0.borrow_mut(), args)
    }

    fn last_command(&self) -> Option<String> {
        Host::last_command(&*self.0.borrow())
    }

    fn stop_requested(&self) -> bool {
        self.0.borrow().has_stopped()
    }

    fn take_work(&mut self) -> u64 {
        self.0.borrow_mut().take_work()
    }

    fn service(&mut self, service: &str, request: &[u8]) -> crate::service::ServiceReply {
        // The provider may run for a while (a short wait in the editor): don't hold the borrow.
        let (services, base) = {
            let host = self.0.borrow();
            (host.services.clone(), host.working_directory())
        };
        let Some(services) = services else {
            return crate::service::ServiceReply::unavailable(
                "compile-time services are not available here",
            );
        };

        services.ask(
            &crate::service::resolve(service, base.as_deref().map(std::path::Path::new)),
            request,
        )
    }
}
