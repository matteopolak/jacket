# Stdlib native layout

The platform-specific parts of `Socket`, `rpmalloc` and the shared C-library declarations are organised as follows under `stdlib/`.

## Where the platform code lives

- **Socket.** `Socket/module.jai` loads `internal/net/socket.jai`. That file `#load`s a generated ABI file per OS (`socket-abi-{macos,linux,android,windows}.jai`), the shared `socket-posix.jai` and `socket-cmsg.jai`.
- **rpmalloc.** `internal/bindings/rpmalloc-{heaps,sdk,callbacks}` have one `#if` block per (OS, CPU, profile). Library and symbol names must be string literals, so they cannot be computed. Unsupported combinations hit `#assert false`.
- **libc.** `internal/libc` declares `c_malloc`, `c_realloc`, `c_free`, `c_abort`, `c_exit`, `c_strerror` and `c_getenv` once. Declare a further C call there, not in the file that needs it.
- **Other shared files.** `internal/files/windows-text.jai` holds UTF-8 and UTF-16 conversions. `internal/numerics/ui_types.jai` serves `GetRect` and `GetRect_LeftHanded`.
- **Import names.** Import internal code under a descriptive module name, such as `Windows_Api`, `Posix_Api` or `Event_Records`, never a letter or `Native`.

## Changing it

- **Socket ABI.** Edit `socket-abi-<os>.jai` in `stdlib/internal/net/` directly. The Linux file has the 64-bit layout, with `size_t`-, `ssize_t`- and `long`-wide fields declared as the POSIX binding's per-CPU `size_t` and `ssize_t`, so the same file serves 32-bit CPUs. A type whose members the POSIX binding declares the same is `P.name`, so a program that imports both modules sees one `sockaddr_in`; only the types with Socket's typed fields (`addrinfo`, the flag and protocol enums) are declared here. `Socket/tests/linux-layout.jai` checks the sizes.
- **rpmalloc profiles.** `SUPPORTED` in `tools/binding_providers/rpmalloc_profiles.py` lists the profiles the native builds produce; add a profile there and a matching `#if` block to each `internal/bindings/rpmalloc-*` file. Options are module parameters (`ENABLE_ASSERTS`, `ENABLE_STATISTICS`, ...).
- **C library bindings** (`stdlib/*/declarations.jai`). See [C library bindings](../tools/native-bindings.md).
- **How public modules expose internal code.** There are two ways:
  - **`#load` into their own scope.** This is the usual way.
  - **Re-export a private module with `using Declarations :: #import "internal/bindings/..."`.** `POSIX` (which re-exports each part of `internal/bindings/posix`), `Windows`, `Curl` and `Objective_C` do this, and `tools/binding_providers/config.py` lists them as `REEXPORTED`. The library's own code imports the private modules directly, so a project that ships its own `POSIX` never reaches the library's internals through it.
