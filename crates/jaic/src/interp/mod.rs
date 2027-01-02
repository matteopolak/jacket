//! IR interpreter. Runs `#run` code at compile time and whole programs in
//! scripting mode and in the browser.
//!
//! Memory is real: pointers are host addresses, globals and stack slots live
//! in host allocations, and foreign procedures are called natively (or
//! through `Host` shims where no dynamic linker exists, e.g. wasm). Where native
//! code can reach them (native linking on x86-64 and arm64), procedure values
//! are stubs native code can call (`native/callbacks.rs`); elsewhere they are
//! tagged non-canonical addresses that only the interpreter can call.
//!
//! The interpreter (`crates/jaic/src/interp`) runs IR: `#run` and other compile-time code, `jaic -interp` programs, and the browser playground. Memory is real host memory. Foreign procedures are called natively (`native.rs`) or through a `Host` shim where there is no dynamic linker (wasm).
//!
//! ```sh
//! jaic file.jai -interp -- a b     # main gets argc/argv: [file.jai, a, b]
//! ```
//! Arguments between `-` and `--` go to a metaprogram. The program runs in the main file's directory.
//!
//! ## Data layout
//!
//! `Interp::new(host, layout)` takes the program's `DataLayout`. Compiler reads and writes of program memory (`read_u64`, `read_ptr`, `read_view`, `put_ptr`) go through it. Targets with the host's pointer width and byte order use host addresses. A narrower target (wasm32) runs in an **address window** (`interp/window.rs`): one 3 GiB host region shared by the whole process, where a program address is the offset from the region's base, so a 4-byte pointer holds every address the program can name. The low 64 KiB is never mapped, so null and small integers trap. The next 256 MiB is a pool of 16 read-only slots (16 MiB each) for compile-time constants (`ReadOnlyData`); the rest is the heap, committed 1 MiB at a time with a free list.
//!
//! - `Interp::set_host` attaches the window to any host, so `SandboxHost` and a native host see the same addresses. `host_addr`/`program_addr` convert; loads and stores add the base.
//! - In the 4-byte-pointer window procedure values are `0xE000_0000 | id` (interpreted) and `0xF000_0000 | id` (foreign), outside the heap (`interp/proc_addr.rs`).
//! - Data the compiler hands to compile-time code (syntax strings, `Compiler` records) must live in the window: use `keep_narrow`, `zeroed_block` and `Interp::keep`, not host allocations.
//! - A big-endian program's loads, stores and atomics are swapped. The table below says which helper moves which value.
//!
//! ## Execution
//!
//! `Interp::call` is the entry from the compiler; `run_code` (`interp/code/run.rs`) runs a body.
//!
//! ### Code form
//!
//! - The IR is shaped for LLVM (every local in a stack slot), so on a procedure's first call `code::build` turns each block into 16-byte `Op`s: slot loads and stores become register ops, constants fold, and compare-and-branch pairs fuse. A 64-bit division or remainder by a non-zero constant is its own op, so it never looks at its type at run time.
//! - `code/promote.rs` turns scalar slots whose address is never taken into registers; `ir/sink.rs` drops dead local stores and moves the setup of temporaries into the branch that uses them (compiled output gets the same move).
//! - Registers live on the interpreter stack, so a call allocates nothing.
//! - Locations are positional: a `Loc` op sets the location of every op after it, and blocks without one inherit from the first block that branches to them.
//! - The program's last-error value (`GetLastError`, `errno`) is shared with the interpreter and preserved across the interpreter's own system calls.
//!
//! ### Traps and limits
//!
//! - `debug_break()` stops the program with a runtime error, so a failed `assert` ends it.
//! - Bounds checks are the `BoundsCheck` intrinsic (pointers and arrays); pointer indexing is never checked.
//! - `step_budget` counts steps: loop back-edges, calls and `switch` jumps, plus one step for every 1,024 bytes a call hands out, copies or fills (`Host::take_work`, `memcpy`, `memset`), and traps with `execution budget exhausted`. The language server, jailint and the playground set it; `jaic` does too unless `-run_budget 0`.
//! - String literals and other `read_only` globals live in one page-protected region, so a write traps instead of changing every equal literal.
//! - A load, store or copy through a pointer into the stack above the running frame traps with `use of stack memory after its procedure returned: read at 0x...`. That memory belongs to procedures that have returned. The check is one comparison per access, so a pointer to a dead frame that a later call has reused is not caught.
//!
//! ### Hosts
//!
//! What answers a foreign procedure is found by its name once, on its first call (`ForeignTarget` in `foreign.rs`): the host's stand-in (`Host::stand_in`), the library call a machine answers for another system, the Win32 procedure and the memory check. Later calls match no names.
//!
//! `Host::foreign` can implement a foreign symbol itself. `SandboxHost` (`interp/sandbox.rs`) is the browser's operating system: a virtual clock, an in-memory file system over a read-only base, one CPU and the heap. `jaic -interp -os wasm file.jai` runs a program on it natively. The sandbox heap marks freed blocks and a 16-byte guard after every block; loads, stores and the `memcpy`, `memmove`, `memset`, `memcmp`, `strlen`, `strcmp` and `strncmp` stand-ins trap on them as a use after free or heap buffer overflow. The stand-ins check every byte they touch before they run (`Interp::check_libc_access`): the null page, an address no memory has, a write to read-only data, the stack of a procedure that has returned, and the heap guards. The trap is the one an interpreted access gets, with ``(in the call to `strlen`)`` added. Its paths start at `/`; on a Windows host it names a drive's files `/C:/...`, so `C:/a` and `/C:/a` are one file, and `host_path` turns a sandbox path back into the host's.
//!
//! ### Kinds of value
//!
//! Numbers that mean different things have different types, so mixing them does not compile. A program address is a plain word, as the program computes it (`params::GuestAddr` where a table row takes one); a host address is `HostAddr`, which only `AddressMap` turns into one and back. `errno.rs` has the interpreter's error number (`Errno`, Linux's numbering), the program system's (`ProgramErrno`) and the host's (`HostErrno`). `windows_types.rs` has `Handle` and `WinError`, and `host_pages.rs` has `Reserved` and `Committed` stack sizes. The stack size a program asks a thread or fiber for does not size the interpreter's stacks.
//!
//! ### File calls
//!
//! `interp/files` describes every file, stream and folder call of a C library once, and performs it once for each kind of world:
//!
//! - `files.rs` is the typed interface, [`Files`](files::Files): descriptors are `Fd`, a failure is an `Errno` (Linux's numbers) or `Refused` (no answer), and paths are bytes.
//! - `files/calls.rs` is the table: each row is a call with its typed parameters, its names and what it returns on failure. The `calls!` macro makes the call (`FileCall`) and its request (`FileRequest`) from the rows, reading each argument by its type (`params.rs`); `syscall` alone reads its own arguments, since its first one picks the row. `calls::answer` performs the request. Name lookup, `reach` and the sandbox all read this table.
//! - `files/virtual_files.rs` is the sandbox's implementation, in memory. It cannot reach the machine: it has no access to `std::fs`.
//! - `files/host_files.rs` is the machine's; what differs between kinds of machine is in one module per kind (`host_files/unix.rs`, `windows.rs`).
//!
//! The C library's own state (streams, open folders) is `calls::CLibrary`, and `calls::World` is what a caller provides: its `Files`, memory blocks and output. The Win32 calls (`interp/windows.rs`) use the same `Files`, translating paths, rights and error numbers.
//!
//! To add a file call: add a line to the table in `files/calls.rs` and an arm that performs it; add an operation to `Files` only if none fits.
//!
//! The editor compiles one program for every target, so the sandbox also stands in for Windows and Objective-C calls a metaprogram makes. Process creation and shared memory fail with `EPERM` instead of trapping. An unknown call traps with "unavailable".
//!
//! To add a call that is not a file call: add a member to the API's enum in `sandbox/symbols.rs` (one place names every such symbol; a symbol must not appear in two APIs) and an arm in the area's `*_call`. Arguments arrive as raw `u64`s; report errors through `set_errno` and return -1.
//!
//! ### Time calls
//!
//! The same shape as the files, in `interp/clock`:
//!
//! - `clock.rs` has the typed interface, [`Clock`](clock::Clock): reading a named clock (`ClockKind`), its step, sleeping and the time zone. It also has the table of time calls (`TimeCall`) and `clock::answer`, which performs one, writing `timespec`, `timeval` and `struct tm` records.
//! - `clock/host.rs` is the machine's (`HostClock`), with one module per kind of host. The sandbox's virtual one is in `sandbox/time.rs`; it reads the machine's only through clocks an embedder hands over (`SandboxHost::wall_clock`, `steady_clock`).
//! - `calendar.rs` is the one calendar: `struct tm` and `SYSTEMTIME` are both written from it.
//!
//! Which number names which clock is the program's system's (`posix.rs`). The Win32 time calls read the same `Clock` (`windows.rs`). Once a program has threads, its sleeps block in the scheduler instead (`threads`).
//!
//! The environment is the same shape and smaller: `environment.rs` has the interface every `getenv` reads, on either side.
//!
//! ### Starting processes
//!
//! `spawn.rs` describes the `posix_spawn` family, `pipe2` and `fcntl` once (`SpawnCall`) and has the typed interface, [`Processes`](spawn::Processes): pipes, `fcntl`, and starting a program with its file actions and attributes. `posix/process.rs` is the machine's own children, for a program of another POSIX system; `sandbox/children.rs` is the supervised children of a trusted sandbox, which also reads, polls, waits for and signals them. Any other sandbox refuses, and a Windows host starts programs through the Win32 calls (`sandbox/win_children.rs`).
//!
//! ### Mapped memory
//!
//! `mapping.rs` describes the `mmap` family once (`MapCall`) and has the typed interface, [`Mappings`](mapping::Mappings). `posix/memory.rs` maps the host's pages for a program of another POSIX system, `foreign/answers/windows_host.rs` makes them with `VirtualAlloc`, and `sandbox/virtual_memory.rs` gives out private anonymous pages of its own, up to a limit, and changes only those.
//!
//! ### Signals
//!
//! `signals.rs` describes each signal call once (`SignalCall`). Only one kind of world has signals: `posix/signals.rs` answers them with the host's, for a program of another POSIX system, translating numbers and sets by name. The sandbox has none, beyond ending a supervised child (`sandbox/children.rs`).
//!
//! ### Thread calls
//!
//! `thread_calls.rs` describes each `pthread` call once (`ThreadCall`) and has the typed interface, [`Scheduler`](thread_calls::Scheduler), and each synchronisation call (`SyncCall`). `threads/ops.rs` implements it with an OS thread per program thread, which blocks, and `threads_inline.rs` with all of them on one, which suspends. The calls only another C library needs (semaphores, read-write locks, keys, attributes) are in `threads/posix_sync.rs` and the Win32 ones (`Win32Call`) in `threads/win32.rs`, both on the OS-thread scheduler only.
//!
//! ### Win32 calls
//!
//! `sandbox/symbols.rs` describes each Win32 procedure answered in place of Windows once (`WinFn`), with its typed arguments. `windows.rs` translates them to the operations above (`Files`, `Environment`, the clock) for the sandbox and for a compile of a Windows program; `sandbox/win_children.rs` runs processes where the host lets the sandbox do so.
//!
//! ### Compile-time code for another target
//!
//! `#run` runs on the compiling machine whatever `-os` says, but in a cross build a plain `#run` is compiled for the target; `#run,host` is compiled for this machine by a second compiler, the host twin (`sema/host_twin.rs`).
//!
//! A plain `#run` was built against the target's system API, and native calls have to match it:
//!
//! - **Windows target on another host**: Win32 file, time and memory calls are answered over the machine's files (`interp/windows_native.rs`, sharing `interp/windows.rs` with the sandbox).
//! - **A target whose OS is not the host's**: the C libraries (`c`, `libc`, `m`, `pthread`, `dl`) differ in symbols (`open64`, `stat$INODE64`), records (`struct stat`, `struct dirent`), flags (`O_CREAT` is `0x40` on Linux and `0x200` on macOS), `errno` numbers and system call numbers. `foreign/reach.rs` is the table that decides each procedure:
//!   - `SAME_IN_EVERY_C_LIBRARY` (memory, strings, numbers every library sizes alike, `getenv`, exit) runs natively everywhere, the Windows C runtime included.
//!   - Between Linux, Android and macOS, `SAME_IN_POSIX_C_LIBRARIES` (`long` numbers, descriptor reads and writes, `FILE*` streams, path calls such as `mkdir`, `mkdtemp` and `rename`) runs natively too, and `POSIX_RENAMED` maps a name only one library has (`fopen64`, `realpath$DARWIN_EXTSN`) to the other's name for the same procedure.
//!   - Between the same three, `posix/native.rs` answers in the target's ABI: `errno` (a cell of the program's own, in its numbers), `open` flags, the `stat` family and directories (through `interp/files`), `strerror` and `sysconf`; the clocks whose numbers or records differ (`interp/clock`), signal sets and process signals (`posix/signals.rs`), starting and waiting for processes (`posix/process.rs`), mapped memory (`posix/memory.rs`), and locks, semaphores, thread keys and attributes (`threads/posix_sync.rs`). Around every native call of the target's C library the program's `errno` is handed to the host's and taken back (`last_error::translate_next`).
//!   - A Windows host answers a POSIX target's environment, mapped memory, process id and output (`HostCall`, `foreign/answers/windows_host.rs`), its time calls (`interp/clock`) and its file calls (`interp/files`), not processes. No host starts processes for a Windows target.
//!   - Everything else (`uname`, `mremap`, `sigaction`, a Windows C runtime `fopen`) is refused with an `unavailable` error naming the call.
//!
//!   Other libraries (libclang, a framework, a program's own `#library`) keep their native lookup.
//!
//! The per-OS numbers and records live in `interp/posix.rs` and `interp/posix/records.rs`, shared with the sandbox's libc, which answers macOS programs in Darwin's flags and error numbers the same way. Values pass between the two ABIs as neutral ones: an `Open` for open flags, Linux numbers for errors. `posix/tests.rs` compiles the stdlib's generated POSIX declarations for every target and asserts each table value, so a table that drifts from the declarations fails there.
//!
//! To answer another call: add it to its family's enum (`PosixFn` in `posix/native.rs` names them; a file call is listed in its `answered_file_call`) and to `POSIX_ANSWERED` (or, for a Windows host, to `HostCall`), and the constants or record it needs to `PosixAbi` or `records.rs` with an assertion in `posix/tests.rs`. Only a procedure whose arguments, results and effects mean the same in both libraries belongs in a `SAME_IN_*` list or `POSIX_RENAMED`.
//!
//! ### Native foreign calls
//!
//! Every call in `native.rs` goes through one C prototype with 8 integer and 8 `double` register arguments plus 16 stack slots. Arguments are classified with `jaic::abi` (shared with `jaic-llvm`).
//!
//! - A foreign procedure's call plan (`native::Plan`, kept in `ForeignPlan`) is made on its first call: the C ABI classification of its result and aggregate arguments, its scheduling kind and, on macOS, whether the callee needs the main thread. Later calls only marshal arguments. `foreign_flags` also records once per symbol whether `call_foreign` must look at its name (thread, process-ending and executable-path calls: `is_special`), so an ordinary C call does no name matching, and a `Host` whose `answers_foreign` is false (`NativeHost`) is not asked. A call whose arguments and result are all scalars that fit the registers (`Plan::scalar`) skips the stack slots and takes `register_call`. Change how a signature is classified in `Plan::new`, not in the call path; `native::call` makes a throwaway plan for calls through a procedure pointer.
//! - A procedure's value is the address of a stub made at run time (`native/stubs.rs`), with the procedure's own ABI: the platform's C one for `#c_call`, and otherwise the Jai one, context pointer first, as native builds pass it. So an interpreted program can hand any procedure to a library: in a struct, in the context's allocator, or as an argument, to be called from any thread. Stubs come in blocks of 4096 as they are needed and are never unmapped; a finished interpreter's stubs are reused. A block is written, then made executable, so no page is writable and executable at once. A variadic `#c_call` procedure, or one passing a `long double` wider than `float64`, cannot be run for native code: passing it to a foreign procedure is a runtime error naming it, and a call of one stored in memory ends the run with its name.
//! - A library's procedure that the interpreted program calls is called by the same rules (`native.rs`; `native/jai.rs` for a Jai-convention one with several results).
//! - On macOS `jaic` parks the main thread and runs the compiler on a 1 GiB worker. Foreign calls into a system framework, the Objective-C runtime or a library that links one of them or a UI framework (`AppKit`, `Cocoa`, `UIKit`, `Carbon`, `WebKit`, `MetalKit`) go to the main thread; libc calls and other libraries stay on the worker, so a callback from them can park its fiber.
//! - A fault in native code is caught and reported.
//!
//! ### Threads
//!
//! Programs using `Thread` run on a cooperative scheduler, chosen by `Host::cooperative_threads()`. Thread slots and handles, mutexes and condition queues share one model (`interp/thread_sync.rs`); the schedulers differ only in how a blocked thread gives up its turn.
//!
//! A thread's slot is free again once the thread has finished and its handle is gone (`pthread_join`, `pthread_detach`, `CloseHandle`). A handle is the slot plus one with the slot's generation in the high 32 bits, so one kept past that is rejected (`EINVAL`) instead of naming the thread that took the slot. A mutex held by a thread that ended stays held, by nobody; `Mutexes` tracks what each thread owns, so ending a thread costs what it held. Compile-time code cannot suspend, so the inline scheduler's tests run a program (`threads_inline_tests.rs`) where the native ones use `#assert`.
//!
//! - **Native** (`threads.rs`): several OS threads exist but only the one holding the baton runs interpreted code. Callbacks from foreign threads are adopted into a scheduler slot and may block like a Jai thread.
//! - **Win32** (`threads/win32.rs`): `CreateThread`, `WaitFor*`, critical sections and friends map onto the same scheduler.
//! - **Inline** (`threads_inline.rs`, wasm): all threads take turns on one host thread; a thread that must wait suspends with a `Suspended` trap and its frames save themselves.
//! - `compare_and_swap` carries the operand width as a fourth argument.
//!
//! Known host semaphore waits give up the native baton before entering C, so a runnable peer can supply the signal without waiting for the short-call grace. The host SDK address, a core system-library binding and the actual loader provider must match (`native/waits.rs`): the Mach header belonging to the already loaded kernel-library handle on macOS, or the already loaded libc link map on glibc Linux. Other loader providers retain the conservative policy; proofs are prepared once before native guest execution, so classification does not alter a guest’s pending loader error. A user library with the same symbol spelling and opaque calls retain the existing timed-steal policy. Fork calls retain exclusive execution. Arguments and the caller’s execution state stay parked until it reacquires the baton, including on a native error return. A nested C callback reacquires normally; returning from it to C resumes the conservative short-call policy.
//!
//! Thread groups notify the selected worker and stealing peers when work becomes available. Appending to a queue only publishes its entry: completed queues have no semaphore waiter, so they do not post notifications. `get_completed_work` polls those queues; the internal `wait_until_idle` uses the group’s outstanding-work condition. Keep these wake policies in `stdlib/internal/thread/group.jai` when changing queue ownership. The public counting `Semaphore` and available-work broadcasts retain their existing behavior.
//!
//! ### Fibers
//!
//! `fiber_init`, `fiber_switch` and `fiber_free` start a procedure on its own stack and switch between stacks (fibers).
//!
//! ## Changing the interpreter
//!
//! - New IR instruction: add it to `inst_vals` in `ir/analysis.rs` (definitions and uses; a missing use lets a needed definition be dropped), then translate it to an `Op` or fall back to `Op::Ir`.
//! - New op: keep `Op` at 16 bytes. An op that folds a register away calls `fold`; one reading an uncounted register adds to `uses`.
//! - Native call shapes: `call_as` in `native.rs` and `native/jai.rs` call what `native/callbacks.rs` receives, and must stay mirror images. A change to how a backend returns Jai results shows up in `Compiler::result_in_memory`.
//! - Threads: anything touching `Interp` from a thread holds the baton; never hold the `Shared` lock across a native call. A new blocking primitive needs a `Block` variant and a case in `Sched::expire_waits`.
//! - Extend known native waits only with host SDK identity checks and a system-library binding; keep unknown calls conservative. Preserve caller identity before handing the baton on, and cover no-peer, cancellation, native return values and nested callbacks.
//! - New compiler operation: an `Operation` in `build/public_api/mod.rs`, a handler, the engine call in `build/engine.rs`, and a bodiless `#compiler` declaration in `stdlib/Compiler`.
//! - Writing a global from the compiler: use `initialize_global`; a plain write into a `read_only` global faults. New ways to write memory call `check_writable`, and new ways to read it call `check_readable`.
//! - x86-64 on an arm64 Mac: `cargo build -p jaic-cli --no-default-features --target x86_64-apple-darwin`, run with `arch -x86_64`.
//!
//! ## Limits and profiling
//!
//! - `STACK_SIZE` (32 MiB) and `MAX_DEPTH` (20,000 frames) in `interp/mod.rs`; thread and fiber sizes in `threads.rs`, `fibers.rs`. They hold in the browser too, whose own stack is much smaller: calls deeper than `HOST_CALLS` are unwound into saved frames, as a suspending thread's are (`Interp::unwinding`).
//! - `-profile` counts calls, blocks and instructions per procedure; `-coverage` writes line counts at exit.
//!
//! ## Related code and tests
//!
//! `ir`, `build.rs`, the platform's dynamic loader, `stdlib/Thread/`, `stdlib/Atomics/`. Tests: `tests/compiler/regressions/threads-*.jai`, `tests/compiler/native/fibers/`, `crates/jaic-cli/tests/{cli,native}.rs`.
//!
//! Compile-time code, `jaic -interp` and the playground see program memory as the target lays it out: the target's pointer width, byte order and record layouts, from its `DataLayout`. The table below says which part of the interpreter owns each of those facts, so a new path that touches program memory knows which helper to use.
//!
//! Program memory is host memory that holds the target's bytes. Three facts can differ from the host:
//!
//! | Fact | Where it is handled |
//! |---|---|
//! | Address width | `AddressMap` (`interp/addresses.rs`), made by the address window (`interp/window.rs`): a 2- or 4-byte program address is an offset into one host region and wraps at its own width |
//! | Byte order | `Interp::in_register_order` swaps every interpreted load and store; `DataLayout::read_*`/`write_*` swap the compiler's own reads and writes |
//! | Record layout | `DataLayout::pack` and the program's own types; never hard-coded offsets |
//!
//! A program whose memory differs from the compiler's in any of them (`DataLayout::is_foreign_memory`) never calls native C: its foreign calls go to the sandbox host's emulated library, and plain `#run` stays on the target compiler instead of the host twin.
//!
//! ## The address map
//!
//! `AddressMap` is the one owner of how a program address relates to host memory. It is `Copy`; the interpreter keeps one (`Interp::addresses`) and hands it to whatever else reaches program memory.
//!
//! | Method | What it does |
//! |---|---|
//! | `host(addr)` / `program(host)` | program address to host address and back (`Interp::host_addr`, `program_addr` call these) |
//! | `offset(addr, off)` | pointer arithmetic, wrapping at the pointer width |
//! | `int_ty(ty)` | the register type of an IR type: `Ptr` is the integer of the pointer width, so integer casts to pointers and pointer compares wrap and mask like the native program's |
//! | `reported(host)` | the address a fault names: the program's when `host` is in its space |
//! | `never_wraps(off)` | whether lowering may fold a constant offset into a frame or global address |
//! | `data_limit()`, `pointer_size()` | where procedure values start, and the width `proc_addr` encodes them at |
//!
//! With host-sized pointers the map is `AddressMap::HOST` (base 0, nothing wraps before 64 bits). Byte order is not the map's: it stays in `DataLayout` and `Interp::in_register_order`.
//!
//! Every path that moves a value between the host and program memory goes through one of these, by who is moving it:
//!
//! - **Interpreted code.** `Interp::load`/`store` and the frame accessors in `code/run.rs` take a program address, map it with `AddressMap::host` and swap. Lowering (`code/build.rs`) turns every `Ptr` in an instruction into `int_ty(Ptr)`, and on a narrow target a pointer add becomes an add at that width. A fault caught by the guard is reported through `AddressMap::reported`, as is a crash inside a foreign call (`crash.rs`). A frame slot of type `Ptr` is accessed at the target's pointer width. Atomics (`interp/atomics.rs`) swap too: exchange, compare-exchange and the bitwise operations work on swapped operands directly; add and subtract on swapped memory run as a compare-exchange loop.
//! - **The compiler.** `Interp::read_*`/`put_*`, `peek`/`poke` and the freezer read and write with the target `DataLayout`. The freezer asks `Interp::is_integer_address` whether a pointer can name compile-time memory at all: on a narrow target, values below the window's first offset or past its span are integers cast to pointers (`SIG_ERR`, registry roots).
//! - **The emulated C library.** Stand-ins in `interp/sandbox` reach memory only through `sandbox/guest.rs`. A call runs inside `guest::with_memory`, which sets the program's `AddressMap` and `DataLayout` for that call. `read_word`/`write_word` move pointers, `read_size`/`write_size` move `size_t`, and `read_uint`/`write_uint` move a field of any width in the program's byte order.
//! - **Records the library fills.** `struct stat`, `struct tm` and `struct timespec` are member lists placed with `DataLayout::pack` (`posix/records.rs`, `clock.rs`), so one list serves every CPU whose C library declares the record the same way; the alignment of a 64-bit field on i686 and armv7 comes from the layout. A C `long` is `guest::layout().c.long` bytes, and a time field `layout().c.time_long` bytes (8 on wasm).
//! - **Addresses the interpreter hands out.** Anything the program gets a pointer to (a `setlocale` result, an allocation, a mapping) lives in program memory: `SandboxHost::alloc` and the window's page allocator. A host static's address is not a program address on a narrow target.
//! - **Mappings.** `mmap`, `mprotect` and `munmap` reserve and commit host pages through `interp/host_pages.rs` on every host, or take pages from the window. Unmapping part of a mapping decommits that part; the reservation is released with the last part.
//!
//! ## Changing the memory model
//!
//! - New libc stand-in: read and write through `guest`; use `write_word` for pointers and `write_size` for `size_t`, never `write_u64` for them.
//! - New filled record: add its member list to `posix/records.rs` and pick it by OS and CPU in the matching `*_members` function (`stat_members`); check it against the stdlib's declaration for every CPU (the unit test there compares record sizes).
//! - New time64 entry point of a 32-bit C library (`__clock_gettime64` and friends): alias it in `sandbox/symbols.rs` to the call it stands for.
//! - New interpreted memory access (an intrinsic that writes memory): go through `Interp::store` or call `in_register_order` yourself.
//! - New way to make or show an address (an op, a host call returning a pointer, an error naming an address): go through `AddressMap`; never add the window base or mask by hand.
//! - New target: if its record layouts follow an existing list, nothing changes here; otherwise add a list.
//!
//! ## Settings
//!
//! None. Everything follows `Options::layout`, chosen by `Target::data_layout`.
//!
//! ## Related code
//!
//! `crate::layout::DataLayout`, `interp/addresses.rs`, `interp/window.rs`, `interp/host_pages.rs`, `interp/sandbox/guest.rs`, `interp/atomics.rs`. Tests: `crates/jaic-cli/tests/n_bit_targets.rs` runs programs for i686, armv7, wasm32, s390x and powerpc64 in the interpreter; `crates/jaic/src/interp/sandbox/tests.rs` checks the records byte by byte.

