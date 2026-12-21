# Native build and linking

`jaic` compiles to object files with `jaic-llvm` and links them with the system `cc` on macOS and Linux, or a Windows toolchain ([Windows](../../targets/windows.md)). It adds the libraries named by `#library` and `#system_library` that foreign symbols actually use.

## Linking a program

`build` and `LlvmBackend` in `crates/jaic-cli/src/main.rs` pick the output path (`-output_path` plus `-exe`, else the metaprogram's `output_path`, else the source stem), apply `-O0..-O3` over the metaprogram's setting, and call `jaic_llvm::emit_objects` and `link`. A metaprogram can also ask for a shared or static library, an object file, or no output (`jaic::build::OutputType`).

`used_libraries` keeps libraries a foreign symbol references plus `link_always` ones. `library_args` turns each into linker inputs. On macOS and Linux:

- `libc`/`c`: nothing. libm: always `-lm` (without SSE4.1, LLVM turns float rounding into libm calls).
- Your own library (`#library "native/own"`): looked up beside the declaring file as `own.a`, `libown.a`, then `own.dylib`/`.so`, `libown.dylib`/`.so`. A static archive wins; a shared library adds `-Wl,-rpath,<dir>`.
- Apple framework: `-framework <name>`.
- Otherwise `lib<name>.a` in the native-libs directories, else `-l<name>`.

On a Mac, a plain executable link for the host skips the `cc` driver and runs the selected Xcode's `ld` itself (`crates/jaic-native/src/apple_ld.rs`, with the Xcode found by `crates/jaic-toolchain/src/apple.rs` in `xcode-select`'s order): `cc` is a shim that starts `clang`, which starts `ld` with the SDK, the platform versions (the running macOS and the SDK's `SDKSettings.json`), `-lSystem` and `libclang_rt.osx.a` filled in, and that is about 8 ms of a 50 ms hello world. The command is `cc`'s own, argument for argument: `SDKROOT` names the SDK and `MACOSX_DEPLOYMENT_TARGET` the minimum macOS, as they do for `cc`. `cc` links instead when `JAIC_LINKER` is set, for a shared library, a sanitized, coverage or cross build, and when the link has an argument other than `-o`, `-l`, `-L`, `-framework` and `-Wl,` (a driver option). There is no second attempt: when `ld` fails, its message is the error, and an Xcode that lacks `ld`, the SDK or `libclang_rt.osx.a` is an error that says how to select another.

An unoptimized (`-O0`) build on Linux links with lld when `ld.lld` is found (`faster_link::lld_arguments`): `cc` stays the driver, with `-fuse-ld=lld` (and `-B` for the folder of `ld.lld` when it is not on `PATH`). The link is a tenth to a third of what such a build does after the front end, and lld executes about half the instructions of `ld`: on x86-64 Linux, `examples/kvdb` takes 1,640 M instructions with `ld` and 1,581 M with lld, `examples/machine` 482.7 M and 469.1 M (the whole `jaic` process and the linker it starts). Without lld on the machine the system linker links, as it did, and nothing is said. Optimized builds, cross builds, sanitized builds, a linker named with `-linker` or `JAIC_LINKER`, and a link that passes `-fuse-ld=`, `--ld-path=` or `-B` (`-link_arg`) keep the linker they name or the system's.

`#library,no_dll` marks a library with no dynamic form, such as Windows' `uuid.lib`. It links like any other, but the interpreter never loads it: a `link_always` one is skipped while compiling, and a compile-time call into one is an error naming the library.

A missing library fails at link time with a hint (`link_failure`, `linker_not_run`). WebAssembly links with `wasm-ld` ([wasm target](../../targets/wasm-target.md)).

## Changing it

- Linker rules: `library_args` in `crates/jaic-llvm/src/lib.rs`. Keep its search order in step with the interpreter's library loading (`interp/native.rs`). Cross builds do not search host directories.
- Static libraries go through `jaic_llvm::archive`. Extra linker flags from a metaprogram arrive as `extra_args` to `link`.
- Test: `corpus_runs_natively_like_the_interpreter` in `crates/jaic-cli/tests/native.rs` builds every passing corpus case and compares exit code and stdout. Fixtures are in `tests/native/`.

## Environment variables and flags

- `JAIC_STDLIB`: stdlib directory.
- `JAIC_NATIVE_LIBS`: where third-party static archives are searched; default `native-libs/<os>-<arch>` (release) or `target/native-libs/<os>-<arch>` ([native libraries](../tools/native-libs.md)).
- `JAIC_LINKER`, `JAIC_AR`: override the linker or archiver.
- `DEVELOPER_DIR`, `SDKROOT`, `MACOSX_DEPLOYMENT_TARGET`: the Xcode, SDK and minimum macOS of the direct `ld`.
- Flags: [command line](../../reference/tools.md#compiling).

## Required tools

The system `cc` as linker driver (on a Mac, Xcode's `ld` directly), and the [LLVM backend](llvm-backend.md).
