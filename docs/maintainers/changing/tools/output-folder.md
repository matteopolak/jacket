# Changing Output folder

Notes for changing the code behind [Output folder](../../../tools/output-folder.md).

- **Source:** `crates/jacket-output` holds the layout, claims, limit and cleaning. `crates/jacket/src/output.rs` is how the commands use it.
- **A new kind of output**: pick its folder under `out/`, `cache/` or `keep/`, and claim it (`Session::claim`, or `Session::hold` for the whole command) before writing. Add a `Kind` only for a new eviction rule.
- **Build reuse**: `cache/build/<key>` survives between runs of the same configuration.
- **Tests**: `crates/jacket-output/src/folder/tests.rs` (claims, eviction order, concurrent writers, cleaning), `crates/jacket/src/output.rs` (folder, limit, profile, platform, key) and `crates/jacket/tests/output_folder.rs` (the commands end to end). The eviction tests set each entry's last use by hand and count files and bytes.

Dependencies: `rustix` (Unix only), to clear close-on-exec on the lock files for `jacket run`. Locking is `std::fs::File::lock`.
