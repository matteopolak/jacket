# Native libraries that ship with Jacket

Some standard library modules wrap C libraries that most systems do not have. Release archives include them, so programs that import those modules build and run without installing anything.

## What ships

stb (image reading and writing, Vorbis), pl_mpeg (MPEG-1 video and MP2 audio decoding), lz4, meshoptimizer, FreeType, HarfBuzz, Dear ImGui, MojoShader, mbedTLS (for `Extensions/Tls`), xxHash, mimalloc and rpmalloc 2.0, plus a few small libraries written for Jacket. Each archive carries the libraries for its own platform in `native-libs/`, with their licenses in `licenses/`.

## What does not

SDL3 and raylib are not shipped either: [`jacket dep`](dependencies.md#libraries-jacket-builds) builds the version a project asks for.

Libraries that belong to the system or the user are not shipped: SDL2 on most platforms, libcurl, Vulkan, GL and EGL, Metal and the other Apple frameworks, X11, ALSA and the Windows system libraries. Install them with your system's package manager. wgpu-native for [WebGPU](../extensions/webgpu.md) is downloaded, not built; that page says how.

## Where `jaic` looks

When a program calls into a library by name, `-interp` loads it and the linker links it from the `native-libs/<os>-<arch>/` folder of the installation. `JAIC_NATIVE_LIBS` points `jaic` at a different folder. Each folder it names must exist, or `jaic` stops with an error before the program runs.

## Making your own bindings

`Bindings_Generator` reads real C, C++ and Objective-C headers and writes a Jai module. It copies the comments above declarations into doc comments; [header comment styles](bindings-comments.md) lists what it understands.

How the libraries and the standard library's bindings are built and pinned is in the maintainer notes.
