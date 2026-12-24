// The build's settings (the profile `jacket build --release` chose, or jaic's own flags) and the
// procedures a build program needs: [apply_build_profile] gives a workspace the settings, and the
// rest strip, name, copy, link and wait for the program.
//
// jaic holds the build's settings and applies none of them itself. Before any other compile-time
// code of the main file runs, jaic calls [apply_build_profile] on that file's workspace;
// `Default_Metaprogram` and `+Plugin` call it for their target workspace. So a build program that
// keeps its own output already has the settings, and one that creates a workspace calls
// [apply_build_profile] on that workspace's options. [build_settings] reads them.
// A build whose outputs all came from workspaces that never received the settings ends with the
// `unapplied-build-profile` warning.
//
// Compile-time code always runs with the runtime checks on: the settings' `runtime_checks` decides
// only the code a workspace writes out.
//
// A build program that keeps its own output and changes the options it already has:
//
// ```jai,ignore
// #import "Compiler";
// #import "Extensions/Build_Profile";
//
// #run {
//     options := get_build_options();
//     strip_symbols(*options);
//     set_build_options(options);
// }
//
// main :: () {}
// ```
//
// A build program that compiles the program in a workspace of its own:
//
// ```jai,ignore
// #import "Compiler";
// #import "Extensions/Build_Profile";
//
// #run {
//     set_build_options_dc(.{do_output = false});
//     options := get_build_options();
//     apply_build_profile(*options);
//     options.output_type = .EXECUTABLE;
//     options.output_executable_name = "game";
//     build_program(.["main.jai"], options);
// }
// ```

#import "Compiler";

// The code generator the settings ask for. It holds for the whole build, so
// [apply_build_profile] leaves it to jaic.
Build_Backend :: Settings.Build_Backend;

// A build's settings: the values of the profile's `[profile.NAME]` keys (`debug`'s without one),
// with the command line's own flags (`-O3`, `-no_debug_info`, `-output_path`) in place of the
// settings they choose.
Build_Settings :: Settings.Build_Settings;

// Returns the build's settings. A build given no profile has `debug`'s values with its flags in
// place, and an empty `profile`.
//
// Compile-time only: call it from `#run` code or a metaprogram. The strings belong to the
// compiler and live for the whole build.
//
// ```jai
// LEVEL :: #run build_settings().opt_level;
// assert(LEVEL >= 0 && LEVEL <= 3);
// ```
build_settings :: Settings.build_settings;

// Writes the build's settings into `options`: the optimization level with the inlining, tail call
// and loop switches that go with it, the runtime checks and stack traces, the debug information, [strip_symbols] for `strip` and, when the settings name them,
// `output_path` and `intermediate_path`. Only those fields change; the rest of `options` stays as
// it is. A workspace whose options are set from the calling workspace afterwards counts as
// receiving the settings, so the build ends without the `unapplied-build-profile` warning.
//
// Call it before setting the fields the metaprogram decides itself: a field written after it
// wins.
//
// ```jai
// #import "Compiler";
//
// chosen_level :: () -> Llvm_Bitcode_Optimization_Setting {
//     options: Build_Options;
//     apply_build_profile(*options);
//     options.llvm_options.bitcode_optimization_setting = .O3; // set after applying: this wins
//     return options.llvm_options.bitcode_optimization_setting;
// }
//
// assert(#run chosen_level() == .O3);
// ```
apply_build_profile :: Settings.apply_build_profile;

// Leaves the symbol table and the debug information out of the program `options` builds. The
// debug information is turned off, so a Windows build writes no PDB, and the linker drops the
// symbols: `-s` on Linux, `-S -x` on macOS. Other targets only lose the debug information.
//
// A profile with `strip = true` calls it from [apply_build_profile].
//
// ```jai
// #import "Compiler";
//
// stripped :: () -> bool {
//     options: Build_Options;
//     options.os_target = .LINUX;
//     strip_symbols(*options);
//     return options.emit_debug_info == .NONE && options.additional_linker_arguments[0] == "-Wl,-s";
// }
//
// assert(#run stripped());
// ```
strip_symbols :: Settings.strip_symbols;

