// Bindings to SDL3 3.4.18 for windows, input, audio and the GPU API, on macOS, Linux and Windows
// (x64 and arm64). They are separate from the SDL2 module. The names are SDL's C names; SDL's own
// documentation describes each procedure. SDL's copyright and zlib license are in `LICENSE.txt`;
// `docs/extensions/sdl3.md` covers regenerating them.

#assert(CPU == .X64 || CPU == .ARM64, "SDL3 supports x64 and arm64 release targets");
#assert(size_of(*void) == 8, "SDL3 release bindings require 64-bit pointers");

#load "declarations.jai";
#load "helpers.jai";

#if OS == .MACOS {
    #load "link-macos.jai";
} else #if OS == .LINUX {
    #load "link-linux.jai";
} else #if OS == .WINDOWS {
    #load "link-windows.jai";
} else {
    #assert(false, "Extensions/SDL3 supports macOS, Linux and Windows x64/arm64");
}
