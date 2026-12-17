# Changing Compile-time limits and costs

Notes for changing the code behind [Compile-time limits and costs](../../../tools/compile-time-limits.md).

## Changing the limits

- An evaluation that goes through `call_thunk` needs nothing. Code that runs the interpreter another way must call `Interp::begin_evaluation`.
- A compiler running part of an evaluation (like `host_run.rs`) should `lend_budget` and `take_back_budget`.
- Private anonymous mapping support lives in `interp/sandbox/virtual_memory.rs`; keep ownership checks and host-page alignment when adding operations or platforms.
- Defaults are on `CheckLimits`; VS Code defaults are in `package.json` and `limitPopups.ts`.
- Don't add project-file settings: the limits protect whoever opens a project, so a project cannot set them.

## Related code

`jaic::interp`, `jaic::sema::perf`, the language-server session and `jailint`'s driver.
