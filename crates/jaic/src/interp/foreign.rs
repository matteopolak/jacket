//! Calls out to foreign symbols and native code, and the thunks that let C call back in.
use platform::{CallGuard, before_abort, win32_handles};
use reach::{Reach, reach};

use super::rets::Rets;
use super::trap::{Trap, TrapKind};
use super::{Interp, Res, native, probe, proc_addr, sandbox};
use crate::ir::{self, ForeignId, FuncId, Program};

mod answers;
mod platform;
mod reach;

#[cfg(any(unix, windows))]
pub(in crate::interp) use answers::HostState;
pub use reach::Machine;
#[cfg(any(unix, windows))]
pub(in crate::interp) use reach::SyncFn;
#[cfg(unix)]
pub(in crate::interp) use reach::SystemCall;
pub(in crate::interp) use reach::machines_without;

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
fn keeps_memory_syscall(symbol: &str, args: &[u64]) -> bool {
    const IO_URING_ENTER: u64 = 426;
    cfg!(target_os = "linux") && symbol == "syscall" && args.first() == Some(&IO_URING_ENTER)
}

/// What calls to one foreign procedure share, worked out on the first call.
pub(super) struct ForeignPlan {
    scheduling: NativeScheduling,
    native: native::Plan,
}

/// Whether native code keeps the interpreter exclusive, lends its baton after the short-call
/// grace, or hands runnable work on before a known host wait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NativeScheduling {
    Exclusive,
    /// `Exclusive`, and the call may return in a new process, which has none of the other threads.
    Forking,
    Short,
    Blocking,
}

/// What a foreign call does to the interpreter's view of the world (`Interp::foreign_effects`).
/// Set once the symbol has been looked at.
const CLASSIFIED: u8 = 1;

/// The call never releases memory.
const KEEPS_MEMORY: u8 = 2;

/// The call can have effects outside the interpreter's memory.
const OBSERVABLE: u8 = 4;

/// The call only computes from its arguments (`unit_events::is_pure_foreign`).
const PURE: u8 = 8;

/// The symbol is one the interpreter may answer itself or watch (`is_special`): the others go
/// straight to native code.
const SPECIAL: u8 = 16;

/// The call returns in a new process ([`FORKING_SYMBOLS`]).
const FORKS: u8 = 32;

/// The C library procedures that return in a new process, with the result 0 there.
const FORKING_SYMBOLS: [&str; 4] = ["fork", "vfork", "forkpty", "daemon"];

/// The call is to the target's C library, of another OS than the host's, and the host
/// answers it (`Reach::Answered`, `answers`).
const ANSWERED: u8 = 64;

/// The call is to the target's C library, of another POSIX OS than the host's, and runs
/// natively: `errno` passes through the program's own cell.
const TRANSLATES_ERRNO: u8 = 128;

/// Is `symbol` one `call_foreign` treats specially by name, before native code runs: the
/// executable-path queries, thread and synchronisation procedures, and the calls that end or
/// crash the process?
fn is_special(symbol: &str) -> bool {
    super::executable_path::handles(symbol)
        || super::threads_inline::ThreadFn::from_name(symbol).is_some()
        || win32_handles(symbol)
        || ends_process(symbol)
        || matches!(symbol, "abort" | "atexit" | COVERAGE_MARK)
}

/// Does the call end the process normally: `exit` and `_exit`, or `ExitProcess` on Windows?
fn ends_process(symbol: &str) -> bool {
    matches!(symbol, "exit" | "_exit" | "ExitProcess")
}

/// What the test runner of a `-coverage` build calls where a test starts (`Extensions/Testing`);
/// native programs get it from `runtime/coverage.c`.
const COVERAGE_MARK: &str = "jaic_coverage_mark";

impl Interp {
    /// Runs the procedures the program registered with `atexit`, the last registered first, as
    /// the C runtime does when a program ends. Each runs once.
    pub fn run_exit_hooks(&mut self, program: &Program) -> Res<()> {
        while let Some(hook) = self.exit_hooks.pop() {
            self.call(program, hook, &[])?;
        }

        Ok(())
    }

    /// Open the libraries the program links always. Libraries are only ever added, so once
    /// `libraries_loaded` counts them all there is nothing to do: the case on every call.
    #[inline]
    pub(super) fn load_required_libraries(&mut self, program: &Program) -> Res<()> {
        if self.libraries_loaded == program.libraries.len() {
            return Ok(());
        }

        self.open_required_libraries(program)
    }

