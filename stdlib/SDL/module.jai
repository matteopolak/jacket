// Bindings to SDL2, a library for windows, input events, audio and OpenGL contexts.
//
// Start it with `SDL_Init`, make a window with `SDL_CreateWindow`, read events with `SDL_PollEvent`, and
// finish with `SDL_Quit`.
//
// `Extensions/SDL3` binds SDL 3, which also has the GPU API. This module stays on SDL 2.
//
// The C enums are Jai types, and flag sets such as `SDL_WindowFlags` are `enum_flags`. A `u32` variable needs a cast
// to pass as one or to compare with `event.type`.

#assert OS == .WINDOWS || OS == .LINUX || OS == .MACOS, "SDL requires its documented native platform";

// The declarations are the recipe's; `jacket dep add sdl2@<version>` changes their version. The system's SDL2 is linked.
#if OS == .WINDOWS {
    using,except(SDL_CreateThread, SDL_CreateThreadWithStackSize) Declarations :: #import "Extensions/Bindings/SDL2";
    #load "windows-threads.jai";
} else {
    using Declarations :: #import "Extensions/Bindings/SDL2";
}

SDL2 :: #library,system "SDL2";
