# Slang recipe draft: what is known and what is not

Nothing was built, generated or run with jacket or jaic. Release checked: v2026.24.2, the newest tag on 2026-12-24.

## The current format cannot ship it

`slang.toml` does not load today. Changes needed (none made):

1. `recipe/format.rs`, `Prebuilt`: add `runtime: Vec<String>` (files copied under their own names) and
   `license: Vec<String>` (files of the archive). The struct has `deny_unknown_fields`.
2. `recipe/prebuilt.rs`, `Prebuilt::check` and `install`: `static` must be optional (it is required now, and the
   project publishes none); copy `runtime` beside `lib<name>`, as a hard link or symlink where it is the `shared` file.
3. `{version}` (and `{tag}`) in `static`, `shared`, `import-library`, `runtime`. Only `url` has them now.
4. `recipe/build.rs`, `finish`: copy `prebuilt.license` from `@prebuilt/`. `source.license` only reads the source tree.
5. Why `runtime` is needed: the soname is `libslang-compiler.so.0.2026.24.2`, the Mach-O install name
   `@rpath/libslang-compiler.0.2026.24.2.dylib`, and the import library names `slang-compiler.dll`. A program
   that linked `libslang.so` would ask the loader for those names and not find them.
6. Windows, no static library: the linker looks for `<module>/libslang.lib` (jaic-native `linker.rs`), but the
   import library goes to `import/libslang.lib`. Install it as `lib<name>.lib` when there is no static one.
7. Windows, `jaic-native/src/link.rs`, `stage_import_dlls`: it copies only `<import library>.dll`. The program
   needs `slang-compiler.dll` and `slang-glslang.dll` beside it. The module needs a way to list them for the link.
8. Windows, `jaic run -interp` and compile time: Slang loads `slang-glslang.dll` with
   `LoadLibraryExW(..., LOAD_LIBRARY_SEARCH_DEFAULT_DIRS)` and then `LoadLibraryW`, which do not search the module's
   folder. The loader of compile-time code must add the folder or load the `runtime` DLLs first. Without it the
   test fails at `checkPassThroughSupport`.
9. `tools/bindings/recipe_tests.py`, `check_symbols` reads `next(module.glob("*.so"))`; with three `.so` files it
   must read `lib<name>.so`.
10. Docs: the `[build.prebuilt]` keys in `docs/tools/recipes.md`, plus format tests.

## How the compiler finds slang-glslang (read from source, not run)

`slang-glslang-compiler.cpp` loads it by name: `slang-glslang-2026.24.2` on Linux and macOS, `slang-glslang` on
Windows. Linux: `libslang-compiler.so` and `libslang-glslang-*.so` have `RUNPATH $ORIGIN/../lib:$ORIGIN`, and the
former has no other way there, so the two share a folder. macOS: both have `LC_RPATH @loader_path/../lib` and
`@loader_path`. Windows: the program's folder, System32, then `PATH`. A program can also call
`IGlobalSession_setDownstreamCompilerPath`. It is loaded only to optimize, link or validate SPIR-V, or for GLSL; at
`-O0` SPIR-V is produced without it.

## Libraries

| Archive (`slang-2026.24.2-…`) | Compiler | glslang | Needs |
| --- | --- | --- | --- |
| `linux-x86_64-glibc-2.27` | `lib/libslang-compiler.so.0.2026.24.2` (36.5 MB) | `lib/libslang-glslang-2026.24.2.so` (9.7 MB) | GLIBC 2.17 / 2.14, GLIBCXX 3.4.29 |
| `linux-x86_64` (not used) | 33.1 MB | 9.7 MB, plus slang-llvm 152 MB | GLIBC 2.34 |
| `linux-aarch64` | 31.3 MB | 9.3 MB | GLIBC 2.34, GLIBCXX 3.4.29 |
| `macos-aarch64` | `libslang-compiler.0.2026.24.2.dylib` (31.8 MB) | `.dylib` (7.8 MB), plus slang-llvm 107 MB | libSystem, libc++ |
| `macos-x86_64` | 34.1 MB | 8.5 MB | libSystem, libc++ |
| `windows-x86_64` | `bin/slang-compiler.dll` (27.5 MB), `lib/slang-compiler.lib` | `bin/slang-glslang.dll` (6.4 MB), plus slang-llvm 84 MB | system DLLs only |

Linux sonames: only the compiler has one. Every archive also holds `slang-glsl-module` (GLSL input only; left
out), `slang-rt`, `gfx` and the tools. There is no static library in any.

Checked from the files: every `SLANG_API` function of `slang.h` and `slang-deprecated.h` is exported by all five
compiler libraries, except the ones in `omit-functions` and `getDefaultValueBlob`, a non-virtual method that
`com-interfaces` leaves out. The two headers are the same in every archive, line endings aside.

## Not verified

- That the generator takes `slang.h`: vtables of every interface, overloaded methods (and their order on MSVC),
  name clashes after `flatten = ["slang"]` (the global and `slang::` typedefs), C++ default member initialisers and
  default arguments, the enumerators that `slang-image-format-defs.h` puts in an enum, and whether
  `includes = ["@prebuilt/include"]` hides anything `slang-deprecated.h` declares.
- The names the test assumes: `IGlobalSession_…` wrappers, `.SLANG_SPIRV` with `typed-enums`, the constant
  `SLANG_API_VERSION`, `IModule` converting to `IComponentType`.
- No `_UID` constants: Slang gives its identifiers by `SLANG_COM_INTERFACE`'s `getTypeGuid()`, not by a `uuid`
  attribute, so the generator writes none. The test needs none; `queryInterface` users would.
- That SPIR-V, reflection and the parameter counts in `tests/slang.jai` come out as written.
- macOS: that `dlopen` of the bare glslang name from inside the compiler uses its `LC_RPATH`; code signatures of
  the copied dylibs (the archives carry them as xattrs, which unpacking may drop for the tools); minimum macOS
  version was not read.
- That the build for glibc 2.27 has every feature of the default x86_64 one.
- Licences: `third-party-row.md` follows the archives' `third-party-notices`. SPIRV-Headers, or other code with no
  notice file there, may also be inside. `tools/ci/recipe_licences.py` cannot read a published library.
- `versions` lists one version. Older ones need their own hashes and possibly their own `omit-functions`.

## To decide

- A release ships each recipe's default version built, so this adds about 34 to 46 MB of libraries per platform
  (more if the compiler's two names are two files).
- linux-x64 uses the glibc 2.27 archive for its lower glibc and because it has no slang-llvm. linux-arm64 has no
  such archive.
- windows-arm64 has an archive too (30 MB zip); it is not in the recipe because it was not asked for.
