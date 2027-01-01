# C and C++ libraries

Jacket comes with recipes for well-known C and C++ libraries, such as SDL3, raylib, Box2D, Dear ImGui and SQLite. A recipe knows where a library's source is, how to compile it and how to write its Jai declarations, so you add the library by name and import it. There's no repository to find, no build to set up and no bindings to write.

## Adding one

In a project that is a git repository, as `jacket new` makes it:

```sh
jacket dep add box2d
```

That writes an entry in `jacket.toml`. Every library is imported as `Extensions/Bindings/<import name>`, and keeps the names its C or C++ headers use:

```jai fragment
#import "Basic";
#import "Extensions/Bindings/Box2D";

main :: () {
    version := b2GetVersion();
    print("Box2D %.%.%\n", version.major, version.minor, version.revision);
}
```

```sh
jacket dep sync              # fetches and builds what the program imports, if it has to
jacket run                   # prints the version of Box2D it linked
```

[SDL3](../extensions/sdl3.md) and [raylib](../extensions/raylib.md) have pages of their own, each with a program that opens a window.

Two commands sound alike:

- `jacket dep search` lists every library you can add, with its import name and tested versions. It needs no project, and `jacket dep search audio` shows only the ones whose name or description has that word.
- `jacket dep list` shows what your project already depends on, so in a new project it's empty and points to `jacket dep search`.

## The libraries

