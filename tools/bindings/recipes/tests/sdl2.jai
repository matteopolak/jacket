// Run by tools/bindings/recipe_tests.py for each tested version of the `sdl2` recipe. It opens
// no window, so it runs on a machine without a display.

#import "Basic";
#import "Extensions/Bindings/SDL2";

main :: () {
    linked: SDL_version;

    SDL_GetVersion(*linked);
    print("version %.%.%\n", linked.major, linked.minor, linked.patch);

    // No subsystem, so nothing of the machine is asked for.
    assert(SDL_Init(0) == 0);
    defer SDL_Quit();

    // A record and a macro.
    a := SDL_Rect.{ 0, 0, 10, 10 };
    b := SDL_Rect.{ 5, 5, 10, 10 };
    both: SDL_Rect;

    assert(SDL_IntersectRect(*a, *b, *both) == .SDL_TRUE);
    assert(both.x == 5 && both.w == 5);
    assert(SDL_BUTTON(3) == 4);

    // The window handles of each system.
    info: SDL_SysWMinfo;

    #if OS == .WINDOWS {
        assert(info.info.win.window == null);
    } else #if OS == .LINUX {
        assert(info.info.x11.display == null);
    } else {
        assert(info.info.cocoa.window == null);
    }

    print("ok\n");
}
