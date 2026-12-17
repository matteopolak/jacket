# Changing Toolchain discovery and `jacket toolchain`

Notes for changing the code behind [Toolchain discovery and `jacket toolchain`](../../../targets/toolchain-discovery.md).

- Lookup and notes: `crates/jaic-toolchain/src/` (`lookup.rs` finds programs, `linker.rs` linkers and sysroots, `builtins.rs` builtins, `apple.rs` the selected Xcode's `ld`, SDK, runtime and `libclang.dylib`, `msvc.rs` a Clang outside `PATH` and the `link.exe` check, `native_libs.rs` the built third-party library folders, `package.rs` the notes, `pins.rs` the pins). Visual Studio, Windows SDK and `LIB` discovery is in `jaic::c_runtime::discover` on the `find-msvc-tools` crate, because the interpreter needs `LIB` too ([crate layout](../../compiler/architecture.md#crates)). It reads the machine through the `Host` trait, so tests build a `FakeHost` instead of needing real tools.
- Pins: `crates/jaic-toolchain/data/sysroots.txt` and `compiler-rt.txt` are generated. Rewrite them with `PYTHONPATH=tools python3 tools/embedded/pin_sysroots.py` or `pin_compiler_rt.py`; `--check` fails when they are stale.
- Status lines: `crates/jaic/src/progress.rs`; callers in `crates/jaic-native/src/`.
- `add`, `list`, `remove`: `crates/jacket/src/toolchain/`.
- Link-setting translation: `crates/jaic-native/src/link_options.rs`.
- Tests that need a tool call `test_support::toolchain::buildable(triple)` (`buildable_with_builtins` when the program needs the compiler builtins): it skips with the note when the tool is missing, and fails under `CI`.
