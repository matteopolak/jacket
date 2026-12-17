# Changing Output folder

Notes for changing the code behind [Output folder](../../../tools/output-folder.md).

- **Source:** `crates/jacket-output` holds the layout, index, limit and cleaning. `crates/jacket/src/output.rs` is how the commands use it.
- **A new kind of output**: pick its folder under `out/`, `cache/` or `keep/`, and claim it (`Session::claim`, or `Session::hold` for the whole command) before writing. Add a `Kind` only for a new eviction rule.
- **A layout change**: bump `LAYOUT` in `crates/jacket-output/src/lib.rs`. Old folders are then refused with a message to clean them.
- **Build reuse**: `cache/build/<key>` survives between runs of the same configuration.
- **Tests**: `crates/jacket-output/src/index/tests.rs` (claims, crashes, eviction, deletion, cleaning), `crates/jacket/src/output.rs` (folder, limit, profile, platform, key) and `crates/jacket/tests/output_folder.rs` (the commands end to end).

Dependencies:

- `rusqlite` with `bundled`: SQLite compiled into jacket, so nothing is needed on the machine.
- `rustix` (Unix only): clearing close-on-exec on the lock file for `jacket run`.
- `std::fs::File::lock`: the holder locks.