    #[cold]
    fn open_required_libraries(&mut self, program: &Program) -> Res<()> {
        if !self.host.native_linking() || (self.compile_time && program.cross_target) {
            return Ok(());
        }

        for (index, info) in program.libraries.iter().enumerate() {
            if !info.link_always || info.no_dll {
                continue;
            }

            let library = self.libraries.entry(index).or_insert_with(|| {
                native::Library::open_checked(&info.name, info.system, &info.base_dir).map(Some)
            });

            // A host twin holds the modules the target program imports, including ones for
            // another OS whose libraries the host lacks (`Foundation` on Linux). Its runs are
            // plain code, so such a library is left out; a call that needs it fails by name.
            let optional = self.in_host_twin;

            match library {
                Ok(Some(_)) => {}
                Ok(None) if optional => {}
                Err(_) if optional => {}
                Ok(None) => {
                    return self.trap(format!(
                        "required native library `{}` could not be loaded",
                        info.name
                    ));
                }
                Err(reason) => {
                    let message = format!(
                        "required native library `{}` could not be loaded: {reason}",
                        info.name
                    );

                    return self.trap(message);
                }
            }
        }

        self.libraries_loaded = program.libraries.len();
        Ok(())
    }

    /// Resolves the native address of foreign procedure `id`, loading the libraries the program
    /// requires first. A found address is cached. Compile-time code calling into the C library
    /// (every `malloc`) needs none of them: a module for another system may require one this
    /// host does not have, and its own `#assert` should be what says so.
    pub fn foreign_addr(&mut self, program: &Program, id: ForeignId) -> Res<u64> {
        // A required library may register classes/constructors without supplying
        // the symbol being requested. Include libraries added since an earlier lookup.
        let into_c_library = || {
            program.foreigns[id.0 as usize].library.is_some_and(|l| {
                let library = &program.libraries[l];

                native::is_c_library(&library.name, library.system)
            })
        };

        if !(self.compile_time && into_c_library()) {
            self.load_required_libraries(program)?;
        }

        if let Some(&a) = self.foreign_addrs.get(id.0 as usize)
            && a != 0
        {
            return Ok(a);
        }

        let foreign = &program.foreigns[id.0 as usize];

        // A variable the program itself exports is what a linker would bind the name to.
        if foreign.is_data
            && let Some(global) = program.exported_global(&foreign.symbol)
        {
            let addr = self.global_addr(program, global)?;

            self.foreign_addrs
                .resize(self.foreign_addrs.len().max(id.0 as usize + 1), 0);
            self.foreign_addrs[id.0 as usize] = addr;

            return Ok(addr);
        }

        // Checked where the address is resolved, so a call through a procedure pointer (a
        // variadic `..Any` foreign procedure, say) is refused as a direct call is.
        let mut symbol = foreign.symbol.as_str();

        if self.host.native_linking() {
            match reach(program, foreign) {
                Some(Reach::Refused) => return self.foreign_c_library_trap(program, id),
                Some(Reach::Data) => {
                    return match self.library_data(&foreign.symbol) {
                        Some(addr) => Ok(addr),
                        None => self.foreign_c_library_trap(program, id),
                    };
                }
                // Its address stays the procedure's tag, so a call through it reaches
                // `call_foreign`, which answers it.
                Some(Reach::Answered) => {
                    let tag = proc_addr::foreign_word(self.proc_width(), id);

                    if self.foreign_addrs.len() <= id.0 as usize {
                        self.foreign_addrs.resize(id.0 as usize + 1, 0);
                    }

                    self.foreign_addrs[id.0 as usize] = tag;

                    return Ok(tag);
                }
                Some(Reach::Renamed(name)) => symbol = name,
                Some(Reach::Native) | None => {}
            }
        }

        let counted = (self.host.native_linking() && !foreign.is_data)
            .then(|| crate::memory_limit::foreign_override(symbol))
            .flatten();
        let addr = if counted.is_some() {
            counted
        } else if self.host.native_linking() {
            let lib = match foreign.library {
                Some(l) => {
                    let lib_info = &program.libraries[l];

                    if lib_info.no_dll {
                        return self.trap(format!(
                            "`{}` cannot be called while compiling: library `{}` has no dynamic library (`,no_dll`)",
                            foreign.symbol, lib_info.name
                        ));
                    }

                    let library = self.libraries.entry(l).or_insert_with(|| {
                        native::Library::open_for_call(
                            &lib_info.name,
                            lib_info.system,
                            &lib_info.base_dir,
                        )
                    });

                    // A library that does not exist leaves the symbol unavailable, as on other
                    // hosts; one that exists and fails to load says why.
                    match library {
                        Ok(library) => library.clone(),
                        Err(failure) => {
                            let message = format!(
                                "native library `{}` could not be loaded: {failure}",
                                lib_info.name
                            );

                            return self.trap(message);
                        }
                    }
                }
                None => None,
            };

            match native::lookup_checked(lib.as_ref(), symbol) {
                Ok(address) => address,
                Err(error) => return self.trap(error),
            }
        } else {
            None
        };
        let addr = match addr {
            Some(a) => a,
            None if foreign.is_data => {
                let (addresses, layout) = (self.addresses, self.layout);
                let data = sandbox::guest::with_memory(self.memory, addresses, layout, || {
                    self.host.foreign_data(&foreign.symbol)
                });

                if let Some(addr) = data {
                    self.foreign_addrs
                        .resize(self.foreign_addrs.len().max(id.0 as usize + 1), 0);
                    self.foreign_addrs[id.0 as usize] = addr;

                    return Ok(addr);
                }

                return self.trap(format!(
                    "foreign variable `{}` is not available",
                    foreign.symbol
                ));
            }
            None => proc_addr::foreign_word(self.proc_width(), id),
        };

        if self.foreign_addrs.len() <= id.0 as usize {
            self.foreign_addrs.resize(id.0 as usize + 1, 0);
        }

        self.foreign_addrs[id.0 as usize] = addr;
        Ok(addr)
    }

