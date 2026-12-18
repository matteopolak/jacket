// A project's script files, shared by the build (modules/Script_Build) and the editor.
//
// A project is a folder: its scripts are the `.jai` files anywhere under `<project>/scripts/`
// (hidden files and folders left out) and its assets live in `<project>/assets/`.

// The project's script files as paths relative to the project ("scripts/rotator.jai"), sorted,
// from the current allocator. Empty when there is no `scripts` folder.
//
// ```jai,no_run
// scripts := find_scripts("games/scripted_demo");
// assert(scripts.count > 0 && scripts[0] == "scripts/health.jai");
// ```
find_scripts :: (project: string) -> [..] string {
    return find_sources(project, "scripts");
}

// The `.jai` files anywhere under `<project>/<folder>/` as paths relative to the project, sorted, from the current
// allocator. `folder` is "scripts" for game code and "editor" for editor plugins.
find_sources :: (project: string, folder: string) -> [..] string {
    result: [..] string;

    entries := Script_Fs.list(Script_Fs.join(project, folder), .{ recursive = true, skip_hidden_files = true, skip_hidden_directories = true });

    defer Script_Fs.free_entries(entries);

    for entries {
        if !ends_with(it.name, ".jai") continue;
        array_add(*result, sprint("%/%", folder, it.path));
    }

    return result;
}

// Frees what `find_scripts` returned.
free_scripts :: (scripts: *[..] string) {
    for scripts.* free(it);
    array_reset(scripts);
}

// A hash of the project's scripts and editor plugins, their paths and contents: it changes when one is
// added, removed, renamed or edited, and not when a file is only touched. 0 means neither exists.
scripts_stamp :: (project: string) -> u64 {
    scripts := sources_stamp(project, "scripts");
    plugins := sources_stamp(project, "editor");

    if !plugins return scripts;

    hash := scripts ^ (plugins * 0x100_0000_01b3);

    return ifx hash then hash else 1;
}

// `scripts_stamp` for the files of another folder of the project ("editor").
sources_stamp :: (project: string, folder: string) -> u64 {
    scripts := find_sources(project, folder);

    defer free_scripts(*scripts);

    if !scripts.count return 0;

    hash: u64 = 0xcbf2_9ce4_8422_2325; // FNV-1a

    mix :: (hash: *u64, bytes: string) {
        for bytes {
            hash.* ^= it;
            hash.* *= 0x100_0000_01b3;
        }

        hash.* ^= 0xff; // a separator, so "ab" + "c" differs from "a" + "bc"
        hash.* *= 0x100_0000_01b3;
    }

    for scripts {
        mix(*hash, it);

        text := Script_Fs.read_text(Script_Fs.join(project, it));
        defer free(text);
        mix(*hash, text);
    }

    if hash == 0 hash = 1;

    return hash;
}

#scope_file

Script_Fs :: #import "Extensions/File";
#import "String";
