# Compile-time debugging

Design for stopping at a breakpoint inside a `#run`, a build metaprogram or any other code the compiler runs while it compiles, stepping through it and looking at its variables. Nothing here exists yet. Debugging the *program* works today through CodeLLDB (`editors/vscode/src/debug.ts`); this is the other half, where the code under debug is run by the interpreter (`crates/jaic/src/interp`) and no native debugger can see it.

## What the user gets

- A breakpoint on a line of a `#run`, a `build.jai`, a macro or a procedure those call stops the compile. The compiler simply waits.
- Step over, step in, step out and continue. The call stack, locals and parameters show with their Jai types.
- A stop on a trap (failed `assert`, bounds check, use after free, `BudgetExhausted`) instead of a diagnostic, with the stack still intact.
- One session covers everything one `jaic` process runs: the main compile, every workspace a metaprogram creates and, in a cross build, the host twin ([host execution](compile-time-host-execution.md)).
- The protocol is the Debug Adapter Protocol, so VS Code uses it first and Zed or any DAP client can follow without new work in the compiler.

Out of scope: debugging the compiled program (CodeLLDB does that), data breakpoints, editing variables, calling procedures from the debug console, reverse execution, and debugging in the browser playground.

## What the interpreter has today

- `Inst::Loc { file, line, col, scope }` markers in the IR. `code::build` folds them away: it keeps them in a side table (`Code::locs`) and each op only knows its location through `loc_at`. There is no per-statement hook, only `enter_block`, which runs when `watches_blocks()` is true (threads, `-profile`, `-coverage`, note watches).
- `Interp::calls: Vec<(FuncId, loc)>` and `Interp::loc`, kept for crash notes ([stack traces](stack-traces.md) is the program-visible chain, a different thing).
- `FuncDebug` and `DebugVar` (name, type, line, scope, slot address) plus `Program::debug_types`, the same facts the DWARF writer uses.
- `promote.rs` moves scalar locals into registers, so many variables have no memory address in normal code.
- One baton: only one interpreted thread runs at a time, and a thread in a native call may let others take it ([threads](interpreter.md#threads)).
- Each workspace a metaprogram creates has its own `Interp`, driven synchronously from `build::drive::step` while the metaprogram's interpreter waits inside a `compiler_*` call.

## The debug form of code

Debugging runs the same code a normal compile runs, plus statement markers. Code that behaves one way under the debugger and another way without it would hide exactly the bugs a user is chasing, so the debugger never turns an optimization off.

- `code::build` emits one `Op::Line { file, line, col }` for each `Inst::Loc` that starts a statement, and nothing else changes. `Line` reads and writes no register and no memory, so every other op, its operands and its order are the same as in the normal form. It fits in the 16-byte `Op`.
- A `Line` is a barrier only to fusions that would join ops from two statements. Fused compare-and-branch never crosses a statement today; a test pins that the two forms run the same ops apart from `Line`.
- **Promoted locals.** `promote.rs` moves a local whose address is never taken into registers, one per `(offset, size)` piece, and forwards temporaries into them. The variable's register still holds its current value at every statement boundary, because forwarding only renames temporaries, never the variable's own register. A parameter stored once at entry becomes the parameter's register. So promotion records, per function, which register holds each piece of each promoted slot (`Code::homes`), and inspection reads the register instead of the frame slot. `homes` is built in both forms, since it costs one small vector per function, and a test checks that every `DebugVar` resolves to a slot or a register at every `Line`.
- The code cache key includes the form, so a process never mixes them.

`Op::Line` does three things, in this order: poll the pause flag (an atomic the DAP thread sets), match the step mode (`next` stops when the frame depth is at or below the starting depth and the line changed), and look the `(file, line)` pair up in the breakpoint table. Only the debug form pays any of this.

## Breakpoints

- A breakpoint names a source file and line. The table maps a canonical path and line to every `Line` op with that line, in every procedure instance. A polymorphic procedure or a macro used in ten places has ten ops, and one breakpoint stops in each.
- Procedures are built on first call, so a breakpoint in code that has not run is **unverified** until its procedure is built. The adapter then sends a `breakpoint` event that marks it verified, or moved to the next line that has a statement.
- Files are matched by canonical path ([file identity](file-identity.md)). The host twin loads its own copy of each file with another `FileId`, so the table keys on the path, not the id.
- `setBreakpoints` can arrive while the program runs. The table sits behind a lock that `Op::Line` takes only when the pause flag says the table changed.
- Conditions are variable paths and comparisons (`i == 3`, `name.count > 0`), evaluated by the same reader as watch expressions (see variables). Hit counts and log points use the same hook.
- Exception breakpoints: *all traps* (default on) and *compile errors* (stop where the program calls `compiler_report`/`compiler_report_error`, off by default).

## Stepping and the stack

- **Frames.** `calls` already holds the procedure and the call site of each active frame. A frame's base address is not stored; the debugger recomputes it by walking `calls` and adding each frame's `size`, `node_size` and register bytes. If measuring shows that is fragile (native callbacks, fibers), the debug form stores the base in the existing tuple, which costs one word per call only there.
- **Source mapping.** A frame's location is the last `Line` it passed; a caller's is the call site from `calls`. Procedures with no `FuncDebug` (generated thunks, `#no_debug`) are hidden frames, like the ones crash notes already hide. `inline` procedures have no frame, as in stack traces, and step as part of the caller.
- **Step over / in / out** are depth and line comparisons at the next `Op::Line`, nothing else. Step in on a call that enters a foreign procedure or a `compiler_*` operation acts as step over: there is no source to show.
- **Traps.** `Res::Err(Trap)` already carries its location. In debug mode the run loop reports the trap to the session before unwinding, and the session may pause there with the frames still on the stack. `continue` then lets the trap proceed to the normal diagnostic.
- Stops and `Line` ops are not charged to the step budget (`execution budget exhausted`), and the optional wall-clock deadline (`SandboxHost::stop_after`) is paused during a stop. The budget itself stays at its normal value, so a runaway loop under the debugger still ends by itself; `-run_budget` changes it as usual.

## Variables and inspection

- A frame's variables are its `DebugVar`s whose scope contains the current location, shadowed names resolved by innermost scope. Parameters come first.
- A value is read from `frame_base + slot_offset` through the interpreter's checked reads (`check_live`), never raw host pointers. A read that would trap shows `<unreadable>` and does not stop the program.
- Display follows the type in `Program::debug_types`, using the same rules as the lldb/gdb formatters in `editors/debugger/jai_values.py`: `string` as text, arrays and views as elements, `Any` as `(type) value`, enums by name and `enum_flags` as `A | B`, pointers as addresses with the pointee expandable, `Table` as entries. These rules move into one Rust module (`interp/inspect.rs`) with a table-driven test per type shape; the Python formatters keep their own tests ([debugger visualizers](../tools/debugger-visualizers.md)).
- Children are lazy: a `variablesReference` is a cheap handle (frame, slot, type, offset) valid until the next resume, and big arrays page by `start`/`count`.
- `evaluate` takes a path only: names, `.field`, `[index]`, `*p`, literals and `==`/`<`/`&&`. It never calls code, so hovering in the editor cannot change the compile.
- Values in the address window (wasm32 targets) go through `program_addr`/`host_addr` as every other read does.

## Pausing the compiler

The compiler is already a single thread of control that is waiting for the interpreter, so a stop is a wait, not a freeze.

- The DAP server runs on its own thread. The interpreter thread, at a stop point, sends `stopped` and then serves requests from a channel (`stackTrace`, `scopes`, `variables`, `evaluate`) until it gets `continue` or a step. The server never touches `Interp`; the interpreter hands it plain data.
- A `pause` request sets the atomic; the next `Op::Line` honors it. A thread inside a native call reaches the next `Op::Line` when the call returns, so pause during a long `sleep` or a build subprocess waits for it. The adapter says "waiting for native code" instead of pretending.
- `disconnect` and `terminate` abort the compile with a normal error, `compile stopped by the debugger`, so the process exits through its usual path and `jacket` reports a failed build.

### Several interpreters and compiler threads

- **Stop is all-stop.** There is one baton, so the thread that stops holds it, and no other compile-time thread runs until resume. DAP `threads` lists one entry per scheduler slot (`thread_sync.rs` handles) and per suspended fiber, named by procedure, and each has its saved `ExecState` to build a stack from. A breakpoint hit in another thread takes the baton at that thread's next block and stops there.
- **Stepping locks the scheduler** by default: while one thread steps, preemption (`self.multi` and `inline_preempt`) does not hand the baton away, so a step ends where the user expects. If the stepped thread blocks on a mutex or condition, the step ends in whichever thread runs next, and the stop says so. A launch setting turns the locking off.
- **Nested interpreters** register with the session in the order they run. The stack the editor sees is their frames end to end, with a dimmed `[compiler]` frame between each pair (`compiler_wait_for_message` in the metaprogram, then `workspace 2: running #run at app.jai:14`). Only the innermost interpreter is stopped; the outer ones are in a `compiler_*` call and are not at a statement, which is why step over works from inside a nested run: it finishes the nested interpreter's frames and stops at the next `Line` of the outer one.
- **Sema is single-threaded** today ([parallel type checking](parallel-sema.md)), so no two interpreters run at once. If bodies are ever checked on several threads, a stop must take the compiler lock first and every worker waits at its next poll; the session already records interpreters by id, not by thread, for that reason.

## How it fits with the rest of the compiler

- **Workspaces and message loops.** A breakpoint in a loop that reads `compiler_wait_for_message` stops mid-loop with the message in scope. Stepping over `compiler_wait_for_message` runs the compiler until it produces the next message. A `#run` that is stopped inside a workspace being compiled leaves that workspace in its `Stage` unchanged; resume continues the same `step`.
- **`#run` repeats.** A `#run` inside a procedure runs once per instance, and a cross build may run the same constant twice (twin and target). Each run stops where it hits, and the thread name in the editor says which workspace and instance. 
- **`#insert` and `Code` values.** Generated text has no file. The adapter shows it as a virtual source (`sourceReference`) filled from the same data `jai.showExpansion` uses, and a breakpoint can be set in it only once it has been produced. Whether an `Inst::Loc` inside inserted text names the insertion site or the generated text is an open question (below).
- **The module cache** ([module cache](module-cache.md)) skips re-running a module whose result it already has, so a breakpoint in that module's `#run` would never fire. A debug session therefore reads no cached result that would skip compile-time execution: every `#run`, metaprogram and build script runs, as on a first build. It may still write the cache. The editor shows this as a full rebuild.
- **`#insert` text.** Generated text gets a source of its own, as `jai.showExpansion` already shows it. Lowering gives each `Inst::Loc` inside inserted text that source, and the frame above it shows the insertion site (`[inserted at app.jai:14]`). Step 1 checks what lowering records today and adds the expansion id if it is missing.
- **The language server** keeps running the same code in `SandboxHost` under budgets and is never a debuggee. `jailsp` does not link the debug form, a debug session is a separate `jaic` process, and an untrusted workspace gets no session at all (the extension already refuses to debug there). Two consequences: values the sandbox fakes (files, clock, no native calls) differ from the debug session's, and a breakpoint does not fire in editor checks.
- **Cross builds.** Plain `#run` runs in the twin, so its frames carry host layouts. Variables read through the twin's types; a value shown for a type that differs between host and target is the host's.

## Starting a session

```sh
jaic main.jai -debug_compile_time              # listen on 127.0.0.1, wait for a client
jaic main.jai -debug_compile_time=stdio        # speak DAP on stdin/stdout
jaic main.jai -debug_compile_time=5678         # listen on a fixed port
jacket build --debug-meta                      # the same for the project's build script
```

- **Listen mode** binds loopback only, accepts one client and prints one stable line on stderr, `jaic: debugger listening on 127.0.0.1:PORT`. Nothing runs until the client sends `configurationDone`, so early breakpoints are not missed. `JAIC_DEBUG_ADDRESS_FILE` makes it also write the address to a file, the way `JAIC_REPORT_EXE` reports the executable; the extension uses that instead of scraping stderr.
- **Stdio mode** is for editors that start the adapter themselves. The compiler's own output moves to DAP `output` events so the protocol stream stays clean.
- `jacket build --debug-meta` passes the flag to the `jaic` it starts, in listen mode, and also prints the line itself. `jaic` options with a compile-time debug flag always run the native host, never the sandbox.
- **VS Code.** A second debug type, `jai-compile-time`, next to the existing `jai`. Its `launch` resolves like `JaiDebugProvider`: the file or build script, `jaic` or `jacket build`, the workspace trust check, the extra arguments from `run.arguments`. Instead of a CodeLLDB configuration it returns a `DebugAdapterExecutable` (stdio) or a `DebugAdapterServer` (listen, after reading the address file). `attach` connects to a running one. The Run and Debug lenses gain "Debug build script" on a `build.jai`. CodeLLDB is not needed for this type.
- **Zed and others.** The same two modes; a DAP client config is a command, so `jaic <file> -debug_compile_time=stdio` is the whole integration.
- **Long-running processes.** A `jacket watch` process (and later the module cache's resident compiler) can host a session that outlives one build: the client attaches once, breakpoints persist, and each rebuild that runs compile-time code stops at them. This comes after the one-shot session works and uses the same protocol.
- A launch can chain a compile-time session and then a CodeLLDB one for the built program (VS Code compound configurations); no feature is needed in the compiler.

## Cost when not debugging

- Without the flag, `Interp::debug` is `None`, the code form has no `Line` ops, `Op` stays 16 bytes, and no per-call or per-statement work is added. `enter_block` already tests one combined `watches_blocks()`; the debugger joins that test, so the hot path gains nothing.
- The DAP server, socket code and inspection live in a new crate, `jaic-debug`, behind a small trait in `jaic` (`DebugHooks`: `at_line`, `on_trap`, `on_register`). The wasm build gets no implementation and no sockets.
- Gates: a test that builds a procedure in normal form and asserts it has no `Line` ops and the same op count as before; the existing `fib` and `-profile` benchmarks in the perf gate ([perf gate](../tools/perf-gate.md)) run unchanged and must not move.

## Steps

Each step ships by itself, passes CI, and the later ones need the earlier ones.

1. **Protocol shell.** New crate `jaic-debug`: DAP framing and `initialize`, `launch`, `configurationDone`, `threads`, `disconnect`, `output`. `jaic -debug_compile_time[=stdio|PORT]`, the address file, and a client that runs a compile with no stops. Tests: a scripted DAP client against a fake backend for framing and ordering; a `jaic-cli` test that compiles a file with a `#run` under `=stdio` and checks the output events and the exit code.
2. **Debug code form and breakpoints.** `Op::Line`, the debug `build`, the breakpoint table, verified/unverified events, continue, `stopped` with one frame and its location. Tests: unit tests in `interp` that assert the normal form has no `Line` ops and the debug form has one per statement; a scripted session that stops at line N of a `#run` and continues; hit counts and conditions with a fixed-value condition; the perf gate unchanged.
3. **Stepping, stacks and traps.** Depth/line stepping, `stackTrace` from `calls`, hidden and inline frames, stops on traps, budget and clock paused while stopped. Tests: a golden stack and step sequence over nested calls, recursion and a `defer`; every trap kind from `trap.rs` produces `stopped reason=exception` with the right message; a stopped session does not trigger `BudgetExhausted`.
4. **Variables and evaluate.** `interp/inspect.rs`, scopes and `variables` with lazy children and paging, path-only `evaluate`, watches. Tests: one case per type shape (ints, floats, strings, arrays, views, structs, unions, enums, flags, pointers, `Any`, `Table`, `Type`), unreadable pointers, shadowed names, and a shared fixture checked against the existing lldb formatter's expected text.
5. **Compiler and workspaces.** Registration of nested interpreters, `[compiler]` frames, stepping over `compiler_wait_for_message`, metaprogram message loops, `-debug_compile_time` on a project built by `jacket`, cross-build twin runs, per-instance breakpoints, `#insert` virtual sources. Tests: a metaprogram that creates a workspace and breaks in a message handler and in the child's `#run`; a cross-build `#run` stopped in the twin; a breakpoint in a polymorphic procedure hit once per instance; an `#insert` stop that shows the generated text.
6. **Threads and fibers.** Slots and fibers as DAP threads, all-stop, scheduler locking while stepping, the "waiting for native code" pause. Tests: a compile-time program with two `Thread`s that hits a breakpoint in the second while the first holds a mutex; a fiber switch stepped through; a pause during a native call.
7. **Editor integration.** `jacket build --debug-meta`, the `jai-compile-time` debug type, resolve provider, lens, docs for VS Code and for other DAP clients. Tests: unit tests of the provider's pure parts like `debugBuild.ts` (arguments, address-file handling) in the extension's test suite; an integration test that runs `jacket build --debug-meta` against a client; a smoke test of the VS Code launch in the extension's existing test harness.
8. **Sessions across rebuilds.** `jacket watch --debug-meta`: the session stays attached, and breakpoints are kept and re-verified after each rebuild. Tests: two rebuilds with an edit between them stop at the moved breakpoint both times.
9. **Hardening.** Disconnect and kill behavior, client crash while stopped, many breakpoints in a hot loop (the lock path), loopback-only binding, documentation under `docs/tools`. Tests: a killed client leaves the compile exiting with the stop error; a stress run with a conditional breakpoint inside a 10M-step loop within a stated slowdown.

## Open questions

- **Statement granularity.** `Loc` marks lines; a one-line `for` or a long expression on one line steps as a unit. Is column-level stepping worth the extra `Line` ops?
- **Frame bases.** Recomputing them from `calls` versus storing them. Decide with a measurement in step 3.
- **Stalls mid-step.** A `#run,stallable` metaprogram suspends and resumes on its own; confirm that a stall mid-step ends the step without losing the stop.
- **Where inspection lives.** One Rust formatter shared by the DAP and, later, `jailsp` hover on `#run` results, or kept separate from the language server's value printer.
- **Security.** Loopback and one client is enough for a developer machine, but a shared host can let another user connect. A one-time token in the announce line is cheap; decide before step 7.