    /// The flags (`KEEPS_MEMORY` and the others) of foreign procedure `id`, from its symbol the
    /// first time.
    #[inline]
    fn foreign_effects(&mut self, program: &Program, id: ForeignId) -> u8 {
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

        if super::unit_events::is_pure_foreign(symbol) {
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
        }

        self.foreign_flags[id.0 as usize] = flags;
        flags
    }

    /// Calls foreign procedure `id`, noting the files it opens when the build lists them
    /// (`opened`), and for the build summary the programs it starts and the ones it waits for to
    /// end (`progress::programs`).
    pub(super) fn call_foreign(
        &mut self,
        program: &Program,
        id: ForeignId,
        args: &[u64],
        sig: &ir::Sig,
    ) -> Res<Rets> {
        if self.compile_time
            && let Some(opened) = self.opened.clone()
        {
            let symbol = program.foreigns[id.0 as usize].symbol.as_str();

            return self.noting_opened_files(program, &opened, symbol, args, |interp| {
                interp.call_foreign_timed(program, id, args, sig)
            });
        }

        self.call_foreign_timed(program, id, args, sig)
    }

    /// Every call into C passes here: one that is not timed goes on without a call in between.
    #[inline]
    fn call_foreign_timed(
        &mut self,
        program: &Program,
        id: ForeignId,
        args: &[u64],
        sig: &ir::Sig,
    ) -> Res<Rets> {
        if !self.compile_time || !crate::progress::programs::timing() {
            return self.call_foreign_untimed(program, id, args, sig);
        }

        self.call_program_foreign(program, id, args, sig)
    }

    /// Times the programs a call starts or waits for.
    fn call_program_foreign(
        &mut self,
        program: &Program,
        id: ForeignId,
        args: &[u64],
        sig: &ir::Sig,
    ) -> Res<Rets> {
        let symbol = program.foreigns[id.0 as usize].symbol.as_str();

        match symbol {
            "posix_spawn" | "posix_spawnp" => {
                let path = self
                    .c_string(args.get(1).copied().unwrap_or(0))
                    .unwrap_or_default();
                let result = self.call_foreign_untimed(program, id, args, sig)?;

                if result.first().is_some_and(|&code| code as i32 == 0)
                    && let Ok(pid) = self.load(ir::Ty::I32, args.first().copied().unwrap_or(0))
                {
                    crate::progress::programs::started(i64::from(pid as i32), &path);
                }

                Ok(result)
            }
            "waitpid" | "wait4" => {
                let result = self.call_foreign_untimed(program, id, args, sig)?;

                if let Some(&pid) = result.first().filter(|&&pid| pid as i32 > 0) {
                    crate::progress::programs::collected(i64::from(pid as i32));
                }

                Ok(result)
            }
            // A Windows program is started by `CreateProcess` and waited for on the handle it
            // returns, which names it in the ledger.
            "CreateProcessW" | "CreateProcessA" => {
                let wide = symbol == "CreateProcessW";
                let text = |interp: &Self, address: u64| {
                    if address == 0 {
                        String::new()
                    } else if wide {
                        interp.wide_string(address).unwrap_or_default()
                    } else {
                        interp.c_string(address).unwrap_or_default()
                    }
                };
                let application = text(self, args.first().copied().unwrap_or(0));
                let command_line = text(self, args.get(1).copied().unwrap_or(0));
                let result = self.call_foreign_untimed(program, id, args, sig)?;

                // `PROCESS_INFORMATION` starts with the process handle.
                if result.first().is_some_and(|&started| started as u32 != 0)
                    && let Ok(handle) = self.load(ir::Ty::I64, args.get(9).copied().unwrap_or(0))
                {
                    let program = if application.is_empty() {
                        crate::progress::programs::command_line_program(&command_line)
                    } else {
                        &application
                    };

                    crate::progress::programs::started(handle as i64, program);
                }

                Ok(result)
            }
            "WaitForSingleObject" => {
                let result = self.call_foreign_untimed(program, id, args, sig)?;

                // 0 is `WAIT_OBJECT_0`: the process ended.
                if result.first().is_some_and(|&status| status as u32 == 0) {
                    crate::progress::programs::collected(args.first().copied().unwrap_or(0) as i64);
                }

                Ok(result)
            }
            "WaitForMultipleObjects" => {
                let count = args.first().copied().unwrap_or(0) as u32;
                let handles = args.get(1).copied().unwrap_or(0);
                let wait_all = args.get(2).is_some_and(|&all| all as u32 != 0);
                let result = self.call_foreign_untimed(program, id, args, sig)?;
                let handle = |index: u32| self.load(ir::Ty::I64, handles + u64::from(index) * 8);

                if let Some(&status) = result.first()
                    && (status as u32) < count
                {
                    // The index of the handle that ended, or every handle when all were waited for.
                    for index in if wait_all {
                        0..count
                    } else {
                        status as u32..status as u32 + 1
                    } {
                        if let Ok(handle) = handle(index) {
                            crate::progress::programs::collected(handle as i64);
                        }
                    }
                }

                Ok(result)
            }
            "system" => {
                let command = self
                    .c_string(args.first().copied().unwrap_or(0))
                    .unwrap_or_default();
                let start = std::time::Instant::now();
                let result = self.call_foreign_untimed(program, id, args, sig)?;

                crate::progress::programs::ran(&command, start);
                Ok(result)
            }
            _ => self.call_foreign_untimed(program, id, args, sig),
        }
    }

