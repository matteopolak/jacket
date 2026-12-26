// The standard library's `SDL` is the version the project adds, not the default one, on the system's SDL2.

#import "Basic";
#import "SDL";

Library :: #import "Extensions/Bindings/SDL2";

square :: (data: *void) -> s32 #c_call {
    n := (cast(*s32) data).*;

    return n * n;
}

// Both ways of starting a thread, which on Windows are the module's own wrappers.
threads_run :: () {
    n: s32 = 7;
    result: s32;

    thread := SDL_CreateThread(square, "square".data, *n);

    assert(thread != null);
    SDL_WaitThread(thread, *result);
    assert(result == 49);

    result = 0;
    thread = SDL_CreateThreadWithStackSize(square, "square".data, 256 * 1024, *n);
    assert(thread != null);
    SDL_WaitThread(thread, *result);
    assert(result == 49);
}

main :: () {
    #assert SDL_PATCHLEVEL == Library.SDL_PATCHLEVEL;
    #assert type_of(SDL_PollEvent) == type_of(Library.SDL_PollEvent);

    threads_run();

    print("ok\n");
}

// Ours: checks our own recipes
