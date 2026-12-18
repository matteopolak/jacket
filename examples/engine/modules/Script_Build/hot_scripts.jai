// The root of a hot-reload library of game code: what `build_hot_library` compiles the project's `scripts/` with when it
// is given no root of its own. Scripts see what this file imports, as in a game's `main.jai`. A root of your own does
// the same imports and defines the same `jacket_hot_attach`.

#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Color";
#import,dir "../Engine_Math";
#import,dir "../Engine";

// What `reload_library` calls: joins this library to the program and registers its scripts.
#program_export "jacket_hot_attach"
jacket_hot_attach :: (link: *Hot_Link) -> bool #c_call {
    // The library runs on its own context with the program's memory: what it allocates is the program's.
    new_context: #Context;
    new_context.allocator = link.allocator;
    new_context.temporary_storage = link.temporary_storage;

    push_context new_context {
        return hot_attach(link, register_all);
    }
}

// The scripts `register_scripts` writes, then the systems a script file adds with its own
// `register_systems :: (game: *Game)`, if it has one. The program removes them when it unloads the library.
register_all :: (game: *Game) {
    register_scripts(game);

    #if #exists(register_systems) register_systems(game);
}
