# Per-CPU Linux POSIX bindings

`stdlib/internal/bindings/posix/<part>/declarations/linux.jai` is generated from the glibc and kernel headers of the pinned Debian sysroot, read for each Linux CPU (`x64`, `arm64`, `x86`, `arm`, `powerpc64`, `s390x`) with 64-bit `off_t` and `time_t`. What the CPUs share is written once and each difference is under an `#if` on the [`ARCHITECTURE`](../compiler/targets.md) constant, so a 32-bit target never sees a 64-bit layout. See [one file for several readings](../tools/native-bindings.md#one-file-for-several-readings).

## Known gaps on non-x64 Linux targets

The stdlib modules that pass on each CPU are listed in `tools/dev/<cpu>-roots.txt` and run in CI. Not covered:

- `i686`, `armv7`: the third-party native libraries (X11, mbedtls, freetype, lz4, stb), which have no 32-bit builds; the `Syscall` intrinsic, which is x86-64 only; musl.
- `powerpc64`: IBM double-double `long double`.
- Big-endian: the interpreter sandbox's hard-coded record layouts (`stat`, `dirent`) are little-endian.