    fn call_foreign_untimed(
        &mut self,
        program: &Program,
        id: ForeignId,
        args: &[u64],
        sig: &ir::Sig,
    ) -> Res<Rets> {
        let symbol = program.foreigns[id.0 as usize].symbol.as_str();
        let effects = self.foreign_effects(program, id);

        // Foreign code may release memory the compiler has found readable.
        if effects & KEEPS_MEMORY == 0 && !keeps_memory_syscall(symbol, args) {
            probe::invalidate();
        }

        if effects & OBSERVABLE != 0 {
            self.effects += 1;

            if effects & PURE == 0 {
                self.unit_events.host_call(id);
            }
        }

        if effects & SPECIAL != 0 {
            if let Some(result) = self.executable_path_foreign(symbol, args) {
                return result.map(Rets::from);
            }

            if self.host.cooperative_threads() {
                if let Some(result) = self.inline_thread_foreign(program, symbol, args) {
                    return result.map(Rets::from);
                }
            } else {
                #[cfg(not(target_arch = "wasm32"))]
                if let Some(result) = self.thread_foreign(program, symbol, args) {
                    return result.map(Rets::from);
                }
            }

            // A running program's exit handlers are procedures of this interpreter, which the
            // C runtime could no longer call once it has finished: they run when the program
            // ends (`run_exit_hooks`).
            if symbol == "atexit"
                && !self.compile_time
                && let Some(hook) = self.func_of(args.first().copied().unwrap_or(0))
            {
                self.exit_hooks.push(hook);

                return Ok(Rets::from(vec![0]));
            }

            if symbol == COVERAGE_MARK {
                let name = args.first().copied().unwrap_or(0);
                let bytes = (0..args.get(1).copied().unwrap_or(0))
                    .map(|i| self.load(ir::Ty::I8, name + i).map(|b| b as u8))
                    .collect::<Res<Vec<u8>>>()?;

                if let Some(lines) = self.lines.as_mut() {
                    lines.mark(&String::from_utf8_lossy(&bytes));
                }

                return Ok(Rets::default());
            }

            // The process ends in this call: its exit handlers run first, and what ran must be
            // written before it does.
            if ends_process(symbol) && !self.compile_time {
                self.run_exit_hooks(program)?;
            }

            if ends_process(symbol) && self.lines.is_some() {
                self.flush_profile();
                super::line_cover::write();
            }

            if symbol == "abort" {
                before_abort();
            }
        }

        // Everything answered above, every machine answers.
        if self.run_calls.run.is_some() {
            self.note_run_call(program, id);
        }

        if self.host.answers_foreign() {
            self.check_libc_access(symbol, args)?;

            let (addresses, layout) = (self.addresses, self.layout);

            if let Some(result) =
                sandbox::guest::with_memory(self.memory, addresses, layout, || {
                    self.host.foreign(symbol, args, sig)
                })
            {
                let exits = ends_process(symbol);
                let work = self.host.take_work();

                self.charge_bytes(work)?;

                return result.map(Rets::from).map_err(|m| {
                    Trap::new(m).at(self.loc).of_kind(
                        exits.then(|| TrapKind::Exit(args.first().copied().unwrap_or(0) as i32)),
                    )
                });
            }
        }

        // Sandbox hosts answer above; only trusted native compile-time evaluation uses
        // real host files. Runtime and native Windows calls retain their normal dispatch.
        #[cfg(not(target_arch = "wasm32"))]
        if self.compile_time
            && program.target_os == Some(crate::target::TargetOs::Windows)
            && !cfg!(windows)
            && self.host.native_linking()
            && let Some(result) =
                sandbox::guest::with_memory(self.memory, self.addresses, self.layout, || {
                    self.windows.foreign(symbol, args, sig)
                })
        {
            return Ok(Rets::from(vec![result]));
        }

        // Code built for another OS or CPU, a `#run` or a whole program (`-interp -os`): what its
        // C library does differently is answered in its ABI, and `errno` passes through its own
        // cell (`answers`). The host's own library called for it would read that ABI's flags as
        // others and fill records laid out differently.
        let translated = effects & (ANSWERED | TRANSLATES_ERRNO) != 0 && self.host.native_linking();

        if translated && effects & ANSWERED != 0 {
            return self.answer_library_call(program, id, args);
        }

        // What the call prints reaches the terminal through the build status's relay, which
        // takes the status line down for it; where there is none, the line goes down first.
        crate::progress::before_foreign_call();
        let addr = self.foreign_addr(program, id)?;

        if matches!(
            proc_addr::proc_of(self.proc_width(), addr),
            Some(proc_addr::Proc::Foreign(_))
        ) {
            if let Some(why) = self.host.foreign_refusal() {
                let mut trap = self
                    .trap::<()>(format!(
                        "{why} `{symbol}` cannot be called while compiling; make the `#insert`ed text without it"
                    ))
                    .unwrap_err();

                trap.kind = Some(TrapKind::Unavailable);

                return Err(trap);
            }

            let foreign = &program.foreigns[id.0 as usize];

            if let Some(message) = self.one_system_library(program, foreign) {
                let mut trap = self.trap::<()>(message).unwrap_err();

                trap.kind = Some(TrapKind::Unavailable);

                return Err(trap);
            }

            let from = foreign
                .library
                .map(|l| &program.libraries[l])
                .map_or_default(|library| {
                    let dirs = native::library_dirs()
                        .iter()
                        .map(|dir| dir.display().to_string())
                        .collect::<Vec<_>>();

                    let beside = if library.system {
                        String::new()
                    } else {
                        format!("beside `{}` and ", library.base_dir)
                    };

                    // An absolute name is looked up nowhere else.
                    if std::path::Path::new(&library.name).is_absolute() {
                        return format!(
                            " (library `{}` was not found or does not define it)",
                            library.name
                        );
                    }

                    format!(
                        " (library `{}` was not found or does not define it; looked {beside}in {}){}",
                        library.name,
                        if dirs.is_empty() {
                            "no native library directory".to_string()
                        } else {
                            dirs.join(", ")
                        },
                        checkout_build_hint(&library.base_dir)
                            .map_or_default(|hint| format!("; {hint}"))
                    )
                });
            let mut trap = self
                .trap::<()>(format!(
                    "foreign procedure `{symbol}` is not available here{from}{}",
                    self.host_run_hint(program, foreign_is_system(program, id))
                ))
                .unwrap_err();

            trap.kind = Some(TrapKind::Unavailable);

            return Err(trap);
        }

        // The child of a fork has only the forking thread: it must not wait for the others.
        let forks = effects & FORKS != 0;
        let plan = self.foreign_plan(program, id, addr, sig, forks);
        let scheduling = plan.scheduling;
        // Only a library that is not the system's may have been built from Jai, and know how
        // to call a Jai procedure it finds in the program's memory.
        let reaches_jai = program.foreigns[id.0 as usize]
            .library
            .is_some_and(|l| !program.libraries[l].system);

        if translated {
            self.hand_errno_to_host(program);
        }

        #[cfg(target_os = "macos")]
        let result = if forks {
            native::main_thread::direct(|| {
                self.call_native_planned(
                    program,
                    addr,
                    args,
                    sig,
                    Some(symbol),
                    scheduling,
                    Some(&plan.native),
                    reaches_jai,
                )
            })
        } else {
            self.call_native_planned(
                program,
                addr,
                args,
                sig,
                Some(symbol),
                scheduling,
                Some(&plan.native),
                reaches_jai,
            )
        };
        #[cfg(not(target_os = "macos"))]
        let result = self.call_native_planned(
            program,
            addr,
            args,
            sig,
            Some(symbol),
            scheduling,
            Some(&plan.native),
            reaches_jai,
        );

        self.keep_foreign_plan(id, plan);

        if translated {
            self.take_errno_from_host(program);
        }

        let result = result?;

        // The child of a `vfork` runs on its parent's memory, where this would mark the parent.
        if forks && symbol != "vfork" && result.first() == Some(&0) {
            self.forked_child = true;
            #[cfg(target_os = "macos")]
            native::main_thread::disable();
        }

        Ok(result)
    }

