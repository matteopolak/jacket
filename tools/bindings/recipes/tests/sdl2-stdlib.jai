// The standard library's `SDL` is the version the project adds, not the default one, on the system's SDL2.

#import "Basic";
#import "SDL";

Library :: #import "Extensions/Bindings/SDL2";

main :: () {
    #assert SDL_PATCHLEVEL == Library.SDL_PATCHLEVEL;
    #assert type_of(SDL_PollEvent) == type_of(Library.SDL_PollEvent);

    print("ok\n");
}

// Ours: checks our own recipes
