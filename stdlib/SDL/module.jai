// Bindings to SDL2, a library for windows, input events, audio and OpenGL contexts.
//
// Start it with `SDL_Init`, make a window with `SDL_CreateWindow`, read events with `SDL_PollEvent`, and
// finish with `SDL_Quit`.
//
// `Extensions/SDL3` binds SDL 3, which also has the GPU API. This module stays on SDL 2.

#assert OS == .WINDOWS || OS == .LINUX || OS == .MACOS, "SDL requires its documented native platform";

// The records follow the width of a pointer, so Linux loads the declarations read for each of its CPUs, and the other systems
// the file read for the host.
#if OS == .LINUX {
    #load "declarations/linux.jai";
} else {
    #load "declarations.jai";
}

// The window handles of SDL_GetWindowWMInfo are those of the windowing system the program runs on.
#if OS == .WINDOWS {
    #load "declarations/syswm-windows.jai";
} else #if OS == .LINUX {
    #load "declarations/syswm-linux.jai";
} else {
    #load "declarations/syswm-macos.jai";
}
