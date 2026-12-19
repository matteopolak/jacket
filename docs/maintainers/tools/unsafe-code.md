# Unsafe code

The compiler is safe Rust except for a few modules. The workspace denies `unsafe_code` and `unsafe_op_in_unsafe_fn`, so new unsafe code compiles only inside a module that opts in with `#![allow(unsafe_code)]` (or, for one item, `#[allow(unsafe_code, reason = "...")]`). Every `unsafe` block carries a `// SAFETY:` comment saying why it holds. `jaic-cli`, `jailint` and `jacket-config` forbid unsafe code outright.

The unsafe code is of three kinds, and each is tested the way its kind allows.

## Program memory

The interpreter runs a program the way the CPU would: a program pointer is a host address, and loads, stores and copies go through it unchecked, so a wild pointer corrupts or faults as in the program's native build. The fault reaches the crash handler, which turns it into a trap.

Every such access goes through `jaic::program_memory`:

- `ProgramMemory` loads and stores scalars, reads and writes integers in either byte order, copies, fills, compares, and hands out aligned atomics. Making one is `unsafe`: the maker vouches for the addresses passed to it. The interpreter makes one in `Interp::new`; after that its methods are safe, and the rest of the interpreter has no `unsafe` for program memory.
- `Registers` is a frame's registers, 64-bit words on the interpreter stack.
- `HeapBlock` is a zeroed heap allocation the program may use as its memory.

The module calls no foreign code, so it runs under Miri (`tools/ci/run_miri.py`) and has a fuzz target, `program_memory`, which drives it with random operations over a buffer and compares each result with the same operation on a slice.

## Foreign code and the operating system

Signals and exception handlers, guard pages, threads, fibers, page mappings, `dlopen`, native calls and Win32. Miri cannot run any of it. Each module keeps the foreign calls as thin as it can and puts the logic beside them in safe code, which is tested on its own.

System calls go through maintained crates where one wraps them: `rustix` for page mappings, the page size, pipes and the terminal size on Unix, `windows-sys` for Win32 declarations, and `libloading` for opening the code generation library. Hand-written `extern` blocks remain where no crate fits: the C functions a program's own foreign calls reach (the `printf` family, `malloc`), raw `read` and `write` on addresses the kernel must check, `dlopen` and `dlsym` handed to programs, signal handlers that redirect a faulting thread, and stack switching.

| Module | What it calls |
| --- | --- |
| `jaic::interp::native` (and below) | `dlopen`/`LoadLibrary`, calls into C through trampolines, C callbacks, waits, `long double` helpers, Win32 |
| `jaic::interp::threads` (and below) | pthreads and Win32 threads |
| `jaic::interp::crash`, `guard` | signal and exception handlers, stack guard pages |
| `jaic::interp::probe` | whether pages are mapped (`mincore`, `VirtualQuery`) |
| `jaic::interp::host_pages` | reserving, committing and protecting pages |
| `jaic::interp::fibers`, `jaic::fiber` | switching stacks |
| `jaic::interp::host_insts` | machine instructions (`rdtsc`, `cpuid`, ...) as inline assembly |
| `jaic::interp::last_error`, `process`, `posix::native` | `errno` and `GetLastError`, `atexit` and `_exit`, the host libc |
| `jaic::memory_limit` | the counting global allocator and its `malloc` replacements |
| `jaic::priority` | lowering a thread's priority on Windows (`SetThreadPriority`) |
| `jaic-debug`: `stdio_windows` | pointing the standard handles at pipes for `-debug_compile_time=stdio` |
| `jaic-native`: `backend`, `malloc_zone` | opening the LLVM backend library, the macOS malloc zone |
| `jaic-backend` | the C entry points the backend library exports |
| `jai-language-server`: `large_alloc`, `windows_alloc` | the server's allocator hooks |
| `jai-wasm`: `play_exports`, `language_server`, `host_bridge` | WebAssembly exports and imports |
| `jaic-toolchain`: `quiet_crash` | clearing a child's crash reporter ports |

The memory limit is an example of the split: its accounting (`Budget`) and its report (`overrun_message`) are plain code with Miri tests, and only the write to standard error and the exit go through `sys`.

## The LLVM C API

inkwell covers most of LLVM safely. The calls it lacks (debug-info builders, module splitting, section names, command-line options, byte GEPs) live in `jaic-llvm`'s `llvm_c` module, the crate's only unsafe code. It calls foreign code, so Miri cannot run it; the backend's tests cover it.

## Smaller pieces

A few items outside those modules opt in one at a time, each with a reason:

- `jaic::interp::frames` and `threads_inline`: a procedure's compiled frame is borrowed past the borrow of the interpreter, which keeps every frame until it is dropped.
- `jaic::interp::window` and `read_only`: zeroing pages the window or reservation owns.
- `jaic::record_build`: a slice over memory the builder allocated and the program has not seen yet.
- `jaic::progress`: setting an environment variable before other threads start, asking the terminal for its width, and the `SIGINT` and `SIGTERM` handler that hands over relayed output before the process ends.
- `jaic::ide::rebase` and `jaic-syntax`'s `ast::relocate`: editing syntax-tree nodes in place through their shared pointers.
- `jaic-syntax`'s `intern` (the symbol table) and `source` (the file table): lock-free and interior-mutable tables. `source`'s small tests run under Miri; `intern`'s two tests and `source`'s randomised ones take longer than Miri's cut-off and are skipped.

## Adding unsafe code

Put it in the module of its kind, behind a safe function, with a `// SAFETY:` comment on each block. Its unit tests run under Miri by default: `tools/ci/run_miri.py` runs every library test of the crates in its `CRATES` list, except those its `SKIP` table names, each with the reason Miri cannot run it. A new safe wrapper over unsafe code also gets a fuzz target ([fuzzing](fuzzing.md)). Foreign code stays a thin wrapper, with its logic in safe code that tests can reach.
