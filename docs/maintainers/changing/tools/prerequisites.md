# Changing Prerequisites

Notes for changing the code behind [Prerequisites](../../../tools/prerequisites.md).

- Install advice lives in one table: `Need` in `crates/jaic-toolchain/src/package.rs`. Add a variant and a row for a new program.
- In `jacket`, `crates/jacket/src/prerequisite.rs` builds the error with `missing`, `require` (a program on `PATH`), `spawn_error` (a spawn that fails), `runner` and `writable_dir`. Check before the first side effect, not at the spawn.
- Tests are `crates/jacket/tests/prerequisites.rs` (a copy of `jacket` run with an empty `PATH`) and `crates/jaic-cli/tests/missing_prerequisites.rs`.
