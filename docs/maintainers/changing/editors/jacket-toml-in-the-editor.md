# Changing `jacket.toml` in the editor

Notes for changing the code behind [`jacket.toml` in the editor](../../../editors/jacket-toml-in-the-editor.md).

- **Who checks what.** `jacket-config` owns the checks. `issues(text, dir, checks)` returns each problem with its byte span. `schema::{known_keys, tables, describe, describe_table}` describe the schema. The server adds no validation of its own.
- **A new key:** add it to the struct, to `known_keys` and to `docs.rs` in `jacket-config`. A test fails until it has a description. Path-valued keys are listed in `path_kind` in `manifest/lines.rs`.
- **A new check:** pass it in `jailint::config::CHECKS`. Name the offending key in backticks in its message so the problem lands on it.
- **How "newer" is decided:** `crates/jacket/src/dep/standing.rs`, which shares the release-age gate with `jacket dep update`.
- **Server files.**
  - `manifest.rs` answers the requests. `manifest/lines.rs` reads the text a line at a time, because a file being typed rarely parses.
  - `config.rs` loads the settings for the Jai side and returns `Broken` for a file with a problem. `Session::config_broken` is what `add_semantic_diagnostics` and `lint_config` ask.
  - `manifest/dependencies.rs` defines `DependencySource`. A request never waits: `lookup` answers from what it has and starts a fetch when it has nothing or the answer is ten minutes old. `manifest/live.rs` runs `jacket_dep::dep::standing::lookup` (git for the remote tags, the forges for release times, the release-time cache of `jacket dep`) on at most four background threads. When one finishes, the server sends `workspace/inlayHint/refresh`.

The server uses `jacket-config`, `jailint` (the lint check), and `jacket` as a library (`jacket_dep`: `dep`, `git`, `net`, `prerequisite`).
