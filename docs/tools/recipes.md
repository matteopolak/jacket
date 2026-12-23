# Library recipes

A recipe describes a C library as data: where its source is, what Bindings_Generator reads from it and how its C files are compiled. [`jacket dep`](dependencies.md#libraries-jacket-builds) uses it to fetch any version of the library, write its declarations and build it on your machine. A built module is a folder `Extensions/Bindings/<Name>` holding `module.jai`, `declarations.jai`, the static and shared libraries and the licenses. It is generated and built for one [target](#other-targets): this machine, or one it can read the headers of and compile for.

| System | Compiler | Libraries |
| --- | --- | --- |
| macOS | `cc`, `c++`, `ar` | `lib<name>.a`, `lib<name>.dylib` |
| Linux | `cc`, `c++`, `ar` | `lib<name>.a`, `lib<name>.so` |
| Windows | `cl.exe`, `lib.exe`, `link.exe` of the Visual Studio build tools | `lib<name>.lib`, `lib<name>.dll`, its import library `import/lib<name>.lib` |

A library that finds its configuration with checks of its own (SDL3) is built by CMake 3.18 or newer instead; on Windows the one the Visual Studio build tools install is used when there is none on `PATH`. Generating also needs [libclang](#libclang). A program links the static library; code that runs at compile time and `jacket run -interp` load the shared one. On Windows a library exports from its DLL only what its source marks, so the recipe defines the macro that turns the marks on (`LZ4_DLL_EXPORT=1`, `BUILD_LIBTYPE_SHARED`).

GLFW is built with CMake on Linux, with both its X11 and Wayland backends; a program picks one when it starts. Building it needs `pkg-config`, `wayland-scanner` and the development files of X11 and Wayland (on Debian and Ubuntu: `libwayland-dev`, `libxkbcommon-dev`, `libx11-dev`, `libxrandr-dev`, `libxinerama-dev`, `libxcursor-dev`, `libxi-dev` and `libxext-dev`). The module declares `glfw3native.h`'s window and display handles. It leaves out the three functions `glfw3.h` declares only beside the Vulkan headers, and the OpenGL context handles.

Building raylib on Linux also needs the X11 and OpenGL development files (on Debian and Ubuntu: `libx11-dev`, `libxrandr-dev`, `libxinerama-dev`, `libxcursor-dev`, `libxi-dev` and `libgl1-mesa-dev`).

SDL3 on Linux supports the window and audio systems whose development files are installed when it is built, and fails to build without X11 or Wayland; [SDL's list of packages](https://wiki.libsdl.org/SDL3/README-linux) covers each distribution. Install them before `jacket dep sync`; to add one later, delete `jacket/recipes/builds/sdl3` in the user cache folder and sync again. SDL2 is the same, with `sdl2` for the folder.

SDL3_image's module reads PNG and JPEG with the decoders in its source and WebP with libwebp, beside the formats SDL_image handles itself. AVIF, JPEG XL and TIFF need other libraries, which the recipe does not build, so loading them fails with an error. It uses the `SDL3` module's types.

SDL3_ttf's module draws text with the `freetype` recipe and shapes it with the `harfbuzz` recipe. Color emoji that a font stores as SVG are drawn by plutosvg, which the library includes.

HarfBuzz's module has `hb-ft.h`, which shapes text with a face that FreeType opened, so it is built with the `freetype` recipe. `Extensions/Bindings/HarfBuzz/Core`, which the standard library's `harfbuzz` module is, leaves `hb-ft.h` out and needs no FreeType.

SDL3_mixer's module decodes WAV, AIFF, VOC, AU, FLAC, MP3, Ogg Vorbis, Opus, WavPack, MIDI and MOD, S3M, XM and IT modules. MIDI needs TiMidity instrument files, which the library does not include. Game console formats need libgme, which is under the LGPL, so loading them fails.

Lua's module has the function-like macros of its C API as procedures. The recipe lists the few the generator cannot read, such as `lua_register` and `luaL_newlib`. `lua_getextraspace` takes the state as a `*u8`.

OpenXR's module binds the loader's API and the Vulkan structures of `openxr_platform.h`, whose types are the `Vulkan` module's. A program still finds a runtime, and a headset, when it runs.

RenderDoc's module is the types of its application API, with no library to build: a program loads `RENDERDOC_GetAPI` from the RenderDoc it runs under. The C++ helpers that build annotation values are left out.

Tracy's module is its C API with profiling on. A program that imports it listens on the network for a profiler and broadcasts that it is there; with `TRACY_ONLY_LOCALHOST=1` in its environment it listens on localhost only. TracyC.h's `TracyCZone` macros are not bound, so a zone's record is a global, which Tracy keeps a pointer to:

```jai
update_zone := ___tracy_source_location_data.{function = "update", file = "main.jai", line = 1};

update :: () {
    zone := ___tracy_emit_zone_begin(*update_zone, 1);
    defer ___tracy_emit_zone_end(zone);
}
```

KTX's module is all of libktx: reading, writing, Basis Universal and ASTC compression, and the OpenGL and Vulkan uploads. Its ETC software decoder is left out, because its licence is not open source, so an upload to a GPU without ETC fails. Memory the library returns, as `ktxTexture_WriteToMemory` does, is freed with the C library's `free`; on Windows with `HeapFree` on the process heap.

Basis Universal's module is the C API the project ships over its C++ encoder and transcoder: `bu_` compresses and `bt_` transcodes. Its addresses are `u64`, and the data it reads is in memory from `bu_alloc` or `bt_alloc`.

Stb's module is the stb libraries that no standard library module binds: rectangle packing, TrueType, Perlin noise, DXT compression, division, a C lexer, `#include` expansion, HexWave, a font of quads and herringbone Wang tiles. stb publishes no releases, so its versions are commits.

Sokol's module draws with OpenGL on Linux, Direct3D 11 on Windows and Metal on macOS, and plays audio through ALSA on Linux. Building it there needs the X11, OpenGL and ALSA development files (on Debian and Ubuntu: `libx11-dev`, `libxi-dev`, `libxcursor-dev`, `libgl1-mesa-dev` and `libasound2-dev`). The program calls `sapp_run` from its own `main`. sokol publishes no releases, so its versions are commits. Android, iOS and the web are not built.

Recast's module is the C++ API of Recast, which builds a navigation mesh from triangles, and of Detour, which finds paths on it. `dtQueryFilter.passFilter` and `getCost` are left out, because the library has no symbol for them.

## Other targets

Each target has its own declarations, read from that target's headers, and its own build. `jacket dep sync --target <target>` makes them; a later `jacket dep sync` keeps them up to date. `<target>` is a word `jacket build --target` takes (`ios`, `ios-simulator`, `android`, `web`, `web64`), a `[target.NAME]` of `jacket.toml` or an LLVM triple.

```sh
jacket dep sync --target aarch64-unknown-linux-gnu
jacket build --target aarch64-unknown-linux-gnu main.jai
```

A build never uses another target's declarations: without a build for its own target, the import is not found. The help under that error names the command when one can work, and says why when none can:

| Case | Help |
| --- | --- |
| jacket can build it | `jacket builds LZ4 for <target>: run jacket dep sync <file> --target <target>, then build again` |
| the same, for this machine | `jacket builds LZ4: run jacket dep sync <file>` |
| the recipe leaves the system out | `jacket cannot build Raylib for <target>: its recipe builds for macos, linux, windows only` |
| an Apple target, away from a Mac | `jacket can build Raylib for <target> only on a Mac, which has the Apple SDK` |
| an MSVC target, away from Windows | `jacket can build Raylib for <target> only on Windows, which has the Visual Studio build tools` |
| no recipe writes it | ``jacket has no recipe for `Tiny`, so no jacket command builds it`` |
| no shipped recipe writes it, and `JACKET_RECIPES` is set | ``if a recipe in JACKET_RECIPES writes `Tiny`, run `jacket dep sync <file> --target <target>` `` |

A few standard library modules link a C library that no recipe builds for them, as `SDL` links the system's SDL2. When a cross link does not find one, the linker's error is followed by ``jacket has no build of `SDL2` for <target>, and no jacket command builds the one this module links`` and how to supply it.

`jacket dep sync <file>` builds only what that program imports and needs no `jacket.toml`; `jaic <file>` reads what it built. Under `jacket build` in a project the command has no `<file>`.

```sh
jacket dep sync game.jai --target aarch64-unknown-linux-gnu
jaic game.jai -target aarch64-unknown-linux-gnu
```

| Target | Where it can be built | What it needs |
| --- | --- | --- |
| macOS, arm64 and x64 | a Mac; Metal on any system | the Xcode command line tools; nothing for Metal |
| iOS device and simulator | a Mac; Metal on any system | Xcode; nothing for Metal |
| Linux | any system | on the same CPU, the system's compiler; otherwise `jacket toolchain add <triple>` (C library only) or the distribution's cross packages, and a C compiler for the target |
| Windows, `-gnu` | any system | [MinGW-w64](../targets/toolchain-discovery.md) |
| Windows, `-msvc` | Windows | the Visual Studio build tools |
| Android | any system | the Android NDK, named by `ANDROID_NDK_HOME` |
| WebAssembly | any system | `clang` and `llvm-ar` from LLVM |

For another target only the static library is built: the shared one is for code that runs at compile time, which runs on this machine. A recipe's `systems` names what its library builds for (`macos`, `linux`, `windows`, `ios`, `android`, `wasm`; the first three when left out). Of the shipped recipes, lz4 and xxHash build for all of them, FreeType, HarfBuzz, the stb libraries and pl_mpeg for the first three and `wasm`, mimalloc for `macos` and `linux`, and Metal for `macos` and `ios`.

WebAssembly has no C or C++ library. A build for it reads the headers in `tools/native_libs/wasm/cxx`, which declare the functions jaic's runtime defines and a small part of the C++ library. In `[build.wasm]`, turn off what needs more with the project's own options, as HarfBuzz's recipe does with threads and files. When an option also removes functions from the headers, set it in `[bindings.wasm]` too. `setjmp` and `longjmp` work.

## libclang

The generator uses the libclang of this machine; jacket does not ship or download one. It must be of LLVM 21 or newer (Apple clang 21 or newer). It is:

| System | libclang | To install it |
| --- | --- | --- |
| macOS | the selected developer folder's (Xcode or the command line tools) | `xcode-select --install` |
| Linux | that of the install the `clang` on `PATH` belongs to | the distribution's `clang` and `libclang-dev`, or [apt.llvm.org](https://apt.llvm.org) where those are older |
| Windows | the LLVM installer's, in `Program Files\LLVM` | `winget install LLVM.LLVM` |

With the Nix package on Linux, which can't load a distribution's libclang, build the flake's and name it:

```sh
nix build github:matteopolak/jacket#libclang -o ~/.jacket-libclang
export JACKET_LIBCLANG_PREFIX=$HOME/.jacket-libclang
```

`LLVM_PREFIX` (or `LLVM_SYS_231_PREFIX`) names another LLVM install to use instead. On a Mac whose Xcode is too old, `brew install llvm` and set `LLVM_PREFIX="$(brew --prefix llvm)"`.

It is loaded when a header is first read, by the generator and by any program that calls `generate_bindings`, so `jaibindgen --help` and a program that generates nothing run without it. When there is none, or it is older, the program prints what it found and how to install one, and stops. A library at the version a release ships built needs none.

## The file

The recipes are in `tools/bindings/recipes/` and are compiled into jacket. This is lz4's:

```toml
description = "Fast block and frame compression"
module = "LZ4"
default = "1.11.1"

[source]
repository = "https://github.com/lz4/lz4"
tag = "v{version}"
url = "https://github.com/lz4/lz4/releases/download/{tag}/lz4-{version}.tar.gz"
root = "lz4-{version}"
license = ["lib/LICENSE"]

[versions]
"1.11.1" = "683fed08a844ad012196381e40badf80c0bbe4962959761416d41c9e67d77ec7"

[bindings]
headers = ["lib/lz4.h", "lib/lz4hc.h"]
library = "liblz4"

[build]
include = ["lib"]
units = ["lib/lz4.c", "lib/lz4hc.c", "lib/lz4frame.c", "lib/xxhash.c"]
```

An unknown key is an error.

| Table | Keys |
| --- | --- |
| top level | `description`; `module`, the `<Name>` of the import; `default`, the version jacket ships, one of `versions`; `systems`, what the library builds for |
| `source` | `repository`, the git repository whose tags are the releases; `tag` and `url` and `root` (the archive's folder), written with `{version}` (more than once when the tag repeats it) and, in the last two, `{tag}` and `{numbers}` (the version with the tag's `separator`); `scheme` (`semver`, `calendar` or `integer`); `separator`, what the tag writes between the version's numbers (curl's `_`); `license`, the files copied beside the library; `notices`, files whose comments that state a copyright, or else name an `SPDX-License-Identifier` (an XML file's `<copyright>`), are gathered into `THIRD-PARTY-NOTICES.txt`, with `folder/*.ext` for a folder; finding none at all fails the build; `patches`, [changes to the source](#patches); `kind` (`archive`, or `sdk` for headers installed on the machine, which cannot be built yet) |
| `versions` | the tested versions, each with the sha256 of its archive, or with [its own URL](#a-url-for-each-version) or [a list of files](#single-files) |
| `sources.<name>` | [another pinned archive](#more-than-one-source): `version`, `url`, `root`, `sha256` (or `files`) and `license`, and `notices` |
| `dependencies` | [the recipes the library is built with](#libraries-that-need-another), each with a range of versions |
| `bindings` | `headers`, `library` (the `#library` constant) and the generator's options, named as the fields of `Module` in `tools/bindings/generator/engine.jai` with `-` for `_`; `imports`, modules the declarations import; `helpers`, hand-written Jai files beside the recipe; `groups`, [declarations a program can leave out](#declarations-a-program-can-leave-out); `system-library` and `system-headers`, for [a library of the system](#a-library-of-the-system) |
| `build` | `units`, `include`, `defines` (which can write `{version}` and `{tag}`), `cflags`, `cxxflags`, `unit-flags` (arguments for one unit), `libraries` and `frameworks` (linked into the shared library and into programs); `exports`, for [headers that mark no exports](#exports); `minimum-macos`, the oldest macOS the library runs on, which a lower `MACOSX_DEPLOYMENT_TARGET` is raised to; `sources`, C files beside the recipe that are built into the library and read for their declarations. A unit `@recipe/<file>` is a C or C++ file beside the recipe that is only built; `headers` and `forced-includes`, for [headers beside the recipe](#headers-beside-the-recipe) |
| `build.prebuilt` | takes [the library its project publishes](#a-library-its-project-publishes) instead of compiling one |
| `build.cmake` | builds with CMake instead of compiling `units`: `static` and `shared`, the targets of the two libraries; `options` of the configure step; `script`, a CMake file beside the recipe, included after the source's targets |
| `packages` | for a system header, the package that has it: `"X11/Xlib.h" = { apt = "libx11-dev", dnf = "libX11-devel", pacman = "libx11" }`. A build that does not find the header prints the command that installs it for the machine's package manager |

Paths are relative to the source.

`bindings` and `build` take a table per system (`[build.macos]`, `[bindings.windows]`). Its lists are added to the recipe's, its other values replace them.

`[[when]]` changes a recipe for a range of versions, written as in `jacket dep`. Its values replace the recipe's, lists included, before the system's table is added:

```toml
# 1.8 has no release asset.
[[when]]
versions = "<1.9"
source.url = "https://github.com/lz4/lz4/archive/refs/tags/{tag}.tar.gz"
```

### A URL for each version

Some projects' archive addresses cannot be written from the version, as SQLite's cannot. Give those versions a table: `sha256`, and `url` and `root` where they differ from `source`'s.

```toml
[versions]
"3.50.0" = { sha256 = "…", url = "https://sqlite.org/2025/sqlite-autoconf-3500000.tar.gz", root = "sqlite-autoconf-3500000" }
```

Every listed version needs a `url`, and a `root` unless it lists `files`, from its entry or from `source`. With no `source.url`, only the listed versions can be used, and a range chooses among them.

A commit that no tag names can be a version too, when a release lacks something the library needs. Give it a `commit`, and name it as a pre-release of the next patch, ending in the start of the commit:

```toml
"1.3.1-67a14bf4" = { commit = "67a14bf4845963b35b67f857234ab3baf62260d9", sha256 = "…", url = "…", root = "…" }
```

It sorts after `1.3` and before `1.3.1`. A project gets it by that name or as the default version; a range such as `^1.3` never chooses it. The range of a `[[when]]` table reads it as `1.3.1`.

A project that tags no releases has no `source.tag`, and all its versions are commits. Name them after the version its source states, or after the commit's date: `2026.12.3-d4b40d87`.

### Single files

When a library needs only a few files of a large repository, a version can list them, each with its sha256, instead of the hash of an archive. The `url` has `{file}` where a file's path goes:

```toml
[versions."2026.10.6-6af574a1"]
commit = "6af574a14089ccfee87efe230ebcdd8742859813"
url = "https://raw.githubusercontent.com/KhronosGroup/OpenGL-Registry/6af574a14089ccfee87efe230ebcdd8742859813/{file}"
files = { "api/GL/glext.h" = "…", "api/GL/wglext.h" = "…" }
```

The files are the whole source, at the same paths as in the repository. Name the ones with the license or notices too. Only versions that list files can be used. A `[sources.<name>]` can have `files` as well.

### More than one source

A library may need another project's headers, or code of another project built into it. Each `[sources.<name>]` is one more pinned archive, and `@<name>/…` is a path in it, in `bindings.headers`, `includes`, `system-includes` and `record-constants`, and in `build.units` and `include`. A CMake build reads its folder as `JACKET_SOURCE_<name>`.

```toml
[sources.vulkan-headers]
version = "1.4.372"
url = "https://github.com/KhronosGroup/Vulkan-Headers/archive/refs/tags/v{version}.tar.gz"
root = "Vulkan-Headers-{version}"
sha256 = "…"
license = ["LICENSE.md"]

[bindings]
includes = ["@vulkan-headers/include"]
```

Its `license` files are copied beside the library as `<name>-<file>`. A source whose license is only in comments of its files has `notices` instead. A source has one version for all versions of the library; a `[[when]]` table can set `sources.<name>.version` and `sources.<name>.sha256`. A name is lower-case letters, digits and `-`, and not `source`, `recipe`, `sdk` or `prebuilt`.

### Declarations a program can leave out

C headers have macros that leave declarations out, such as `VK_NO_PROTOTYPES`. A generated module has no parameters, so a recipe makes a second module instead. Each `[[bindings.groups]]` selects declarations by `functions` (every function), `names` or `paths` (parts of the header's path), and names the module `without` them:

```toml
[[bindings.groups]]
name = "prototypes"
without = "No_Prototypes"
functions = true
```

`Extensions/Bindings/Vulkan` then has everything, and `Extensions/Bindings/Vulkan/No_Prototypes` everything but the functions. A module with a parameter chooses between the two. The two declare types of their own, so a program should use one of them.

`dependencies` names the recipes of `[dependencies]` that only the group's declarations use: the other files do not import them, and the module without the group does not link them. `Extensions/Bindings/HarfBuzz/Core` has no `hb-ft.h`, so a program that imports it needs no FreeType.

A group needs a name that is not another's, a `without`, and something to select. `exported`, `record-aliases`, `record-constants` and `wrapper-prefix` do not work with groups.

### Functions a program looks up

OpenGL's functions past version 1.1 are not in a library that programs link: a program asks the driver for the address of each. `[[bindings.procedure-tables]]` writes the functions as members of a struct instead of as foreign procedures:

```toml
[[bindings.procedure-tables]]
name = "Core_Procedures"
sections = ["GL_VERSION_*", "GL_KHR_debug"]
```

The headers' sections decide what is in it. A section is `#ifndef GL_KHR_debug`, `#define GL_KHR_debug 1` and what follows until the `#endif`. For each section the table takes, the struct has a `bool` with its name, which says whether the driver has it, and a procedure pointer for each function in it. A `*` stands for any text, `!` before a name leaves the section out, and a table that names no section to take takes all the others. A function outside the sections is a pointer too when the headers have a `PFN<NAME>PROC` type for it. Any other function is in every library, so it stays a foreign procedure, in the struct.

The program, or a module over the generated one, makes a variable of the struct and sets its members. A recipe can have several tables. They do not work with `cplusplus`, `groups` or `wrapper-prefix`.

A large table costs every program that imports the module. `without = "Core"` puts the table in a file of its own, `<name in lowercase>.jai`, and adds the module `Extensions/Bindings/<Name>/Core`, which has everything else.

### Interfaces of Windows

A C++ header gives an interface its identifier with `__declspec(uuid("..."))`. The module has it as the `GUID` constant `<interface>_UID`, for `QueryInterface` and the functions that create objects. Only the MSVC target reads the attribute by default. Set `microsoft-extensions` so that the MinGW target reads it too:

```toml
[bindings]
cplusplus = true
microsoft-extensions = true
```

### Libraries that need another

A library that calls one with a recipe of its own names that recipe, and the versions it works with, in `[dependencies]`:

```toml
[dependencies]
sdl3 = ">=3.2"

[bindings]
headers = ["include/SDL3_image/SDL_image.h"]
includes = ["include", "@sdl3/include"]

[build]
include = ["include", "@sdl3/include"]
```

`@<recipe>/…` is a path in the other library's source, as for `[sources.<name>]`. What its headers declare is not bound again: the module imports the other one's and uses its types. The library holds only its own code, so a program has one copy of the other library, whether or not it imports that one too.

`jacket dep add` adds an entry for each library that a recipe needs: the version jacket ships when it is in the range, otherwise the newest tested one that is. A `[[when]]` table can change the ranges.

These are errors: a name that is no recipe, a recipe that needs itself (also through others), a range that is not one, a name that is also a source's, and `[dependencies]` in a recipe that builds with CMake.

The raylib recipe compiles a GLFW of its own, with other symbol names, so a program can link it and the glfw recipe.
A raylib window cannot be driven through the GLFW module. On Windows, initialize only one of the two at a time:
both register a window class of the same name.

### Headers beside the recipe

Some libraries are configured by a header their user writes. `headers` names such files beside the recipe. Their folder is searched first, both when the library is built and when its declarations are read. `forced-includes` names headers that are included before anything else in both, from any include folder:

```toml
[build]
headers = ["mbedtls_settings.h"]
forced-includes = ["mbedtls_settings.h"]
```

`bindings.headers` can name one of them as `@recipe/<file>` to bind its declarations too, such as those of C code beside the recipe.

Neither is for CMake builds, whose `script` can set both.

### Patches

A patch is for a defect that no option of the project's own can avoid. `patches` names unified diffs beside the recipe, applied in order before the source is read or built:

```toml
[source]
patches = ["rpmalloc.heaps.patch"]
```

Start the file with the reason, then the changes of each file as `--- a/<file>` and `+++ b/<file>`. A patch must fit exactly, line for line: one that does not is an error that names the line. When versions need different patches, set `source.patches` in a `[[when]]` table.

### Exports

A Windows DLL exports only what is marked. When a library's headers mark nothing, name the prefixes of its functions:

```toml
[build]
exports = ["cgltf_"]
```

The shared library then exports the C symbols with those prefixes, those of `sources` and of the generated wrappers, and no others, on Linux, macOS and Windows alike. For C++ a prefix is compared with the first part of a qualified name: `"dt"` exports `dtAllocNavMesh` and every method of `dtNavMesh`, but no templates. A prefix that no symbol starts with is an error, and so is a DLL that exports nothing. It is not for CMake builds.

A C++ header defines functions inline, which a library built from its own sources has no symbols for. jacket builds one more unit into a `cplusplus` library that uses each of them, so programs can call them like the others. The module leaves out deleted functions, private ones, `static` ones, and inline ones that only the class can use. Each inline function must compile when it is used. When one does not, the build fails with the compiler's error; name it in `omit-functions` of `[bindings]`.

A header can also declare a method that the library never defines. Name it as `Class.method`, or `space.Class.method` in a namespace. A constructor's method is `Constructor`:

```toml
[bindings]
omit-functions = ["dtNavMesh.reserved", "scene.Node.Constructor"]
```

A virtual method stays in the vtable, and so does a pure virtual one, which has no symbol.

### A library its project publishes

A project may publish its library built, as wgpu-native does. `[build.prebuilt]` names the archive for each target, and each version lists the sha256 of every archive:

```toml
[build.prebuilt]
url = "https://github.com/gfx-rs/wgpu-native/releases/download/{tag}/wgpu-{target}-release.zip"
static = "lib/libwgpu_native.a"
shared = "lib/libwgpu_native.so"
cargo-lock = "Cargo.lock"

[build.windows.prebuilt]
static = "lib/wgpu_native.lib"
shared = "lib/wgpu_native.dll"
import-library = "lib/wgpu_native.dll.lib"

[build.prebuilt.targets]
linux-x64 = "linux-x86_64"
windows-x64 = "windows-x86_64-msvc"

[versions."29.0.1.1"]
sha256 = "…"
[versions."29.0.1.1".prebuilt]
linux-x64 = "…"
windows-x64 = "…"
```

- `url` takes `{version}`, `{tag}` and `{target}`, which is the name `targets` gives jacket's target. The archive is a `.zip` or a `.tar`, compressed or not.
- `static`, `shared` and, on Windows, `import-library` are paths in the archive. `@prebuilt/…` is a path in it for `bindings.headers` and `includes`.
- `source` is still the project's source archive, for its `license` files.
- `cargo-lock` is the path of a Rust library's `Cargo.lock` in the source. The licenses of the crates it lists are downloaded with the source and written to `THIRD-PARTY-RUST.txt` beside the library.

Only the listed versions can be used, on the targets they list. Any other is an error that names the ones there are. jacket never builds such a library from source. The recipe has no `units`, `cmake`, `system-library` or `dependencies`.

### A library of the system

`system-library` names a library that the target's system has, such as Metal. The recipe then has no `build` table, needs no C compiler, and its declarations link that library:

```toml
systems = ["macos", "ios"]

[bindings]
headers = ["Metal/Metal.hpp"]
library = "Metal"
system-library = "Metal"
```

`system-headers` makes such a recipe independent of the target's SDK: the generator reads `file`, a header beside the recipe, in place of each system header in `names`, and searches no system folder. `metal.system.h` declares the few types that metal-cpp takes from the SDK and the C++ library.

```toml
[bindings.system-headers]
file = "metal.system.h"
names = ["TargetConditionals.h", "cstdint"]
```

Any system generates the declarations of such a recipe for each of its targets, with the same result:

```sh
jacket dep sync --target aarch64-apple-macosx11.0
```

### Types only

Some APIs are a header of types: the program gets the functions while it runs, as RenderDoc's application API gives them. Such a recipe has no `build` table, `system-library` or `bindings.library`, needs no C compiler and links nothing. A header that declares a function or a variable is an error.

To add a version, [test it](#test-a-version) and add it to `versions` with the sha256 of its archive.

`JACKET_RECIPES` names a folder of recipe files (`<name>.toml`) that add to or replace the shipped ones, with the files they name beside them. A recipe with several such files can keep them in a folder `<name>/` next to its `.toml`. It then reads all of them there, and none beside the `.toml`.

## The generator

`tools/bindings/generator/jaibindgen.jai` is the generator as a program. It reads one request file, which holds the resolved `bindings` table as data, so no Jai is compiled per library, and needs no stdlib when it runs. jacket tells it the target and the include folders, so one generator serves every target.

A release holds it beside `jacket`, with `libgenerator_platform`; it loads this machine's [libclang](#libclang). A checkout builds it with its own `jaic` and a C compiler (on Windows, [LLVM](../maintainers/tools/llvm-setup.md)):

```sh
python3 tools/bindings/build_generator.py --jaic target/debug/jaic --out target/debug
```

`jacket dep sync` uses the `jaibindgen` beside `jacket`, or the one `JACKET_BINDGEN` names.

## The cache

Sources and builds are under `jacket/recipes` in the user's cache folder and are shared by every project. A build's folder name is a hash of the resolved recipe, the source's sha256, the generator executable, the target, what the compilers and libclang's `clang` report as their versions, and the headers' folders; the same inputs reuse it.

`python3 tools/ci/recipe_licences.py` reads every file a default version can compile and fails when one asks for a notice that `license` and `notices` do not carry; `tools/ci/test_recipe_licences.py` runs it with the other tool tests. `--all-versions` checks each pinned version. `--fill DIR --jacket JACKET` builds them as a release does and checks the files the compilers really read, on the system it runs on; `package_release.sh` fills every platform this way, so a release fails on a notice nobody ships. The fill builds one library at a time, printing each name and its time, and stops one that takes over 20 minutes.

## Test a version

Each recipe has a program in `tools/bindings/recipes/tests/` that calls its library. A standard library module that imports the library has its programs in `tools/bindings/recipes/<name>-<module>/tests/`; the stdlib coverage run includes them. The runner fetches a version, checks its hash, generates the declarations with their layout asserts, builds the library, then runs the program both built and interpreted. On Linux it also checks that the library has a symbol for every function the module names; `omit-functions` in `[bindings]` leaves out the ones a header declares and the library lacks. Metal's program runs on a Mac; every system checks all its declarations for each macOS and iOS target. On a Mac, `tests/metal.sdk.mm` also compares them with the installed SDK: `system-headers` must give the declarations the SDK's headers give, and each record must have the size, alignment and offsets of Apple's own. A record the SDK does not declare yet is named in the output:

```sh
cargo build -p jaic-cli -p jacket
python3 tools/bindings/recipe_tests.py lz4@1.9.4   # one version
python3 tools/bindings/recipe_tests.py lz4         # every listed version
python3 tools/bindings/recipe_tests.py --new       # each upstream's newest release, when not listed
```

Two static libraries must not define one symbol, or a program cannot link both. `--filled` builds every default version and, on Linux, fails for a symbol two of them define. A recipe whose library carries a copy of another gives the copy names of its own with `defines`. When a program calls the renamed functions, as with `rpmalloc2`, `strip-prefix` in `[bindings]` takes the prefix off their Jai names: `rpmalloc` in Jai links to the symbol `rp2_rpmalloc`. SDL2 and SDL3 have the same function names, so a program links one of them.

It compiles the generator first, unless `JACKET_BINDGEN` names one. On Windows, set `LLVM_PREFIX` to the folder of an LLVM install.

The `library recipes` workflow runs it on Linux and Windows (x64 and arm64) and macOS arm64. A pull request tests every listed version of the recipes whose files changed, or of all recipes when the generator or the build code changed, then fills an installation and uses its libraries without the generator. A push that edits a recipe or the build code only fills an installation and uses it, on Linux. Each day the workflow tests every version of every recipe, on Intel macOS too, and each upstream's newest release that is not listed, within major version 2 for SDL2 and 3 for mbedTLS; a pass appears in the job summary as ready to add, with the line for `versions`.

## Tests of the build code

```sh
cargo nextest run -p jacket recipe dep_bindings
```

The tests that generate and compile a library need a generator:

```sh
JACKET_TEST_BINDGEN=path/to/jaibindgen cargo nextest run -p jacket recipe dep_bindings --run-ignored all
```

## Libraries a release ships built

A release holds the default version of every recipe, built, in `bindings/<os>-<cpu>/` beside `stdlib/`. A program imports `Extensions/Bindings/<Name>` and builds with no `jacket.toml` entry, bindings generator, libclang, CMake or download; `jacket dep sync` lists such a library as `shipped`. A version named by an entry is built in the user's cache and used instead.

A library that jacket compiles is in the releases for its own platform. A library of the system has nothing to compile, so every release holds its declarations for each of the library's platforms. A program that uses `Metal` can be checked for macOS and iOS from any of them.

An import of `Extensions/Bindings/<Name>` that no import folder answers is looked for in this order:

1. the project's build for the target
2. `bindings/<os>-<cpu>/` of the installation
3. `bindings/any/` of the installation, which holds declarations that serve every target

The modules of the standard library that wrap a library (`xxHash`) import it this way, so an added version is the one they use too.

When the project asks for a version of the library, only its own build is used, and an import without one is an error that names the command that builds it.

The license files a recipe names are beside each module. The runner fails when one is missing.

`bindings/any/` is in the repository, so a checkout, a compile for another platform and the browser compiler read a wrapped library with nothing built. Its text is what the recipe of the default version gives, except that the library is the one in `native-libs/<os>-<cpu>/`. Write it again after a change to the generator or to one of those recipes; `--check` compares, as the `library recipes` workflow does on each system:

```sh
python3 tools/bindings/default_declarations.py
python3 tools/bindings/default_declarations.py --check
```

A library whose types differ on a system, such as an enum that is `s32` with Microsoft's compiler, has `declarations/<os>.jai` for it beside the `declarations.jai` of the others. An enum of flags does not differ that way: `enum_flags` always has an unsigned type of the size the compiler gave the enum. The command writes and checks the files of the system it runs on. When the check fails, the workflow run holds the new text as an artifact.

A checkout fills the rest of its own `bindings/` with `jacket dep fill`, which needs what any build from a recipe needs. Named recipes are filled alone:

```sh
jacket dep fill --out bindings
jacket dep fill metal --out bindings
```

`--declarations <TRIPLE>` writes the declarations alone, as that target reads them, and compiles nothing. Give it once per target. It is how the text for a CPU that no release builds for is read; its C library headers come from `JAIC_SYSROOT`.