mod asm;
mod calendar;
mod clock;
pub use clock::host::{steady as host_steady_clock, wall as host_wall_clock};
mod atomics;
mod code;
mod compile_calls;
pub mod unit_events;
pub(crate) use compile_calls::CompileCall;
#[cfg(not(target_arch = "wasm32"))]
mod crash;
mod errno;
mod files;
pub use calls::CLOSED;
#[cfg(not(target_arch = "wasm32"))]
pub use crash::CRASH_STATUS;
pub use spent::compile_time_spent;
mod addresses;
mod arith;
mod calls;
#[cfg(windows)]
mod console_out;
#[cfg(test)]
mod contention_tests;
mod debug;
mod debug_inspect;
mod debug_threads;
mod environment;
pub use environment::host_variable;
mod executable_path;
pub mod expression;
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
pub mod processor;
#[cfg(all(
    any(unix, windows),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
mod shadow;
use intrinsics::wide_int_is_fast;
mod ir_fallback;
mod lanes;
mod last_error;
pub mod line_cover;
mod mapping;
mod memory;
mod native;
#[cfg(windows)]
pub(crate) use native::archive_has_no_dll;
pub mod note_watch;
pub(crate) mod opened;
mod params;
mod platform;
pub mod portability;
mod posix;
mod probe;
mod proc_addr;
mod process;
#[cfg(any(unix, windows))]
mod processors;
pub mod profile;
mod read_only;
mod rets;
mod sandbox;
mod signals;
mod spawn;
pub(crate) mod spent;
mod thread_calls;
mod thread_sync;
#[cfg(not(target_arch = "wasm32"))]
mod threads;
mod threads_inline;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod threads_inline_tests;
mod trap;
pub mod visibility;
mod window;
mod windows;
mod windows_memory;
#[cfg(not(target_arch = "wasm32"))]
mod windows_native;
#[cfg(unix)]
mod windows_system;
mod windows_types;
use std::collections::BTreeMap;

