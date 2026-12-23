# Native libraries that ship with Jacket

Some standard library modules wrap C libraries that most systems don't have, so release archives carry them, and a program that imports such a module builds and runs with nothing else installed. They are stb (images and Vorbis), pl_mpeg (MPEG-1 video and MP2 audio), lz4, meshoptimizer, FreeType, HarfBuzz, Dear ImGui, MojoShader, mbedTLS (for `Extensions/Tls`), xxHash, mimalloc, rpmalloc 2.0 and a few small libraries written for Jacket. Each archive holds its own platform's builds in `native-libs/` and their licences in `licenses/`.

SDL3 and raylib aren't among them, since [`jacket dep`](dependencies.md#libraries-jacket-builds) builds whichever version a project asks for. Neither is anything that belongs to the system: SDL2 on most platforms, libcurl, Vulkan, GL and EGL, Metal and the other Apple frameworks, X11, ALSA and the Windows system libraries all come from your package manager or your OS. wgpu-native is downloaded rather than built, as the [WebGPU page](../extensions/webgpu.md) explains.

## Where `jaic` looks

A library named by your program is loaded by `-interp`, and linked by a native build, from the installation's `native-libs/<os>-<arch>/`. Set `JAIC_NATIVE_LIBS` to look somewhere else. A folder named there that doesn't exist stops `jaic` before the program runs.

## Bindings of your own

`Bindings_Generator` reads C, C++ and Objective-C headers and writes a Jai module, carrying the comments above each declaration over as doc comments. [Header comment styles](bindings-comments.md) lists the styles it understands.
