// Reads `+Plugin` command-line arguments and starts the plugins they name.
//
// [parse_plugin_arguments] splits an argument list into the requested plugins and the remaining arguments.
// [init_plugins] imports those plugin modules, creates the plugins and calls their `init`. Call
// [init_plugins], even with an empty list, from any metaprogram that imports this module.

// A plugin requested on the command line: the module `name` and the `options` that follow it.
// Sources: [@jblow-stream-2025-07-14-compiler-game-programming, 0:57:44], [@irvingwash/mechjet, build.jai:10], [@xthuby/xthuby-aoc-2025, day1/first.jai:15]
Plugin_To_Create :: struct {
    name: string; // The module name, with any `(parameters)` suffix.
    options: [..] string;
}

#load "plugin-arguments.jai";
#load "plugin-initialization.jai";