pub use foreign::checkout_build_hint;
pub use heap_arena::has_heap_arena;
#[cfg(target_os = "macos")]
pub use native::main_thread;
pub use native::{
    add_library_dir, extra_library_dirs, homebrew_lib_dir, library_dirs, missing_library,
    set_library_dirs, set_missing_libraries,
};
pub use sandbox::{SandboxHost, SharedHost, StandIn};

/// The machine's name for `path` as compile-time code spells it: a POSIX program or a sandbox on a
/// Windows host names the files of drive `C:` `/C:/...`, which the host's file calls do not take.
pub(crate) fn host_path(path: &str) -> std::path::PathBuf {
    sandbox::host_path(path).into_owned()
}

#[cfg(not(target_arch = "wasm32"))]
pub use threads::DEADLOCK_GRACE;

use self::addresses::AddressMap;
pub(super) use self::arith::{bin_total, cmp_shifted, divides, shift_of};
use self::arith::{conv, int_bin, mask};
use self::calls::{FrameExit, suspended};
use self::frames::{ExecState, Frame, ValueStack};
use self::globals::GlobalMem;
pub(crate) use self::globals::ZeroedBlock;
pub use self::host::{
    Effects, ForeignCall, Hook, Host, LocationLayout, NativeHost, PendingDataGlobal,
};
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

