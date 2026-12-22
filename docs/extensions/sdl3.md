# SDL3

jacket builds SDL3 for your project. Add it, then import it:

```sh
jacket dep add sdl3          # the default version
jacket dep add sdl3@=3.4.0   # one version
jacket dep add sdl3@~3.2     # the newest 3.2
jacket dep sync              # fetch and build what the programs import
```

```jai,ignore
#import "Extensions/Bindings/SDL3";

main :: () {
    SDL_Init(SDL_INIT_VIDEO);
    defer SDL_Quit();

    window := SDL_CreateWindow("SDL3".data, 800, 450, 0);
    defer SDL_DestroyWindow(window);
    SDL_Delay(2000);
}
```

The binding is of the desktop C API, with C names, for macOS, Linux and Windows. `jacket dep search sdl3` lists the tested versions; [library dependencies](../tools/dependencies.md#libraries-jacket-builds) covers version ranges and updates. The older `SDL` (SDL2) module of the standard library is separate.

SDL is built with CMake 3.18 or newer. On Linux, install the development packages of the window and audio systems it should support first ([library recipes](../tools/recipes.md)).

The module folder holds the license notices a program that ships SDL has to carry: SDL's own, HIDAPI's (used under its BSD license), yuv2rgb's and `THIRD-PARTY-NOTICES.txt`, for the math library and the Linux backends' X11 and Wayland code.

## Using the bindings

- Structs keep their field order and enums use the full C member names. Callbacks are `#c_call`, C strings are `*u8` and variadics use `args: ..Any`.
- Event `.type` is a `u32` and `SDL_EventType` is an enum, so write `cast(u32) SDL_EVENT_USER`.
- Macros and `static inline` helpers are written under their own names; they call `JAI_SDL3_` wrappers built into the library. `SDL_INIT_INTERFACE` is a Jai procedure that takes any SDL interface structure.
- A name that is a Jai keyword gets an underscore in front: the `remove` member of `SDL_StorageInterface` is `_remove`.
- Not bound: `va_list` procedures, preprocessor macros, `SDL_main` (`SDL_RunApp` is available), and mobile, console and WebAssembly declarations. Vulkan has forward declarations only.
