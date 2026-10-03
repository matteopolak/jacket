// Splits `args`, starting at `starting_index`, into plugin requests and the remaining arguments.
//
// An argument that begins with `+` starts a plugin named by the rest of it; the arguments after it, up to the
// next `+` argument or a lone `-`, are its options. A lone `-` ends plugin parsing, is dropped, and everything
// after it is returned as ordinary arguments, as are the arguments before the first plugin. Arguments before
// `starting_index` are left out.
//
// Returns `success` false only when `starting_index` is outside `0..args.count`. When `args` has no plugin, or
// a lone `-` comes first, `plugins` is empty and `remaining_args` is `args` from `starting_index` on, sharing its
// memory.
//
// The names, options and remaining arguments point into `args`, which must outlive them. The `plugins` array,
// and each plugin's `options`, are allocated with the context allocator.
//
// ```jai
// args := string.["build.jai", "+Check", "-strict", "-", "+literal"];
// ok, plugins, rest := parse_plugin_arguments(args);
// assert(ok && plugins.count == 1 && plugins[0].name == "Check" && rest.count == 2);
// ```
// Sources: [@jblow-stream-2025-07-14-compiler-game-programming, 2:35:23], [@irvingwash/mechjet, build.jai:75], [@xthuby/xthuby-aoc-2025, day1/first.jai:54]
parse_plugin_arguments :: (args: [] string, starting_index := 0) -> (success: bool, plugins: [..] Plugin_To_Create, remaining_args: [] string) {
    if starting_index < 0 || starting_index > args.count return false, ([..] Plugin_To_Create).{}, args;

    rest: [] string = .{ count = args.count - starting_index, data = args.data + starting_index };

    first := starting_index;

    while first < args.count {
        word := args[first];
        if word == "-" return true, ([..] Plugin_To_Create).{}, rest;
        if word.count > 0 && word[0] == #char "+" break;
        first += 1;
    }

    if first == args.count return true, ([..] Plugin_To_Create).{}, rest;

    ordinary: [..] string;
    created: [..] Plugin_To_Create;

    for index: starting_index..first - 1 array_add(*ordinary, args[index]);

    index := first;
    while index < args.count {
        word := args[index];

        index += 1;

        if word == "-" {
            while index < args.count {
                array_add(*ordinary, args[index]);
                index += 1;
            }

            break;
        }

        if word.count > 0 && word[0] == #char "+" {
            plugin: Plugin_To_Create;
            plugin.name = .{ count = word.count - 1, data = word.data + 1 };
            array_add(*created, plugin);
        } else array_add(*created[created.count - 1].options, word);
    }

    return true, created, ordinary;
}

#scope_file
using #import "Basic";
