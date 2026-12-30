# SDL3

jacket builds SDL3 for your project: add it, sync and import it.

```sh
jacket dep add sdl3          # the default version, or sdl3@=3.4.0, sdl3@~3.2
jacket dep sync              # fetch and build what the programs import
```

A program that opens a window for a moment:

```jai fragment
#import "Basic";
#import "Extensions/Bindings/SDL3";

main :: () {
    if !SDL_Init(SDL_INIT_VIDEO) { print("%\n", to_string(SDL_GetError())); return; }
    defer SDL_Quit();

    window := SDL_CreateWindow("SDL3".data, 800, 450, 0);
    defer SDL_DestroyWindow(window);
    SDL_Delay(200);
    print("window %\n", window != null);
}
```

`jacket run` prints `window true`. The binding covers the desktop C API with C names, for macOS, Linux and Windows. `jacket dep search sdl3` lists the tested versions, and [C and C++ libraries](../tools/c-libraries.md) covers choosing one and the other libraries, SDL3_image, SDL3_ttf and SDL3_mixer among them. The older `SDL` (SDL2) module of the standard library is separate.

SDL is built with CMake 3.18 or newer, and on Linux with whatever window and audio development packages are installed, so install them first ([notes](../tools/c-libraries.md#notes-on-some-of-them)). The module folder holds the license notices a program shipping SDL has to carry: SDL's own, HIDAPI's (used under its BSD license), yuv2rgb's and `THIRD-PARTY-NOTICES.txt` for the math library and the Linux backends' X11 and Wayland code.

Structs keep their field order, enums the full C member names, callbacks are `#c_call`, C strings `*u8` and variadics `args: ..Any`. An event's `.type` is a `u32` while `SDL_EventType` is an enum, so write `cast(u32) SDL_EVENT_USER`. Macros and `static inline` helpers are written under their own names and call `JAI_SDL3_` wrappers built into the library, `SDL_INIT_INTERFACE` being a Jai procedure that takes any SDL interface structure, and a name that is a Jai keyword gets an underscore in front (`SDL_StorageInterface`'s `remove` is `_remove`). `va_list` procedures, preprocessor macros, `SDL_main` (`SDL_RunApp` is available) and the mobile, console and WebAssembly declarations aren't bound, and Vulkan has forward declarations only.
