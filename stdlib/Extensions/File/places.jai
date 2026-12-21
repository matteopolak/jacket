// Where a program keeps its things: the user's home, settings and caches, and the program's own file.

// The user's home folder, in temporary storage, or "" when the system does not say: `HOME`, or `USERPROFILE` on Windows.
//
// ```jai,skip_on(wasm)
// assert(home_directory().count >= 0);
// ```
home_directory :: () -> string {
    #if OS == .WINDOWS return resolve_places(.HOME, Env.environment_variable("USERPROFILE"), "", "");
    else return resolve_places(.HOME, Env.environment_variable("HOME"), "", "");
}

// The folder for the user's settings, in temporary storage, or "" when there is no home to put it in.
//
// - Linux and others: `XDG_CONFIG_HOME` when it is an absolute path, else `<home>/.config`.
// - macOS: `<home>/Library/Application Support`.
// - Windows: `APPDATA`.
//
// Add the program's own folder name below it; nothing is created.
//
// ```jai,skip_on(wasm)
// assert(config_directory().count >= 0);
// ```
config_directory :: () -> string {
    #if OS == .WINDOWS return resolve_places(.CONFIG, home_directory(), Env.environment_variable("APPDATA"), "");
    else return resolve_places(.CONFIG, home_directory(), "", Env.environment_variable("XDG_CONFIG_HOME"));
}

// The folder for the user's caches, in temporary storage, or "" when there is no home to put it in.
//
// - Linux and others: `XDG_CACHE_HOME` when it is an absolute path, else `<home>/.cache`.
// - macOS: `<home>/Library/Caches`.
// - Windows: `LOCALAPPDATA`.
//
// ```jai,skip_on(wasm)
// assert(cache_directory().count >= 0);
// ```
cache_directory :: () -> string {
    #if OS == .WINDOWS return resolve_places(.CACHE, home_directory(), Env.environment_variable("LOCALAPPDATA"), "");
    else return resolve_places(.CACHE, home_directory(), "", Env.environment_variable("XDG_CACHE_HOME"));
}

// Which place `resolve_places` is asked for.
Place :: enum u8 {
    HOME;
    CONFIG;
    CACHE;
}

// The folder for `place` from the values the system gave: `home`, the Windows folder `windows_folder` (`APPDATA` or
// `LOCALAPPDATA`) and the `XDG_` value `xdg`. The target decides which rule applies. In temporary storage. This is what
// `config_directory` and `cache_directory` call, and it takes values so that each rule can be tried on any machine.
//
// ```jai
// #if OS == .LINUX {
//     assert(resolve_places(.CONFIG, "/home/ann", "", "") == "/home/ann/.config");
//     assert(resolve_places(.CONFIG, "/home/ann", "", "/etc/xdg") == "/etc/xdg");
//     assert(resolve_places(.CACHE, "/home/ann", "", "relative") == "/home/ann/.cache");
//     assert(resolve_places(.CACHE, "", "", "") == "");
// }
// ```
resolve_places :: (place: Place, home: string, windows_folder: string, xdg: string) -> string {
    if place == .HOME return copy_string(home,, temp);

    #if OS == .WINDOWS {
        return copy_string(windows_folder,, temp);
    } else {
        if !home.count return "";

        #if OS == .MACOS || OS == .IOS {
            if place == .CONFIG return tprint("%/Library/Application Support", home);
            return tprint("%/Library/Caches", home);
        } else {
            if xdg.count && xdg[0] == #char "/" return copy_string(xdg,, temp);
            if place == .CONFIG return tprint("%/.config", home);
            return tprint("%/.cache", home);
        }
    }
}

#if OS != .WASM {
    // The path of the running program's own file, in temporary storage, or "" when the system does not say. Not on wasm.
    //
    // ```jai,skip_on(wasm)
    // assert(executable_path().count >= 0);
    // ```
    executable_path :: () -> string {
        return Sys.get_path_of_running_executable();
    }
}

#scope_file
#if OS != .WASM Sys :: #import "System";