    /// The message for a call, in code built for another system, of a library that only
    /// that system has ([`ONE_SYSTEM_LIBRARIES`]).
    #[cold]
    fn one_system_library(&self, program: &Program, foreign: &ir::Foreign) -> Option<String> {
        if !self.compile_time || !program.cross_target {
            return None;
        }

        let library = &program.libraries[foreign.library?].name;
        let (_, module, system, name, machine) = ONE_SYSTEM_LIBRARIES
            .iter()
            .find(|(one, ..)| one == library)?;

        (program.target_os == Some(*system) && crate::sema::compiler_host().0 != *system).then(
            || {
                format!(
                    "foreign procedure `{}` is not available here: `{module}` for {name} uses a \
                 library that only {machine} has, and this `#run` is compiled for {name}; \
                 `#run,host` runs the code on this machine, with its own `{module}`",
                    foreign.symbol
                )
            },
        )
    }

    /// What to add to the error for a call that cannot be answered in a cross build:
    /// `#run,host` is compiled for this machine, where a call of the target's system
    /// libraries (`system`) takes its host branches.
    fn host_run_hint(&self, program: &Program, system: bool) -> &'static str {
        if system && program.cross_target && self.compile_time {
            "; `#run,host` runs the code on this machine"
        } else {
            ""
        }
    }

    /// The program called a procedure of the target's C library, which this machine
    /// does not provide the same way (`reach`).
    #[cold]
    fn foreign_c_library_trap(&mut self, program: &Program, id: ForeignId) -> Res<u64> {
        let name = |os| match os {
            crate::target::TargetOs::MacOS => "macOS",
            crate::target::TargetOs::IOS => "iOS",
            crate::target::TargetOs::Windows => "Windows",
            crate::target::TargetOs::Android => "Android",
            _ => "Linux",
        };
        let foreign = &program.foreigns[id.0 as usize];
        let library = foreign
            .library
            .map_or("", |library| program.libraries[library].name.as_str());
        let message = format!(
            "code built for {} calls `{}` of `{library}`, which the C library of \
             this {} host does not provide the same way",
            program.target_os.map_or("Linux", name),
            foreign.symbol,
            name(crate::sema::compiler_host().0),
        ) + self.host_run_hint(program, true);
        let mut trap = self.trap::<()>(message).unwrap_err();

        trap.kind = Some(TrapKind::Unavailable);
        Err(trap)
    }

    /// The call plan of foreign procedure `id` (resolved to `addr`), made on its first call. The
    /// caller has it for the length of its call and puts it back (`keep_foreign_plan`): one that a
    /// callback or another thread makes meanwhile works out its own.
    fn foreign_plan(
        &mut self,
        program: &Program,
        id: ForeignId,
        addr: u64,
        sig: &ir::Sig,
        forks: bool,
    ) -> ForeignPlan {
        if let Some(plan) = self
            .foreign_plans
            .get_mut(id.0 as usize)
            .and_then(Option::take)
        {
            return plan;
        }

        let foreign = &program.foreigns[id.0 as usize];
        let scheduling = if foreign.symbol == "vfork" {
            // Its child runs on the parent's memory, other threads and all.
            NativeScheduling::Exclusive
        } else if forks {
            NativeScheduling::Forking
        } else if native::waits::known(
            foreign.library.map(|index| &program.libraries[index]),
            &foreign.symbol,
            addr,
        ) {
            NativeScheduling::Blocking
        } else {
            NativeScheduling::Short
        };

        ForeignPlan {
            scheduling,
            native: native::Plan::new(sig),
        }
    }

    /// Keeps the call plan of foreign procedure `id` for its next call.
    fn keep_foreign_plan(&mut self, id: ForeignId, plan: ForeignPlan) {
        if self.foreign_plans.len() <= id.0 as usize {
            self.foreign_plans.resize_with(id.0 as usize + 1, || None);
        }

        self.foreign_plans[id.0 as usize] = Some(plan);
    }

    /// Call C function `addr` (foreign procedure `symbol`, when it is one). Unless scheduling
    /// is `Exclusive`, other threads may run interpreted code until it returns.
    pub(super) fn call_native(
        &mut self,
        program: &Program,
        addr: u64,
        args: &[u64],
        sig: &ir::Sig,
        symbol: Option<&str>,
        scheduling: NativeScheduling,
    ) -> Res<Rets> {
        // A procedure pointer may name native code built from Jai.
        let reaches_jai = symbol.is_none();

        self.call_native_planned(
            program,
            addr,
            args,
            sig,
            symbol,
            scheduling,
            None,
            reaches_jai,
        )
    }

    /// `call_native`, with the call plan of the procedure when it has been made.
    #[allow(clippy::too_many_arguments)]
    fn call_native_planned(
        &mut self,
        program: &Program,
        addr: u64,
        args: &[u64],
        sig: &ir::Sig,
        symbol: Option<&str>,
        scheduling: NativeScheduling,
        plan: Option<&native::Plan>,
        reaches_jai: bool,
    ) -> Res<Rets> {
        self.read_only.seal();

        // Native code reached through a procedure pointer may release memory; a named foreign
        // procedure was classified by `call_foreign`.
        if symbol.is_none() {
            probe::invalidate();
        }

        // A procedure value is native code's to call already (`proc_value`), unless it cannot
        // be: passing such a one says why.
        for &v in args {
            if let Some(id) = self.func_of(v)
                && let Some(why) = self.uncallable(program, id, v)
            {
                let name = program
                    .func_names
                    .get(id.0 as usize)
                    .map_or("", String::as_str);

                return Err(Trap::new(format!("`{name}`: {why}")).at(self.loc));
            }
        }

        self.hand_thunks_to_c(program, args, reaches_jai)?;

        // While C runs this thread may be inside a wait; a debugger lists where it is.
        let parked = self.debug_park_current();
        let mine = self.take_exec_state();
        let loc = mine.loc;
        let result = {
            // A crash in C names `symbol` and this thread's interpreted call stack.
            let _crash_report = CallGuard::enter(symbol, &mine, program, self.addresses);

            self.call_unlocked(addr, args, sig, scheduling, plan)
        };

        self.put_exec_state(mine);

        if let Some(me) = parked {
            self.debug_unpark_thread(me);
        }

        result.map_err(|m| Trap::new(m).at(loc))
    }

    /// Whether procedure values are native addresses (stubs). A program with narrow pointers
    /// calls no native code, and a stub's address would not fit its pointers.
    pub(super) fn native_procs(&self) -> bool {
        self.host.native_linking() && !self.layout.is_narrow()
    }

    /// The value of procedure `id` in interpreted code (`FuncAddr`, relocations). It is a
    /// native address wherever the host links natively, so native code can call it wherever
    /// the program stores it (struct fields, globals, arrays); interpreted calls through it
    /// are mapped back to the procedure. Otherwise it is a tagged id. A procedure keeps one
    /// value for the interpreter's lifetime.
    pub(super) fn proc_value(&mut self, program: &Program, id: FuncId) -> u64 {
        let i = id.0 as usize;

        if let Some(&v) = self.proc_values.get(i)
            && v != 0
        {
            return v;
        }

        let tagged = proc_addr::func_word(self.proc_width(), id);
        // The signature is known from the moment the procedure is reserved, so the value is
        // the same whether it is taken before or after the body is lowered.
        let value = match program.func_sig(id) {
            Some(sig) if self.native_procs() => {
                // A host that gives no executable memory leaves the value tagged; passing it
                // to native code directly reports that.
                let sig = sig.clone();
                self.thunk(program, id, &sig).unwrap_or(tagged)
            }
            _ => tagged,
        };

        if self.proc_values.len() <= i {
            self.proc_values.resize(i + 1, 0);
        }

        self.proc_values[i] = value;
        value
    }

    /// The interpreted procedure a procedure value names: a tagged id, or a thunk this
    /// interpreter made.
    pub fn func_of(&self, value: u64) -> Option<FuncId> {
        if let Some(proc_addr::Proc::Func(id)) = proc_addr::proc_of(self.proc_width(), value) {
            return Some(id);
        }

        self.thunk_funcs.get(&value).copied()
    }
}

