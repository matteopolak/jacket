# Stdlib native layout

The platform-specific parts of `Socket`, `rpmalloc` and the shared C-library declarations are organised as follows under `stdlib/`.

## Where the platform code lives

- **Socket.** `Socket/module.jai` loads `internal/net/socket.jai`. That file `#load`s a generated ABI file per OS (`socket-abi-{macos,linux,android,windows}.jai`), the shared `socket-posix.jai` and `socket-cmsg.jai`, and per-OS `socket-fields-*.jai`.
- **rpmalloc.** `internal/bindings/rpmalloc-{heaps,sdk,callbacks}` have one `#if` block per (OS, CPU, profile). Library and symbol names must be string literals, so they cannot be computed. Unsupported combinations hit `#assert false`.
- **libc.** `internal/libc` declares `c_malloc`, `c_realloc`, `c_free`, `c_abort`, `c_exit`, `c_strerror` and `c_getenv` once. Declare a further C call there, not in the file that needs it.
- **Other shared files.** `internal/files/windows-text.jai` holds UTF-8 and UTF-16 conversions. `internal/numerics/ui_types.jai` serves `GetRect` and `GetRect_LeftHanded`.

## Changing it

- **Socket ABI.** Edit `docs/specs/stdlib/modules/socket.md` and rerun `PYTHONPATH=tools python3 tools/generators/generate_socket_abi.py` (`--check` verifies). Never hand-edit `socket-abi-*.jai`. The spec records the 64-bit Linux layout. The generator rewrites `size_t`-, `ssize_t`- and `long`-wide fields to the POSIX binding's per-CPU `size_t` and `ssize_t` (`LINUX_WORD_SIZED`), so the same file serves 32-bit CPUs. `Socket/tests/linux-layout.jai` checks the sizes.
- **rpmalloc profiles.** Edit `SUPPORTED` in `tools/native_bindings/rpmalloc_profiles.py` and regenerate. Options are module parameters (`ENABLE_ASSERTS`, `ENABLE_STATISTICS`, ...).
- **Native binding declarations** (`stdlib/*/declarations.jai`). Edit the module's spec in `docs/specs/stdlib/modules/` and run `python3 generate.py --formatter ../../target/jaifmt` in `tools/native_bindings/`. CI runs it with `--check`. Per-CPU layouts are separate `Variant N (OS, CPU):` fences with matching `[OS && CPU]` inventory lines.
- **Notes on a bodiless `#foreign` (or `#elsewhere`) spec entry.** Write them after the signature in the spec: `f :: (p: *void) #foreign lib @FreesArgument`.
  - `generate.py` splits trailing `@Name` notes off with `split_notes` and puts them back after the declaration's `;`, so `jailint` reads them from the generated `declarations.jai`.
  - A procedure the generator wraps gets the same notes after its closing brace instead. `jailint` does not read `@FreesArgument` or `@MaybeFreesArgument` there, so a wrapper's release must show in its body.
  - Notes written anywhere but the end of the entry are not moved.
- **How public modules expose internal code.** There are two ways:
  - **`#load` into their own scope.** This is the usual way.
  - **Re-export a private module with `using Declarations :: #import "internal/bindings/..."`.** `POSIX`, `Windows`, `Curl` and `Objective_C` do this, and `tools/native_bindings/config.py` lists them as `REEXPORTED`. The library's own code imports the private module directly, so a project that ships its own `POSIX` never reaches the library's internals through it.