"Web" is a WebAssembly build ([below](#web-pages-and-other-targets)). A library described as the system's is one your machine already has or gets from its package manager, and Jacket supplies only the declarations.

| Library | Import name | What it is | Builds for |
| --- | --- | --- | --- |
| [`assimp`](https://github.com/assimp/assimp) | `Assimp` | 3D model import and export (FBX, glTF, OBJ and more) | macOS, Linux, Windows |
| [`basis-universal`](https://github.com/BinomialLLC/basis_universal) | `BasisUniversal` | Basis Universal texture compression and transcoding | macOS, Linux, Windows |
| [`box2d`](https://github.com/erincatto/box2d) | `Box2D` | 2D rigid body physics | macOS, Linux, Windows, Web |
| [`box3d`](https://github.com/erincatto/box3d) | `Box3D` | 3D rigid body physics | macOS, Linux, Windows |
| [`cgltf`](https://github.com/jkuhlmann/cgltf) | `Cgltf` | cgltf, glTF 2.0 loading and writing | macOS, Linux, Windows |
| [`curl`](https://github.com/curl/curl) | `Curl` | Transfers with URLs, by the system's libcurl | macOS, Linux, Windows |
| [`dxc`](https://github.com/microsoft/DirectXShaderCompiler) | `Dxc` | Compiler from HLSL to DXIL and SPIR-V, by an installed dxcompiler.dll | Windows |
| [`enet`](https://github.com/lsalzman/enet) | `ENet` | Reliable UDP networking | macOS, Linux, Windows |
| [`evdev`](https://gitlab.freedesktop.org/libevdev/libevdev) | `Evdev` | Linux input devices, by the system's libevdev | Linux |
| [`freetype`](https://github.com/freetype/freetype) | `FreeType` | Font rasterizer | macOS, Linux, Windows, Web |
| [`gamenetworkingsockets`](https://github.com/ValveSoftware/GameNetworkingSockets) | `GameNetworkingSockets` | Reliable and unreliable messages over UDP, encrypted, for games | Linux, Windows |
| [`gl`](https://github.com/KhronosGroup/OpenGL-Registry) | `GL` | OpenGL, by the system's library, with a struct for the functions that a program looks up | macOS, Linux, Windows |
| [`glfw`](https://github.com/glfw/glfw) | `GLFW` | Windows, OpenGL contexts and input | macOS, Linux, Windows |
| [`harfbuzz`](https://github.com/harfbuzz/harfbuzz) | `HarfBuzz` | Text shaping | macOS, Linux, Windows, Web |
| [`imgui`](https://github.com/ocornut/imgui) | `ImGui` | Immediate mode UI, in C++ | macOS, Linux, Windows |
| [`jolt`](https://github.com/jrouwe/JoltPhysics) | `Jolt` | 3D rigid body physics, through the joltc C interface | macOS, Linux, Windows |
| [`ktx`](https://github.com/KhronosGroup/KTX-Software) | `Ktx` | KTX 1 and 2 textures: load, write, Basis Universal and ASTC compression | macOS, Linux, Windows |
| [`lua`](https://github.com/lua/lua) | `Lua` | The Lua scripting language | macOS, Linux, Windows |
| [`lz4`](https://github.com/lz4/lz4) | `LZ4` | Fast block and frame compression | macOS, Linux, Windows, iOS, Android, Web |
| [`mbedtls`](https://github.com/Mbed-TLS/mbedtls) | `MbedTLS` | TLS and cryptography | macOS, Linux, Windows |
| [`meshoptimizer`](https://github.com/zeux/meshoptimizer) | `MeshOptimizer` | Mesh optimization, simplification and compression | macOS, Linux, Windows |
| [`metal`](https://github.com/apple/metal-cpp) | `Metal` | Apple's GPU API | macOS, iOS |
| [`mimalloc`](https://github.com/microsoft/mimalloc) | `Mimalloc` | Fast general purpose allocator | macOS, Linux |
| [`miniaudio`](https://github.com/mackron/miniaudio) | `Miniaudio` | Audio playback, capture, decoding and mixing | macOS, Linux, Windows |
| [`mojoshader`](https://github.com/icculus/mojoshader) | `MojoShader` | Direct3D shader translator | macOS, Linux, Windows |
| [`ogg`](https://github.com/xiph/ogg) | `Ogg` | Ogg bitstream framing | macOS, Linux, Windows |
| [`openxr`](https://github.com/KhronosGroup/OpenXR-SDK) | `OpenXR` | OpenXR, for headsets and controllers | macOS, Linux, Windows |
| [`opus`](https://github.com/xiph/opus) | `Opus` | Opus audio coding | macOS, Linux, Windows |
| [`ozz-animation`](https://github.com/guillaumeblanc/ozz-animation) | `Ozz` | Skeletal animation: sampling, blending and skeleton matrices | macOS, Linux, Windows |
| [`pl_mpeg`](https://github.com/phoboslab/pl_mpeg) | `Pl_Mpeg` | MPEG-1 video and MP2 audio decoder | macOS, Linux, Windows, Web |
| [`raygui`](https://github.com/raysan5/raygui) | `Raygui` | Immediate-mode GUI controls for raylib | macOS, Linux, Windows |
| [`raylib`](https://github.com/raysan5/raylib) | `Raylib` | Windows, 2D and 3D drawing, input and audio | macOS, Linux, Windows |
| [`recast`](https://github.com/recastnavigation/recastnavigation) | `Recast` | Recast and Detour navigation meshes | macOS, Linux, Windows |
| [`renderdoc`](https://github.com/baldurk/renderdoc) | `RenderDoc` | RenderDoc's in-application API | macOS, Linux, Windows |
| [`rpmalloc2`](https://github.com/mjansson/rpmalloc) | `Rpmalloc2` | Memory allocator with a heap for each thread | macOS, Linux, Windows |
| [`sdl2`](https://github.com/libsdl-org/SDL) | `SDL2` | Windows, input, audio and OpenGL contexts (SDL 2) | macOS, Linux, Windows |
| [`sdl3`](https://github.com/libsdl-org/SDL) | `SDL3` | Windows, input, audio and the GPU API | macOS, Linux, Windows |
| [`sdl3-image`](https://github.com/libsdl-org/SDL_image) | `SDL3_image` | Image files as SDL surfaces and textures | macOS, Linux, Windows |
| [`sdl3-mixer`](https://github.com/libsdl-org/SDL_mixer) | `SDL3_mixer` | Audio files decoded and mixed with SDL | macOS, Linux, Windows |
| [`sdl3-ttf`](https://github.com/libsdl-org/SDL_ttf) | `SDL3_ttf` | Text drawn from font files with SDL | macOS, Linux, Windows |
| [`sokol`](https://github.com/floooh/sokol) | `Sokol` | Window, input, 3D graphics, audio and file loading headers | macOS, Linux, Windows |
| [`spirv-cross`](https://github.com/KhronosGroup/SPIRV-Cross) | `SPIRV_Cross` | Cross-compiles SPIR-V to GLSL, HLSL and MSL | macOS, Linux, Windows |
| [`spirv-reflect`](https://github.com/KhronosGroup/SPIRV-Reflect) | `SPIRV_Reflect` | Reflection of SPIR-V shaders | macOS, Linux, Windows |
| [`sqlite`](https://github.com/sqlite/sqlite) | `SQLite` | SQLite, an embedded SQL database | macOS, Linux, Windows |
| [`stb`](https://github.com/nothings/stb) | `Stb` | Fonts, rectangle packing, noise, DXT compression and more small libraries | macOS, Linux, Windows |
| [`stb_image`](https://github.com/nothings/stb) | `Stb_Image` | Image loader | macOS, Linux, Windows, Web |
| [`stb_image_resize`](https://github.com/nothings/stb) | `Stb_Image_Resize` | Image resizer | macOS, Linux, Windows, Web |
| [`stb_image_write`](https://github.com/nothings/stb) | `Stb_Image_Write` | Image writer | macOS, Linux, Windows, Web |
| [`stb_vorbis`](https://github.com/nothings/stb) | `Stb_Vorbis` | Ogg Vorbis decoder | macOS, Linux, Windows, Web |
| [`steam-audio`](https://github.com/ValveSoftware/steam-audio) | `SteamAudio` | Spatial audio: HRTF, occlusion, reflections and reverb | macOS, Linux, Windows |
| [`tracy`](https://github.com/wolfpld/tracy) | `Tracy` | The Tracy profiler's C API | macOS, Linux, Windows |
| [`ufbx`](https://github.com/ufbx/ufbx) | `Ufbx` | FBX and OBJ model loading | macOS, Linux, Windows |
| [`vma`](https://github.com/GPUOpen-LibrariesAndSDKs/VulkanMemoryAllocator) | `VMA` | Vulkan Memory Allocator | macOS, Linux, Windows |
| [`vorbis`](https://github.com/xiph/vorbis) | `Vorbis` | Vorbis audio coding | macOS, Linux, Windows |
| [`vulkan`](https://github.com/KhronosGroup/Vulkan-Headers) | `Vulkan` | Khronos's GPU API, by the system's Vulkan loader | macOS, Linux, Windows |
| [`webgpu`](https://github.com/gfx-rs/wgpu-native) | `WebGPU` | Draws and computes on the GPU through WebGPU's C API | macOS, Linux, Windows |
| [`x11`](https://gitlab.freedesktop.org/xorg/lib/libx11) | `X11` | Windows and input of the X Window System, by the system's Xlib and GLX | Linux |
| [`xxhash`](https://github.com/Cyan4973/xxHash) | `XxHash` | Fast non-cryptographic hashing | macOS, Linux, Windows, iOS, Android, Web |
| [`zstd`](https://github.com/facebook/zstd) | `Zstd` | Zstandard compression | macOS, Linux, Windows |

## Versions

`jacket dep add box2d` takes the version Jacket ships, and moves with Jacket when you upgrade it. To choose for yourself, add `@` and a version or a range:

```sh
jacket dep add sdl3@~3.2     # the newest 3.2 release
jacket dep add sdl3@=3.4.0   # exactly this one
```

`jacket.toml` then records the version and the hash of its source, and `jacket dep update` moves it within the range. `jacket dep search` shows the versions that are tested. Any other release of the library can be asked for too, and `add` says when one is untested. [Library dependencies](dependencies.md#libraries-jacket-builds) has the details, including what happens when two packages need the same library.

## What you need installed

For the version Jacket ships, on the machine you're using, nothing: an installed Jacket holds each library already built.

Another version, or a build for another system, is compiled by `jacket dep sync`, which needs a C and C++ compiler and [libclang](recipes.md#libclang) 18 or newer. A few libraries, Assimp and SDL3 among them, are built with CMake, and on Linux the ones that open windows or play sound need development packages ([notes](#notes-on-some-of-them)). `sync` names whatever is missing, with the command that installs it. What it builds is kept in your user cache and shared between projects.

## Web pages and other targets

These build for the web: `box2d`, `freetype`, `harfbuzz`, `lz4`, `pl_mpeg`, `stb_image`, `stb_image_resize`, `stb_image_write`, `stb_vorbis` and `xxhash`.

Sync for the target first, then build for it:

```sh
jacket dep sync --target web
jacket build --target web
```

The first command needs `clang` and `llvm-ar` from LLVM besides libclang, and the second [what every web build needs](../targets/wasm-target.md). For a library that doesn't build for the web, both say which systems its recipe covers. iOS, Android and other computers take the same two steps, for the libraries whose row names the system, and [Other targets](recipes.md#other-targets) lists what each one needs.

## Notes on some of them

GLFW is built with CMake on Linux, with both its X11 and Wayland backends; a program picks one when it starts. Building it needs `pkg-config`, `wayland-scanner` and the development files of X11 and Wayland (on Debian and Ubuntu: `libwayland-dev`, `libxkbcommon-dev`, `libx11-dev`, `libxrandr-dev`, `libxinerama-dev`, `libxcursor-dev`, `libxi-dev` and `libxext-dev`). The module declares `glfw3native.h`'s window and display handles. It leaves out the three functions `glfw3.h` declares only beside the Vulkan headers, and the OpenGL context handles.

Building raylib on Linux needs the X11 and OpenGL development files (on Debian and Ubuntu: `libx11-dev`, `libxrandr-dev`, `libxinerama-dev`, `libxcursor-dev`, `libxi-dev` and `libgl1-mesa-dev`).

SDL3 on Linux supports the window and audio systems whose development files are installed when it is built, and fails to build without X11 or Wayland; [SDL's list of packages](https://wiki.libsdl.org/SDL3/README-linux) covers each distribution. Install them before `jacket dep sync`; to add one later, delete `jacket/recipes/builds/sdl3` in the user cache folder and sync again. SDL2 is the same, with `sdl2` for the folder.

SDL3_image's module reads PNG and JPEG with the decoders in its source and WebP with libwebp, beside the formats SDL_image handles itself. AVIF, JPEG XL and TIFF need other libraries, which the recipe does not build, so loading them fails with an error. It uses the `SDL3` module's types.

SDL3_ttf's module draws text with the `freetype` recipe and shapes it with the `harfbuzz` recipe. Color emoji that a font stores as SVG are drawn by plutosvg, which the library includes.

HarfBuzz's module has `hb-ft.h`, which shapes text with a face that FreeType opened, so it is built with the `freetype` recipe. `Extensions/Bindings/HarfBuzz/Core`, which the standard library's `harfbuzz` module is, leaves `hb-ft.h` out and needs no FreeType.

SDL3_mixer's module decodes WAV, AIFF, VOC, AU, FLAC, MP3, Ogg Vorbis, Opus, WavPack, MIDI and MOD, S3M, XM and IT modules. MIDI needs TiMidity instrument files, which the library does not include. Game console formats need libgme, which is under the LGPL, so loading them fails.

Lua's module has the function-like macros of its C API as procedures. The recipe lists the few the generator cannot read, such as `lua_register` and `luaL_newlib`. `lua_getextraspace` takes the state as a `*u8`.

OpenXR's module binds the loader's API and the Vulkan structures of `openxr_platform.h`, whose types are the `Vulkan` module's. A program still finds a runtime, and a headset, when it runs.

RenderDoc's module is the types of its application API, with no library to build: a program loads `RENDERDOC_GetAPI` from the RenderDoc it runs under. The C++ helpers that build annotation values are left out.

Tracy's module is its C API with profiling on. A program that imports it listens on the network for a profiler and broadcasts that it is there; with `TRACY_ONLY_LOCALHOST=1` in its environment it listens on localhost only. TracyC.h's `TracyCZone` macros are not bound, so a zone's record is a global, which Tracy keeps a pointer to:

```jai fragment
update_zone := ___tracy_source_location_data.{function = "update", file = "main.jai", line = 1};

update :: () {
    zone := ___tracy_emit_zone_begin(*update_zone, 1);
    defer ___tracy_emit_zone_end(zone);
}
```

Box2D runs on one thread on WebAssembly: a world has one worker whatever `workerCount` asks for, and the solver uses scalar math, not SIMD. The times in `b2Profile` are zero. Box2D's log goes nowhere until the program calls `b2SetLogCallback`. The three functions that open files, `b2Recording_SaveToFile`, `b2CreateRecordingFromFile` and `b2World_DumpMemoryStats`, are left out; a recording can still be made and replayed in memory.

KTX's module is all of libktx: reading, writing, Basis Universal and ASTC compression, and the OpenGL and Vulkan uploads. Its ETC software decoder is left out, because its licence is not open source, so an upload to a GPU without ETC fails. Memory the library returns, as `ktxTexture_WriteToMemory` does, is freed with the C library's `free`; on Windows with `HeapFree` on the process heap.

Basis Universal's module is the C API the project ships over its C++ encoder and transcoder: `bu_` compresses and `bt_` transcodes. Its addresses are `u64`, and the data it reads is in memory from `bu_alloc` or `bt_alloc`.

Stb's module is the stb libraries that no standard library module binds: rectangle packing, TrueType, Perlin noise, DXT compression, division, a C lexer, `#include` expansion, HexWave, a font of quads and herringbone Wang tiles. stb publishes no releases, so its versions are commits.

Sokol's module draws with OpenGL on Linux, Direct3D 11 on Windows and Metal on macOS, and plays audio through ALSA on Linux. Building it there needs the X11, OpenGL and ALSA development files (on Debian and Ubuntu: `libx11-dev`, `libxi-dev`, `libxcursor-dev`, `libgl1-mesa-dev` and `libasound2-dev`). The program calls `sapp_run` from its own `main`. sokol publishes no releases, so its versions are commits. Android, iOS and the web are not built.

Recast's module is the C++ API of Recast, which builds a navigation mesh from triangles, and of Detour, which finds paths on it. `dtQueryFilter.passFilter` and `getCost` are left out, because the library has no symbol for them.

Assimp's module is its C API, and it is built with CMake. A material key that the headers give as a macro of three values, such as `AI_MATKEY_COLOR_DIFFUSE`, is not bound: pass the three, here `"$clr.diffuse", 0, 0`, as `material.h` gives them. The importers that Assimp leaves off by default (M3D, USD, VRML) are off.

Jolt's module is [joltc](https://github.com/amerkoleci/joltc), a C interface to it, not Jolt's C++ classes. A program calls `JPH_RegisterDefaultAllocator`, `JPH_CreateFactory` and `JPH_RegisterTypes` first. It is built for SSE2 and NEON, without the GPU compute backends, and its module names no version.

ozz-animation's module, `Ozz`, is a small C interface that comes with the recipe, since ozz's own is C++ templates and SIMD types. It loads the `.ozz` files that ozz's tools write, samples and blends them, and gives each joint's model-space matrix. Inverse kinematics, tracks, skinning and building assets are not covered.

gamenetworkingsockets is Valve's library for sending messages over UDP. It encrypts with Windows' own cryptography there and with OpenSSL on Linux, which building the library or a program that uses it needs (`libssl-dev` on Debian and Ubuntu). Only the open-source library is bound: Steam's relay network and dedicated-server functions are not in it. macOS is not covered, since it has no OpenSSL of its own.

steam-audio is Steam Audio's core with its C interface, `phonon.h`. It is built with PFFFT for its transforms. Intel's IPP and Embree, and AMD's Radeon Rays and TrueAudio Next, are left out, since they come as binaries under their own terms. So ray tracing runs on Steam Audio's own tracer or on yours, on the CPU. The FMOD, Wwise, Unity and Unreal plugins are not included.

## A library that isn't here

You can write a recipe for it. [Library recipes](recipes.md#the-file) describes the file, and `JACKET_RECIPES` names a folder of your own recipes, which `jacket dep` then treats like the ones above. For a library you already have built, [generate bindings from its headers](native-libraries.md#bindings-of-your-own). If you'd like one to come with Jacket, [open an issue](https://github.com/matteopolak/jacket/issues/new/choose).
