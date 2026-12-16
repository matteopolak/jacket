# Compile-time limits and costs

How the language server and `jailint` bound the compile-time code of the program they check, and how any tool finds the compile-time code that is slow. Each top-level evaluation has its own step budget, compile-time execution shares a wall-clock deadline, and each evaluation's blocks and time are recorded.

```sh
jaic main.jai -profile_runs     # which #run costs the most
jaic main.jai -run_budget 0     # no limit
```

## Budgets and the time limit

- **Budget per evaluation.** `Interp::step_budget` counts steps: loop back-edges, calls and `switch` jumps, and one step per 1,024 bytes a call hands out, copies or fills. When it runs out the trap is `BudgetExhausted`, reported at the directive that started the evaluation with notes for the innermost frames. The next evaluation starts fresh.
- **Wall-clock limit (opt-in).** Off unless `JACKET_CHECK_TIME_LIMIT`, a flag or a setting sets seconds: checks run on workers and a newer edit interrupts them, so a fixed limit only made results depend on the machine's load. `SandboxHost::stop_after` starts a clock per compile. The interpreter checks it every 1024 steps; once it passes, every run traps with `Stopped` and shows as an unknown-result diagnostic. The type checker asks too (`Compiler::check_not_stopped`) before each body, statement, entity, file, scope, macro expansion, polymorphic instantiation and `#insert`ed string (whose lexing asks every `STOP_POLL_TOKENS` tokens, a counter decrement per token, with a long comment, string or here-string paying into the same counter per 64 bytes, checked once per 4 KiB, and whose parse asks every `STOP_POLL_STATEMENTS` statements), and every 64th expression (so a very wide literal or argument list is bounded), so time spent outside the interpreter is bounded the same way; tests make the answer deterministic with `SandboxHost::stop_after_polls`, which turns it to yes after a number of questions instead of a time; the work in progress fails with the same unknown-result "checking stopped". A check that finishes before its limit ends the clock (`SandboxHost::end_time_limit`), so a request answered from the retained compiler later (a hover evaluating a module alias the check left alone) is not stopped by the time that passed since; a check that did stop stays stopped.
- `ide::lint_compile::LintCompile` sets both for the language server and `jailint` from one `CheckLimits`. `jaic` has a budget of its own (default ten times the editor's).
- **The program itself is not bounded.** `jaic -interp` calls `Interp::end_compile_time_budget` before `main`, so the program runs as long as it takes. Before, it got whatever the last `#run` left, so a long test failed or passed depending on the compile-time code before it and on which tests shared its process. The browser host bounds its running program with `refill_budget` instead.
- **Cost records.** Each `call_thunk` pushes a `perf::RunStat` (span, steps, time) to `Compiler::meta::perf::runs`, also used by `PERFORMANCE_REPORT`.
- **`-profile_runs`** gives the interpreter an unlimited budget and prints the top-level evaluations of the program's own files by steps, share, time and location, then one line for the standard library.
- **Language server.** `Analysis::evaluation_costs` sums records by span. A code lens above each evaluation of at least `costLensSteps` shows e.g. `1.2M steps · 3 ms`; `jai.showCompileTimeCosts` lists all, costliest first. With `compileTime.limitNotices` the server sends `jai/compileTimeLimit` when a fresh compile hit a limit, and the VS Code extension shows a popup.


## Build metaprograms in the editor

The checker executes build metaprograms such as `#run,stallable build()` and follows their child workspaces. These runs can supply imports, generated sources, constants and type-check message handlers, so skipping a run because it creates a workspace would lose program facts. `LintCompile` supplies no output backend: child workspaces are checked without emitting or linking executables. Their compile-time code uses the same sandbox host and check deadline as the parent.

The wall-clock deadline is shared across the workspace tree and enforced when interpreted code polls it and between units of checking work. It cannot interrupt a single unit already running (one comment or string literal of many megabytes, say), so the deadline is not a hard bound on request latency. A notice at the outer build directive does not mean the linker took that time.

**Foreign calls need no watchdog.** The check's host (`SandboxHost`) has no native linking: it answers the libc calls it knows itself (`sleep` and `nanosleep` only advance a virtual clock, files are an overlay, process creation is refused) and traps every other foreign call as unavailable, so no `#run` reaches code that can block. What can wait is a compile-time service of a trusted workspace, which has a wait limit of its own. A watchdog that abandoned a real native call would leave the interpreter's memory and the C library in an unknown state, so a host that links natively (plain `jaic`) is bounded by its evaluation budget only. If the check ever gains a native host, run it in a helper process rather than abandoning a thread.

To investigate a slow check, reproduce it with `jailint --context first.jai first.jai --check-time-limit 20` and compare the checker path with the native-host build; `jaic -profile_runs` measures the build's own compile-time executions.

The sandbox answers POSIX `sysconf` queries using the checked program's ABI: macOS and Linux use different numbers for page size and processor counts. The sandbox reports one processor and the host page size used by its private anonymous mappings. On Unix hosts, private anonymous `mmap`/`mprotect`/`munmap` calls operate only on ranges owned by that sandbox; file-backed mappings, fixed mappings and executable protections are refused, and one host maps at most 1 GiB in total (`MAX_MAPPED_BYTES`); further `mmap` calls fail with `ENOMEM` until something is unmapped. Windows-target code gets `VirtualAlloc`, `VirtualProtect` and `VirtualFree` over real host pages (`interp/windows_memory.rs`, on `interp/host_pages.rs`): reserving at a chosen address, executable or guard protections and `MEM_DECOMMIT` are refused, and reservations have their own 1 GiB cap (`MAX_RESERVED_BYTES`). `GetSystemInfo` reports the host page size and one processor. Keep query numbers consistent with the `sysconf` constants of `stdlib/internal/bindings/posix/files`; a failed allocator page-size query can otherwise recurse through a program's allocating assertion handler until the check limit stops it.

## What a stopped or failed check shows

A check that hit the wall-clock limit shows one notice that results are partial, and no semantic errors for what the cut-short compile-time code could still have affected. When a build program fails, runs out of its step budget or is stopped, its own error is shown, and the programs it built are not checked for errors: names it would have generated are unknown, not missing. Syntax errors always show.

## Changing the limits

- An evaluation that goes through `call_thunk` needs nothing. Code that runs the interpreter another way must call `Interp::begin_evaluation`.
- A compiler running part of an evaluation (like `host_run.rs`) should `lend_budget` and `take_back_budget`.
- Private anonymous mapping support lives in `interp/sandbox/virtual_memory.rs`; keep ownership checks and host-page alignment when adding operations or platforms.
- Defaults are on `CheckLimits`; VS Code defaults are in `package.json` and `limitPopups.ts`.
- Don't add project-file settings: the limits protect whoever opens a project, so a project cannot set them.

## Settings

| Where | Setting | Default |
| --- | --- | --- |
| VS Code | `jacket.compileTime.evaluationBudget` | 100000000 steps; `0` for none |
| VS Code | `jacket.compileTime.checkTimeLimit` | none (`0`); a number of seconds opts in |
| VS Code | `jacket.compileTime.costLensSteps` | 1000000 |
| Neovim | `compile_time.evaluation_budget`, `check_time_limit`, `cost_lens_steps` | same |
| `jailint` | `--compile-time-budget <steps>`, `--check-time-limit <seconds>` | 100000000 steps; no time limit, so a lint run does not depend on the load (a flag or `JACKET_CHECK_TIME_LIMIT` sets one, per program) |
| environment | `JACKET_CHECK_TIME_LIMIT` | none; a number of seconds sets a limit |
| `jaic` | `-run_budget <steps>` | 1000000000; `0` for none |
| `jaic` | `-profile_runs` | off |

VS Code reads these from user settings only, not a workspace's `.vscode/settings.json`. `jailsp` reads them from `initializationOptions` and the `jai` section of `didChangeConfiguration`.

## Related code

`jaic::interp`, `jaic::sema::perf`, the language-server session and `jailint`'s driver.
