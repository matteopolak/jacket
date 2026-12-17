# Environment variables (the registry)

Every environment variable the Rust tools read is declared once, in `jacket_config::env` (`crates/jacket-config/src/env.rs`). Each entry has the name, the meaning, what happens when the variable is unset, and which programs read it. The [reference page](../reference/tools.md#environment-variables) is generated from that table.

The table lives in `jacket-config` because every tool already depends on it: `jaic`, `jailint`, `jailsp`, `jacket`, the test harnesses and the fuzz harness. `jacket` does not depend on `jaic`.

## Rules for variables

- A variable that is set must name something that works. A missing folder (`JAIC_STDLIB`, `JAIC_NATIVE_LIBS`, `LLVM_PREFIX`, `SDKROOT`) or a value that does not parse (`MACOSX_DEPLOYMENT_TARGET`) is an error that names the variable and the fix. The reader never moves on to the next place in its search.
- Path-valued variables are resolved once, where they are read. `JACKET_OUTPUT_DIR` is the one relative path that is not taken from the working directory. A relative value is below the checkout the standard library is in. That holds for the `native-libs/` lookup, the test prerequisites and the `--coverage` report alike. `--coverage-out` is taken from the working directory.
- The registry covers what the Rust binaries and the installers (`install.sh`, `install.ps1`) read. Stdlib programs and CI scripts read their own variables (`JAI_IO_*`, `JACKET_PG_*`, ...) from Jai and shell code.
- Setting a variable (`std::env::set_var`) is not covered by the lint. It is `unsafe` in edition 2024, and each use already carries a safety comment.

## Reading a variable

A variable is a constant, read through methods that name the intent:

```rust
use jacket_config::env;

let dir = env::STDLIB.non_empty();          // set and not empty
let seed = env::SYM_SCRAMBLE.get();          // Option<String>
if env::DSYM.is_set() { .. }
```

- `get` and `os` return the value.
- `non_empty` treats `VAR=` as unset. PowerShell 7.5 passes an empty value for an unset one.
- `is_set` asks only whether the variable exists.
- `env::lookup(name)` is for code that is handed a name to look up, such as the `env` closure that the colour and status rules take so tests can supply their own. It panics on a name that is not declared.
- `env::for_program(name)` is for the one case where the name belongs to the program being compiled (`getenv` in compile-time code).

## Keeping the table complete

Two checks keep the table complete:

- Clippy's `disallowed-methods` (root `clippy.toml`) rejects `std::env::var`, `var_os`, `vars` and `vars_os` everywhere except `env.rs`, which carries the one `#![allow(clippy::disallowed_methods)]`. The two build scripts that read cargo's own variables (`crates/jaic-cli/build.rs`, `crates/jai-wasm/build.rs`) allow it too, because they cannot depend on the crate they build.
- A test in `env.rs` scans the Rust sources for quoted `"JAIC_*"`, `"JACKET_*"` and `"JAI_*"` names, such as a `Command::env("JAIC_STDLIB", ..)` in a test or a message. It fails on a name that is not declared, so a typo in a place that is not a read still fails.

Variables that are not ours (`PATH`, `NO_COLOR`, `CI`, ...) are declared too, in the *Standard variables* group, so the reference page shows everything the tools consult.

## Adding a variable

Add an entry to `vars!` in `env.rs`, then read the variable through its constant. The entry has:

- Its group: `Settings` for users, `Handoff` for one tool configuring another, `Testing` or `Standard`.
- Its readers.
- Its default.
- A one-sentence summary.

Regenerate the page:

```sh
PYTHONPATH=tools python3 tools/generators/generate_reference_docs.py
```

CI runs the generator with `--check` (`tools/generators/check_generated.py`), so a stale page fails. `crates/jacket-config/examples/env_reference.rs` renders the page. The registry needs only `jacket-config`, clippy for the lint and the generator script.

