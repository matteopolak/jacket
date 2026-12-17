# Per-CPU Linux POSIX bindings

`stdlib/internal/bindings/posix/<part>/declarations/linux.jai` has the x86-64 and arm64 Linux ABI, and a block for each CPU that differs. Every other Linux CPU (`i686`, `s390x`, `powerpc64`, `armv7`) takes the declarations that differ from that ABI from `stdlib/internal/bindings/vendor/linux-posix-<arch>.json`, read from its own glibc headers with 64-bit `off_t` and `time_t`. Each differing declaration is under `#if OS == .LINUX && ARCHITECTURE == .X86` (the [`ARCHITECTURE`](../compiler/targets.md) constant), and the 64-bit declaration it replaces has `&& ARCHITECTURE != .X`, so a 32-bit target never sees a 64-bit layout.

## Known gaps on non-x64 Linux targets

The stdlib modules that pass on each CPU are listed in `tools/dev/<cpu>-roots.txt` and run in CI. Not covered:

- `i686`, `armv7`: the third-party native libraries (X11, mbedtls, freetype, lz4, stb), which have no 32-bit builds; the `Syscall` intrinsic, which is x86-64 only; musl.
- `powerpc64`: IBM double-double `long double`.
- Big-endian: the interpreter sandbox's hard-coded record layouts (`stat`, `dirent`) are little-endian.