// Adds `arguments` to the end of the linker arguments of `options`.
//
// ```jai
// #import "Compiler";
//
// arguments :: () -> s64 {
//     options: Build_Options;
//     add_linker_arguments(*options, "-lm");
//     add_linker_arguments(*options, "-lz", "-lpthread");
//     assert(options.additional_linker_arguments[2] == "-lpthread");
//     return options.additional_linker_arguments.count;
// }
//
// assert(#run arguments() == 3);
// ```
add_linker_arguments :: Settings.add_linker_arguments;

// The name of the file the program `options` builds is written to: `output_executable_name`
// with the extension its target expects, when the name has none and
// `append_executable_filename_extension` is on. Windows gets `.exe`, `.dll` or `.lib`,
// WebAssembly `.wasm` (`.a` for a static library), and other targets no extension, as jaic
// writes them. A build program names its program without an extension and asks this for the file.
//
// ```jai
// #import "Compiler";
//
// names :: () -> bool {
//     options: Build_Options;
//     options.output_executable_name = "game";
//     options.os_target = .WINDOWS;
//     windows := output_file_name(options);
//     options.os_target = .LINUX;
//     return windows == "game.exe" && output_file_name(options) == "game";
// }
//
// assert(#run names());
// ```
output_file_name :: (options: Build_Options) -> string {
    name := options.output_executable_name;

    if !options.append_executable_filename_extension || has_extension(name) return name;

    extension := "";

    if options.os_target == .WASM {
        if options.output_type == .STATIC_LIBRARY extension = "a";
        else if options.output_type != .OBJECT_FILE && options.output_type != .NO_OUTPUT extension = "wasm";
    } else if options.os_target == .WINDOWS {
        if options.output_type == .EXECUTABLE extension = "exe";
        else if options.output_type == .DYNAMIC_LIBRARY extension = "dll";
        else if options.output_type == .STATIC_LIBRARY extension = "lib";
    }

    if extension == "" return name;

    return sprint("%.%", name, extension);
}

// The path of the file the program `options` builds: `output_path` joined with
// [output_file_name].
//
// ```jai
// #import "Compiler";
//
// path :: () -> string {
//     options: Build_Options;
//     options.output_path = "target/out";
//     options.output_executable_name = "game";
//     options.os_target = .WINDOWS;
//     return output_file(options);
// }
//
// assert(#run path() == "target/out/game.exe");
// ```
output_file :: (options: Build_Options) -> string {
    return join_path(options.output_path, output_file_name(options));
}

// Joins `parts` with `/`, leaving out empty parts and adding no `/` after a part that ends with
// `/` or `\`. Windows accepts `/` as well, so the result works on every OS.
//
// ```jai
// assert(join_path("build", "", "assets/", "logo.png") == "build/assets/logo.png");
// assert(join_path("", "logo.png") == "logo.png");
// ```
join_path :: (parts: ..string) -> string {
    builder: String_Builder;
    last := "";

    for parts {
        if it == "" continue;
        if last != "" && !ends_with_separator(last) append(*builder, "/");

        append(*builder, it);
        last = it;
    }

    return builder_to_string(*builder);
}

