// Run by tools/bindings/recipe_tests.py for each tested version of the `sdl3` recipe. It opens
// no window, so it runs on a machine without a display.

#import "Basic";
#import "Extensions/Bindings/SDL3";

main :: () {
    version := SDL_GetVersion();

    print("version %.%.%\n", SDL_VERSIONNUM_MAJOR(version), SDL_VERSIONNUM_MINOR(version), SDL_VERSIONNUM_MICRO(version));

    // No subsystem, so nothing of the machine is asked for.
    assert(SDL_Init(0));
    defer SDL_Quit();

    // A `static inline` function, a macro and a record.
    point := SDL_Point.{ 5, 5 };
    rect := SDL_Rect.{ 0, 0, 10, 10 };

    assert(SDL_PointInRect(*point, *rect));
    assert(SDL_BUTTON_MASK(1) == 1);

    print("ok\n");
}