/// What to run when a library declared in `base_dir` is missing and `base_dir` is in a Jacket
/// source checkout's `stdlib/`, whose native libraries and helpers are built rather than
/// shipped beside it as in a release archive.
pub fn checkout_build_hint(base_dir: &str) -> Option<&'static str> {
    let in_checkout = std::path::Path::new(base_dir).ancestors().any(|dir| {
        dir.file_name().is_some_and(|name| name == "stdlib")
            && dir
                .parent()
                .is_some_and(|root| root.join("Justfile").is_file())
    });

    in_checkout.then_some(
        "a source checkout builds the libraries the standard library binds with `just build`",
    )
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod native_handoff_tests {
    use super::*;
    use crate::interp::ValueStack;

    fn signature(params: Vec<ir::Ty>, returns: Vec<ir::Ty>) -> ir::Sig {
        ir::Sig {
            c_fixed: params.len() as u32,
            params,
            returns,
            conv: ir::Conv::C,
            c_varargs: false,
            c_abi: None,
        }
    }

    /// Native code that increments the word its argument points at (a live, aligned stack word).
    extern "C" fn replace_word(word: &mut u64) -> u64 {
        let previous = *word;

        *word = previous + 1;
        previous
    }

    #[test]
    fn a_blocking_call_keeps_parked_arguments_and_execution_state_alive() {
        let mut interp = Interp::native(crate::layout::DataLayout::host());

        interp.stack = ValueStack::heap(4);
        let word = interp.stack.addr() + 16;

        interp.memory().store(ir::Ty::I64, word, 41);
        interp.sp = 3;
        interp.shared();
        let result = interp
            .call_native(
                &Program::default(),
                replace_word as *const () as usize as u64,
                &[word],
                &signature(vec![ir::Ty::Ptr], vec![ir::Ty::I64]),
                Some("parked_argument_test"),
                NativeScheduling::Blocking,
            )
            .unwrap();

        assert_eq!(result.first(), Some(&41));
        assert_eq!(interp.memory().load(ir::Ty::I64, word), 42);
        assert_eq!(interp.sp, 3);
        assert!(interp.holds_baton());
    }

    #[test]
    fn a_native_argument_error_still_reacquires_and_restores_the_stack() {
        let mut interp = Interp::native(crate::layout::DataLayout::host());

        interp.stack = ValueStack::heap(1);
        interp.memory().store(ir::Ty::I64, interp.stack.addr(), 77);
        interp.shared();
        // The fixed-shape bridge must reject this oversized frame before calling C.
        let result = interp.call_native(
            &Program::default(),
            replace_word as *const () as usize as u64,
            &[0; 128],
            &signature(vec![ir::Ty::I64; 128], vec![ir::Ty::I64]),
            Some("oversized_argument_test"),
            NativeScheduling::Blocking,
        );

        assert!(result.unwrap_err().message.contains("too many"));
        assert_eq!(interp.memory().load(ir::Ty::I64, interp.stack.addr()), 77);
        assert!(interp.holds_baton());
    }

    // The thread's `errno` or last error, which `last_error` reads and writes.
    use crate::interp::last_error::{get as read_error, set as write_error};

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    extern "C" fn failed_wait(error: i32) -> i32 {
        write_error(error as u32);
        -1
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    extern "C" fn read_errno() -> i32 {
        read_error() as i32
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn a_native_call_sees_errno_the_program_wrote_since_the_last_one() {
        let mut interp = Interp::native(crate::layout::DataLayout::host());
        let failed = &signature(vec![ir::Ty::I32], vec![ir::Ty::I32]);
        let read = &signature(vec![], vec![ir::Ty::I32]);

        for scheduling in [NativeScheduling::Short, NativeScheduling::Exclusive] {
            interp
                .call_native(
                    &Program::default(),
                    failed_wait as *const () as usize as u64,
                    &[33],
                    failed,
                    Some("failed_wait_test"),
                    scheduling,
                )
                .unwrap();
            // The program's `set_errno(0)` before a `readdir`: a store through errno's address.
            write_error(0);
            let seen = interp
                .call_native(
                    &Program::default(),
                    read_errno as *const () as usize as u64,
                    &[],
                    read,
                    Some("read_errno_test"),
                    scheduling,
                )
                .unwrap();

            assert_eq!(seen.first().copied().unwrap() as i32, 0, "{scheduling:?}");
        }
    }

    #[cfg(windows)]
    extern "C" fn fail_with(code: u32) -> i32 {
        write_error(code);
        -1
    }

    #[cfg(windows)]
    extern "C" fn read_last_error() -> u32 {
        read_error()
    }

    #[cfg(windows)]
    #[test]
    fn the_next_native_call_sees_the_last_error_the_last_one_left() {
        let mut interp = Interp::native(crate::layout::DataLayout::host());
        let failed = &signature(vec![ir::Ty::I32], vec![ir::Ty::I32]);
        let read = &signature(vec![], vec![ir::Ty::I32]);

        for scheduling in [NativeScheduling::Short, NativeScheduling::Exclusive] {
            interp
                .call_native(
                    &Program::default(),
                    fail_with as *const () as usize as u64,
                    &[18],
                    failed,
                    Some("fail_with_test"),
                    scheduling,
                )
                .unwrap();
            // The interpreter's own work between the two calls, such as looking up
            // `GetLastError` on its first use.
            write_error(0);
            let seen = interp
                .call_native(
                    &Program::default(),
                    read_last_error as *const () as usize as u64,
                    &[],
                    read,
                    Some("read_last_error_test"),
                    scheduling,
                )
                .unwrap();

            assert_eq!(seen.first().copied().unwrap(), 18, "{scheduling:?}");
        }
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn interrupted_and_timed_out_returns_preserve_errno_after_reacquiring() {
        let mut interp = Interp::native(crate::layout::DataLayout::host());

        interp.shared();

        for error in [4, crate::interp::errno::ETIMEDOUT_HOST as i32] {
            let result = interp
                .call_native(
                    &Program::default(),
                    failed_wait as *const () as usize as u64,
                    &[error as u64],
                    &signature(vec![ir::Ty::I32], vec![ir::Ty::I32]),
                    Some("failed_wait_test"),
                    NativeScheduling::Blocking,
                )
                .unwrap();

            assert_eq!(result.first().copied().unwrap() as i32, -1);
            assert_eq!(std::io::Error::last_os_error().raw_os_error(), Some(error));
            assert!(interp.holds_baton());
        }
    }
}

/// The libraries of the standard library that exist on one system only, and that compile-time
/// code can reach through a module: library, module, system, its name, the machine that has it.
const ONE_SYSTEM_LIBRARIES: [(&str, &str, crate::target::TargetOs, &str, &str); 1] = [(
    "native/portable_watch",
    "File_Watcher",
    crate::target::TargetOs::MacOS,
    "macOS",
    "a Mac",
)];

/// Whether the library of foreign procedure `id` is one of the system's.
fn foreign_is_system(program: &Program, id: ForeignId) -> bool {
    program.foreigns[id.0 as usize]
        .library
        .is_some_and(|library| program.libraries[library].system)
}

#[cfg(test)]
mod tests {
    use super::is_special;

    #[test]
    fn only_symbols_the_interpreter_watches_are_special() {
        for symbol in [
            "pthread_create",
            "pthread_mutex_lock",
            "nanosleep",
            "exit",
            "_exit",
            "ExitProcess",
            "abort",
            "atexit",
            "readlink",
            "_NSGetExecutablePath",
        ] {
            assert!(is_special(symbol), "{symbol}");
        }

        for symbol in ["labs", "malloc", "write", "sqrt", "fork", "dlopen"] {
            assert!(!is_special(symbol), "{symbol}");
        }
    }
}