// Copies the file or folder `source` into the output folder of `options`, under the relative
// path `into` (the output folder itself when empty). A folder is copied with everything in it,
// and the folders on the way are created. Reports an error for the build and returns false when
// `source` is missing or a copy fails.
//
// ```jai,ignore
// options := get_build_options(w);
// apply_build_profile(*options);
// copy_next_to_output(options, "assets");            // target/out/host/release/assets/...
// copy_next_to_output(options, "lib/sdl3.dll", "."); // next to the program
// ```
copy_next_to_output :: (options: Build_Options, source: string, into := "") -> bool {
    directory, found := is_directory(source);

    if !found && !file_exists(source) {
        compiler_report(sprint("Cannot copy '%' next to the output: it does not exist.", source));
        return false;
    }

    destination := join_path(options.output_path, into);

    if !directory return copy_one(source, join_path(destination, path_filename(source)));

    root := join_path(destination, path_filename(source));
    ok := make_directory_if_it_does_not_exist(root, recursive = true);

    for file_list(source, recursive = true) {
        relative := it;

        if begins_with(relative, source) relative = advance(relative, source.count);
        while relative.count > 0 && (relative[0] == #char "/" || relative[0] == #char "\\") relative = advance(relative, 1);

        if !copy_one(it, join_path(root, relative)) ok = false;
    }

    return ok;
}

// What [wait_for_build] calls for the messages of the workspace it waits on. Each hook is
// optional and receives `data`.
Build_Hooks :: struct {
    data: *void;
    import: (message: *Message_Import, data: *void);
    typechecked: (message: *Message_Typechecked, data: *void);
    phase: (message: *Message_Phase, data: *void);
    complete: (message: *Message_Complete, data: *void);
}

// Compiles `files` in a new workspace with `options`, and waits for it with [wait_for_build].
// Returns whether the build succeeded. Call [apply_build_profile] on `options` first to give the
// workspace the build profile. A relative path in `files` starts from the folder of the file that
// calls `build_program`.
//
// ```jai,ignore
// #import "Compiler";
// #import "Extensions/Build_Profile";
//
// #run {
//     set_build_options_dc(.{do_output = false});
//     options := get_build_options();
//     apply_build_profile(*options);
//     options.output_type = .EXECUTABLE;
//     options.output_executable_name = "game";
//     build_program(.["src/main.jai"], options);
// }
// ```
build_program :: (files: [] string, options: Build_Options, hooks := Build_Hooks.{}, name := "Program", caller := #caller_location) -> success: bool {
    w := compiler_create_workspace(name);

    if w < 0 {
        compiler_report("Cannot create a workspace for the program.");
        return false;
    }

    set_build_options(options, w);
    compiler_begin_intercept(w);

    folder := path_strip_filename(caller.fully_pathed_filename);

    for files {
        if is_absolute_path(it) add_build_file(it, w);
        else add_build_file(join_path(folder, it), w);
    }

    return wait_for_build(w, hooks);
}

// Passes the messages of workspace `w` to `hooks` until `w` completes, then ends the
// interception of `w`. Returns whether `w` built without errors; the compiler has already
// reported the errors. Call it after `compiler_begin_intercept(w)` and adding the files.
//
// ```jai,ignore
// count_declarations :: (message: *Message_Typechecked, data: *void) {
//     (cast(*s64) data).* += message.declarations.count;
// }
//
// declarations: s64;
// compiler_begin_intercept(w);
// add_build_file("main.jai", w);
// ok := wait_for_build(w, .{data = *declarations, typechecked = count_declarations});
// ```
wait_for_build :: (w: Workspace, hooks := Build_Hooks.{}) -> success: bool {
    while true {
        message := compiler_wait_for_message();

        if !message {
            compiler_report("The compiler stopped before the workspace completed.");
            return false;
        }

        if message.workspace != w continue;

        if message.kind == .IMPORT {
            if hooks.import hooks.import(cast(*Message_Import) message, hooks.data);
        } else if message.kind == .TYPECHECKED {
            if hooks.typechecked hooks.typechecked(cast(*Message_Typechecked) message, hooks.data);
        } else if message.kind == .PHASE {
            if hooks.phase hooks.phase(cast(*Message_Phase) message, hooks.data);
        } else if message.kind == .COMPLETE {
            complete := cast(*Message_Complete) message;

            if hooks.complete hooks.complete(complete, hooks.data);

            compiler_end_intercept(w);
            return complete.error_code == .NONE;
        }
    }

    return false;
}

#scope_file

has_extension :: (name: string) -> bool {
    for < name {
        if it == #char "/" || it == #char "\\" return false;
        if it == #char "." return it_index > 0 && name[it_index - 1] != #char "/" && name[it_index - 1] != #char "\\";
    }

    return false;
}

ends_with_separator :: (path: string) -> bool {
    last := path[path.count - 1];
    return last == #char "/" || last == #char "\\";
}

copy_one :: (source: string, destination: string) -> bool {
    folder := path_strip_filename(destination);

    if folder != "" make_directory_if_it_does_not_exist(folder, recursive = true);

    if !copy_file(source, destination) {
        compiler_report(sprint("Cannot copy '%' to '%'.", source, destination));
        return false;
    }

    return true;
}

Settings :: #import "internal/build-settings";

#import "Basic";
#import "String";
#import "File";
#import "File_Utilities";
