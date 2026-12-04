// Reads `+Plugin` command-line arguments and starts the plugins they name.
//
// [parse_plugin_arguments] splits an argument list into the requested plugins and the remaining arguments.
// [init_plugins] imports those plugin modules, creates the plugins and calls their `init`. Call
// [init_plugins], even with an empty list, from any metaprogram that imports this module.

// A plugin requested on the command line: the module `name` and the `options` that follow it.
// Sources: [@code-168, build.jai:10], [@code-169, build.jai:12], [@code-422, day1/first.jai:15]
Plugin_To_Create :: struct {
    name: string; // The module name, with any `(parameters)` suffix.
    options: [..] string;
}

#load "../internal/build/plugin-arguments.jai";
#load "../internal/build/plugin-initialization.jai";
