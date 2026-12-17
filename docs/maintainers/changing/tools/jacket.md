# Changing jacket

Notes for changing the code behind [jacket](../../../tools/jacket.md).

- **Source:** `crates/jacket` is the dispatcher. `crates/jacket-config` holds the schema, lookup and entry inference.
- **Targets:** `jacket` embeds the board modules listed in `BOARD_SOURCES` (`crates/jacket/src/target.rs`) and reads their constants. A test keeps the list in step with `stdlib/Extensions/Embedded/Boards`.
- **Diagnostics:** `jacket explain` reads the catalog in `crates/jaic-syntax/src/diagnostics/catalog.rs`.
- **Status lines:** every line is built by `jaic::progress::view::Look` (`crates/jaic/src/progress/view.rs`), so jaic's and jacket's match. jacket's commands open a `status::Run` (`crates/jacket/src/status.rs`): `Run::begin` prints the header, `row` and `line` print rows, `live` draws the live line, and `ok` or `failed` prints the verdict. `status::error` and `status::warning` print `error:` and `warning:` lines; do not print those by hand. `jacket dep` still prints plain text.
- **Toolchain row:** `crates/jacket/src/toolchain/line.rs` passes `JACKET_TOOLCHAIN` to jaic when its version differs from jacket's; jaic prints the row.
- **Colour:** the rule is `jaic::render::color_with`.
- **Upgrade:** `asset_name` in `upgrade/mod.rs` maps platform to archive. A test reads `tests/installers/vectors.json`, so add a platform there first. `managed.rs` detects package managers, `swap.rs` does the swap, and `net.rs` is the `Source` trait the tests fake.
- **A jaic-flag-backed setting:** add the field to `Experimental` in `crates/jacket-config/src/schema.rs`, forward it in `defaults` in `crates/jacket/src/compile.rs`, add a test case there, and rerun `editors/vscode/scripts/build.ts` for the schema.
- **A new section:** add a typed struct in `schema.rs`, with no catch-all map. `parse` rejects unknown keys and `known_keys` feeds the did-you-mean, which a test keeps in step. Read the section from `Loaded`. A tool that validates its own values passes a `Check` to `load_checked`.
- **Entry inference:** `jacket_config::first_entry` and `INFERRED_ENTRIES`. `jaic-cli` and `jailsp` share them, so keep one order.
- **`[format]`:** `FORMAT_SETTINGS` in `schema.rs` is the authority. `jacket fmt` only starts `jaifmt`, which reads the settings itself. `jaifmt` and the browser use the Jai TOML reader in `stdlib/Extensions/Jai_Format`, and `jai_format_sync.rs` fails when the two drift. To add a key, edit the table, `Format` in `schema.rs`, then `Format_Config`, `apply_key` and `FORMAT_KEYS` in `Jai_Format`.
- `crates/jaic` never reads `jacket.toml`. It takes settings as flags from `jacket`, including `-package_import_dir` for each dependency's own `import-path`.
- **Dependencies:** `crates/jacket/src/dep/` holds the commands (see [dependencies](../../../tools/dependencies.md)). `jacket_config::packages` reads what dependencies add to the module search. `jacket`, `jailint` and the compiler tests share it.
- **Crates:** `jacket` depends on `serde`, `toml`, `toml_edit`, `clap` and `serde_json`.