/// What a partly committed value stack commits at a time.
const VALUE_STEP: host_pages::Committed = host_pages::Committed(16 << 10);
const MAX_DEPTH: usize = 20_000;

/// How many calls of a browser build may be on the host's stack before they are unwound into
/// saved frames ([`Interp::unwinding`]). A call takes some of the JavaScript engine's own stack, whose
/// size a module can neither set nor ask for. This is no limit of the program, only how often its calls
/// are unwound.
const HOST_CALLS: usize = 128;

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

/// A code `compiler_get_code` made.
pub struct MadeCode {
    /// Index into `Interp::codes`.
    pub id: usize,
    /// The code whose scope it takes.
    pub scope_from: usize,
    /// The text its spans point into, until the compiler adopts it.
    pub source: std::sync::Arc<str>,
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
    /// The writable globals in `globals` that are not scratch: what one run can leave to the
    /// next (`state_changed`).
    state: Vec<GlobalId>,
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
    /// What answers each foreign procedure's calls; filled with its flags.
    foreign_targets: Vec<foreign::ForeignTarget>,
    /// What the run in progress did that a cached module could not replay (`unit_events`).
    pub unit_events: unit_events::UnitEvents,
    /// How each foreign procedure is called, made on its first native call.
    foreign_plans: Vec<Option<foreign::ForeignPlan>>,
    /// How many of the program's libraries `load_required_libraries` has looked at.
    libraries_loaded: usize,
    libraries: HashMap<usize, Result<Option<native::Library>, String>>,
    #[cfg(not(target_arch = "wasm32"))]
    windows: windows_native::NativeWindows,
    /// What compile-time calls to the C library of another OS than the host's keep.
    #[cfg(any(unix, windows))]
    foreign_host: foreign::HostState,
    /// What plain `#run`s call that not every machine can.
    pub(crate) run_calls: portability::RunCalls,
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
    /// The processor the compile-time code running now describes; `None` while it asks the
    /// real one (a `#run,host`, or a target of `native`).
    pub described: Option<processor::Processor>,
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
    /// The compiler has just made `ct_type_table` for the call that waits for it, which runs again.
    type_table_made: bool,
    /// `compiler_set_type_info_flags` calls (type descriptor global, flags) not applied yet.
    pub pending_type_flags: Vec<(GlobalId, u32)>,
    /// This interpreter belongs to a host twin. A `Compiler`-module operation that reads or
    /// changes state the target program owns (type table, type info flags, global data) sets
    /// `twin_declined` and traps, so the run is repeated on the target compiler.
    pub in_host_twin: bool,
    pub twin_declined: bool,
    /// Declaration of each struct whose descriptor exists: its file and the offset in it, which
    /// `compiler_get_struct_location` makes a line and column of.
    pub struct_locations:
        crate::fxhash::HashMap<GlobalId, (std::sync::Arc<crate::source::SourceFile>, u32)>,
    /// Workspace registry for the `Compiler` module, when the embedder has one. Not an owner:
    /// the registry owns compilers (and an observer's kept ones) that point back here, so the
    /// embedder that created it holds the only strong handle.
    workspaces_ref: Option<crate::shared::WeakShared<crate::build::Workspaces>>,
    /// Where the files compile-time code opens are noted, when the build lists them (`-deps`).
    opened: Option<opened::OpenedFiles>,
    /// Bodies of the compiler's `Code` values, by `CodeId`.
    pub codes: Vec<std::sync::Arc<crate::ast::CodeBody>>,
    /// For the body of a `for` over a `for_expansion`, by `CodeId`: what the loop calls `it`.
    /// The expansion cannot see the renaming otherwise (`jaic_loop_variable`).
    pub loop_variables: HashMap<usize, crate::intern::Sym>,
    /// The files the compiler has loaded, for `jaic_loaded_source`. Set when a program
    /// declares that procedure.
    pub sources: Option<crate::source::SourceMap>,
    /// Codes made by compile-time code (`compiler_get_code`). The compiler adopts them lazily.
    pub made_codes: Vec<MadeCode>,
    /// Data globals made by `register_data_global` that the compiler has not yet bound to a global
    /// with `adopt_data_global`.
    pub pending_data_globals: Vec<PendingDataGlobal>,
    data_segment_tags: HashMap<GlobalId, u16>,
    /// Codes handed to `compiler_get_nodes`, newest last: the scopes a made code without
    /// its own scope falls back on for names its insertion site does not have.
    pub nodes_codes: Vec<usize>,
    /// Observable effects so far: output, foreign calls, workspace changes. A run that made
    /// any cannot be answered from an earlier one.
    pub effects: u64,
    /// Reads of what is outside the program and not a foreign call: the clock, the compiler's
    /// own state. A run that made any cannot be answered from an earlier one.
    pub ambient: u64,
    /// A compile-time run is going on.
    pub in_run: bool,
    /// The procedures the running program registered with `atexit`, first registered first.
    exit_hooks: Vec<FuncId>,
    /// Set with a trap when `compiler_get_nodes` waits for the compiler to export a code with
    /// resolved names and types.
    export_request: Option<usize>,
    /// How many times runs have waited for an export (`Run_Directive_Report.num_stalls`).
    pub export_waits: u64,
    /// The compiler's answer for the resumed call: the root record and node records, or
    /// `None` when it had none to give. Each call gets nodes of its own, which it may edit.
    pub code_export: Option<Option<(i64, Vec<i64>)>>,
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
    /// Set in the child process after compile-time code forks.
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
    /// Raised while a thread waits for the baton, and for good once the program has threads of
    /// its own. The running thread offers it at its next step (`tick`), so a program with one
    /// thread pays one load there.
    baton_wanted: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Threads of the running program when the host schedules them cooperatively.
    isched: Option<Box<threads_inline::InlineSched>>,
    /// More than one thread exists: `run` offers the baton to the others now and then.
    multi: bool,
    /// Set with `multi` where threads are cooperative: they switch between blocks, so blocks
    /// are watched.
    block_preempt: bool,
    /// `Interp::call`s (and C callbacks) running: the sandbox scheduler switches threads only
    /// in the outermost one, where every Rust frame of a thread is resumable.
    call_nesting: u32,
    /// While a thread suspends (`TrapKind::Suspended`): the op where the innermost `run_code`
    /// stopped, for `exec` to save.
    suspend_at: Option<usize>,
    /// The `depth` at which the host's stack was last empty of interpreted calls.
    host_floor: usize,
    /// The frames of the suspending thread saved so far, innermost first.
    captured: Vec<threads_inline::SuspFrame>,
    /// The fiber the next `fiber_switch` goes to instead of the one it names: it is waiting for
    /// the compiler's answer (`fibers.rs`).
    fiber_resume: Option<u64>,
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
    /// What a fiber panicked with, for that context to go on panicking with.
    #[cfg(all(
        any(unix, windows),
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    fiber_panic: Option<Box<dyn std::any::Any + Send>>,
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
        self.opened.clone_from(&workspaces.borrow().opened_files);
    }

    /// Cut the link to the workspace registry.
    pub fn unlink_workspaces(&mut self) {
        self.workspaces_ref = None;
        self.opened = None;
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
        // The stand-ins found so far were the old host's.
        self.foreign_flags.clear();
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
            state: Vec::new(),
            ranges: BTreeMap::new(),
            read_only,
            frames: Vec::new(),
            retired: Vec::new(),
            foreign_addrs: Vec::new(),
            libraries: HashMap::default(),
            #[cfg(not(target_arch = "wasm32"))]
            windows: windows_native::NativeWindows::default(),
            #[cfg(any(unix, windows))]
            foreign_host: foreign::HostState::default(),
            run_calls: portability::RunCalls::default(),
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
            described: None,
            foreign_flags: Vec::new(),
            foreign_targets: Vec::new(),
            unit_events: unit_events::UnitEvents::default(),
            foreign_plans: Vec::new(),
            libraries_loaded: 0,
            run_executable: None,
            run_arguments: Vec::new(),
            run_command_line: None,
            ct_type_table: (0, 0),
            type_table_made: false,
            pending_type_flags: Vec::new(),
            in_host_twin: false,
            twin_declined: false,
            struct_locations: crate::fxhash::HashMap::default(),
            workspaces_ref: None,
            opened: None,
            codes: Vec::new(),
            loop_variables: HashMap::default(),
            sources: None,
            made_codes: Vec::new(),
            pending_data_globals: Vec::new(),
            data_segment_tags: HashMap::default(),
            nodes_codes: Vec::new(),
            effects: 0,
            ambient: 0,
            in_run: false,
            exit_hooks: Vec::new(),
            export_request: None,
            export_waits: 0,
            code_export: None,
            missing_func: None,
            defer_missing_bodies: false,
            refused_files: Vec::new(),
            callable_request: None,
            specialize_request: None,
            specialized: None,
            inspected_callables: crate::fxhash::HashSet::default(),
            ready_callables: crate::fxhash::HashSet::default(),
            forked_child: false,
            trace_infos: Vec::new(),
            quiet: crate::stack_trace::QuietCache::default(),
            inline_bodies: inline::Bodies::default(),
            baton_wanted: std::sync::Arc::default(),
            native: platform::NativeState::default(),
            isched: None,
            multi: false,
            block_preempt: false,
            call_nesting: 0,
            suspend_at: None,
            host_floor: 0,
            captured: Vec::new(),
            fiber_resume: None,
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
            #[cfg(all(
                any(unix, windows),
                any(target_arch = "x86_64", target_arch = "aarch64")
            ))]
            fiber_panic: None,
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
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.windows = windows_native::NativeWindows::default();
        }
        self.frames = Vec::new();
        self.retired = Vec::new();
        self.globals = Vec::new();
        self.state = Vec::new();
        self.ranges = BTreeMap::new();

        if self.window.is_some() {
            self.read_only.clear();
        } else {
            self.read_only = read_only::ReadOnlyData::default();
        }

        self.ct_type_table = (0, 0);
        self.type_table_made = false;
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
