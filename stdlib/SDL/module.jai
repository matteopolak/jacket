// Bindings to SDL2, a library for windows, input events, audio and OpenGL contexts.
//
// Start it with `SDL_Init`, make a window with `SDL_CreateWindow`, read events with `SDL_PollEvent`, and
// finish with `SDL_Quit`.

#assert OS == .WINDOWS || OS == .LINUX || OS == .MACOS, "SDL requires its documented native platform";

#load "declarations.jai";
#load "wrappers.jai";
