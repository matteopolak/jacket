// Builds a program together with a project's scripts. Use it from a build file's `#run`:
//
// ```jai,no_run
// #import,dir "../../modules/Script_Build";
// #run,host {
//     set_build_options_dc(.{ do_output = false }); // this file only drives the build
//     if !build_with_scripts(.{ root = "main.jai", output = "my_game" }) exit(1);
// }
// ```
//
// The root file is the program (a game's `main.jai`, or the editor's `scripted_main.jai`); it
// calls `register_scripts(game)` once the game exists. Every `.jai` file under
// `<project>/scripts/` is added to the program, so scripts see what the root imports (the
// Engine, Engine_Math, Linear, Color, Basic) without importing anything themselves. With
// `editor_plugins` the files under `<project>/editor/` are added too, and a `register_editor_plugins`
// is written from their notes (see plugins.jai).
//
// While the program compiles, the build watches the compiler's messages for structs noted
// `@Script` and procedures named `start` and `update` whose first argument points to one, and
// writes `register_scripts` from what it saw: one `add_script` per struct. A `start` or `update`
// of the wrong shape is reported at its own line, so a mistake points at the script, not at
// generated code:
//
//   start  :: (self: *T, entity: Entity, game: *Game)
//   update :: (self: *T, entity: Entity, game: *Game, dt: float)

#import "Basic";
#import "Compiler";
#import "String";

#load "files.jai";
#load "plugins.jai";
#load "fonts.jai";

// What to build. Relative paths are relative to the build file's folder, where `#run` code runs.
Script_Build_Options :: struct {
    root: string; // the program's root file
    project := "."; // the folder holding `scripts/`
    output: string; // the executable to write, with a folder if wanted; "" names it after the root
    editor_plugins: bool; // also compile `<project>/editor/` and write `register_editor_plugins` (the editor's own build)
}

// Compiles `options.root` with the project's scripts and a generated `register_scripts`, writing an
// executable. The fonts the project's scenes use are built in (fonts.jai); a font whose license forbids that
// fails the build. Call it at compile time. Errors (in scripts or anywhere) are reported the usual way,
// as `file:line:column: error...`; returns whether the build succeeded.
build_with_scripts :: (options: Script_Build_Options) -> bool {
    fonts, error, file := packaged_fonts(options.project);
    if error.count {
        compiler_report(file, 1, 1, error);
        return false;
    }

    return build_program(options.root, options.project, "scripts", options.output, false, options.editor_plugins, packaged_fonts_code(fonts));
}

// What to build as a hot-reload library: the same program as `build_with_scripts` would make, without a `main`,
// as a shared library the running program loads with `reload_library` (modules/Engine/hot.jai).
Hot_Library_Options :: struct {
    root: string; // the file whose imports the code sees and that exports `jacket_hot_attach`; "" is `hot_scripts.jai`
    project := "."; // the folder holding `folder`
    folder := "scripts"; // "scripts" for game code, "editor" for editor plugins
    output: string; // the library to write, with a folder; give each build a new name
    plugins: bool; // write `register_editor_plugins` from the files' notes (see plugins.jai): for the editor's own `root`
}

// Compiles the `.jai` files under `<project>/<folder>/` with `options.root` into a shared library that exports
// `jacket_hot_attach`, and writes `register_scripts` for the `@Script` structs in it. Call it at compile time, as
// `build_with_scripts`; returns whether the build succeeded.
build_hot_library :: (options: Hot_Library_Options) -> bool {
    root := options.root;

    if !root.count root = tprint("%/hot_scripts.jai", #filepath);

    return build_program(root, options.project, options.folder, options.output, true, options.plugins);
}

#scope_file

// Both builds: the root file and the project's files of one folder, a `register_scripts` written from what the
// compiler saw (with `fonts_code` from `packaged_fonts_code` in it), an executable or a library out.
build_program :: (root: string, project_dir: string, folder: string, output_name: string, library: bool, plugins: bool, fonts_code := "") -> bool {
    output := output_name;
    workspace := compiler_create_workspace("scripts");

    build := get_build_options(workspace);

    if !output.count output = path_strip_extension(path_filename(root));

    output = absolute_path(output);

    slash := find_index_from_right(output, #char "/");
    if slash >= 0 {
        build.output_path = slice(output, 0, slash);
        build.output_executable_name = slice(output, slash + 1, output.count - slash - 1);
    } else {
        build.output_executable_name = output;
    }

    if library {
        build.output_type = .DYNAMIC_LIBRARY;
    } else {
        // The folders the command line named (`-output_path`, `-intermediate_path`, as `jacket build --target web`
        // gives them) are where this program goes, whatever folder `output` has.
        asked := get_build_options();
        if asked.output_path.count build.output_path = asked.output_path;
        if asked.intermediate_path.count build.intermediate_path = asked.intermediate_path;
    }

    set_build_options(build, workspace);

    project := absolute_path(project_dir);
    scripts := find_sources(project_dir, folder);

    // A program that carries the plugins is built from both folders; a library from the one it holds.
    if plugins && folder != "editor" {
        for find_sources(project_dir, "editor") array_add(*scripts, it);
    }

    stamp := ifx library then sources_stamp(project_dir, folder) else scripts_stamp(project_dir);

    compiler_begin_intercept(workspace);
    add_build_file(absolute_path(root), workspace);
    for scripts add_build_file(tprint("%/%", project, it), workspace);

    seen: Seen;
    plugin_seen: Plugin_Seen;
    generated := false;
    ok := true;

    while true {
        message := compiler_wait_for_message();

        if message.kind == .TYPECHECKED {
            note_declarations(*seen, cast(*Message_Typechecked) message);
            if plugins note_plugins(*plugin_seen, cast(*Message_Typechecked) message, project);
        } else if message.kind == .PHASE {
            phase := cast(*Message_Phase) message;

            if phase.phase == .TYPECHECKED_ALL_WE_CAN && !generated {
                generated = true;
                code := registration_code(*seen, project, stamp, folder == "scripts", fonts_code);
                add_build_string(code, workspace);
                if plugins add_build_string(plugin_registration_code(*plugin_seen, project), workspace);
            }
        } else if message.kind == .COMPLETE {
            complete := cast(*Message_Complete) message;
            ok = complete.error_code == .NONE;
            break;
        }
    }

    compiler_end_intercept(workspace);

    return ok;
}

// A struct noted `@Script`, or a procedure that may belong to one.
Seen_Struct :: struct {
    info: *Type_Info_Struct;
    file: string;
    line: s32;
}

Seen_Procedure :: struct {
    header: *Code_Procedure_Header;
    target: *Type_Info_Struct; // what its first argument points to
}

Seen :: struct {
    structs: [..] Seen_Struct;
    procedures: [..] Seen_Procedure;
}

note_declarations :: (seen: *Seen, message: *Message_Typechecked) {
    for message.structs {
        node := it.expression;
        if !from_main_program(node) || !node.defined_type continue;

        for note: node.notes if note.text == "Script" {
            array_add(*seen.structs, .{ node.defined_type, copy_string(node.enclosing_load.fully_pathed_filename), node.l0 });
            break;
        }
    }

    for message.procedure_headers {
        header := it.expression;
        if !from_main_program(header) continue;
        if header.name != "start" && header.name != "update" continue;
        if !header.arguments.count continue;

        first := header.arguments[0].type;
        if !first || first.type != .POINTER continue;

        target := (cast(*Type_Info_Pointer) first).pointer_to;
        if target.type != .STRUCT continue;

        array_add(*seen.procedures, .{ header, cast(*Type_Info_Struct) target });
    }
}

#scope_module

from_main_program :: (node: *Code_Node) -> bool {
    if !node.enclosing_load return false;
    imported := node.enclosing_load.enclosing_import;
    return imported && imported.module_type == .MAIN_PROGRAM;
}

#scope_file

// The source of `register_scripts`. Procedures of the wrong shape are reported and left out.
registration_code :: (seen: *Seen, project: string, stamp: u64, with_source: bool, fonts_code: string) -> string {
    builder: String_Builder;

    append(*builder, "// Written by modules/Script_Build: registers every @Script struct and its procedures.\n");
    append(*builder, "register_scripts :: (game: *Game) {\n");
    if with_source print_to_builder(*builder, "    set_script_source(game, \"%\", 0x%);\n", escaped(project), formatInt(stamp, base = 16));

    for script: seen.structs {
        name := script.info.name;
        file := relative_file(script.file, project);

        print_to_builder(*builder, "    add_script(game, %, \"%\", %", name, escaped(file), script.line);

        for seen.procedures {
            if it.target != script.info continue;

            header := it.header;
            if !has_script_shape(header, name) continue;

            if header.name == "start" {
                print_to_builder(*builder, ",\n        start = (data: *void, entity: Entity, game: *Game) { start(cast(*%) data, entity, game); }", name);
            } else {
                print_to_builder(*builder, ",\n        update = (data: *void, entity: Entity, game: *Game, dt: float) { update(cast(*%) data, entity, game, dt); }", name);
            }
        }

        append(*builder, ");\n");
    }

    append(*builder, fonts_code);
    append(*builder, "}\n");
    if fonts_code.count append(*builder, PACKAGED_FONT_READER);

    return builder_to_string(*builder);
}

// Whether a `start` or `update` for script `name` has the shape the engine calls; reports it at
// its own line when not.
has_script_shape :: (header: *Code_Procedure_Header, name: string) -> bool {
    is_update := header.name == "update";
    wanted := ifx is_update then 4 else 3;

    good := header.arguments.count == wanted && header.returns.count == 0;

    if good good = is_struct(header.arguments[1].type, "Entity", pointer = false) && is_struct(header.arguments[2].type, "Game", pointer = true);

    if good && is_update {
        dt := header.arguments[3].type;
        good = dt && dt.type == .FLOAT && dt.runtime_size == 4;
    }

    if good return true;

    shape := ifx is_update then "(self: *%, entity: Entity, game: *Game, dt: float)" else "(self: *%, entity: Entity, game: *Game)";

    compiler_report(header.enclosing_load.fully_pathed_filename, header.l0, header.c0, tprint("% for script % must be %, returning nothing", header.name, name, tprint(shape, name)));

    return false;
}

is_struct :: (info: *Type_Info, name: string, pointer: bool) -> bool {
    if !info return false;

    if pointer {
        if info.type != .POINTER return false;
        info = (cast(*Type_Info_Pointer) info).pointer_to;
    }

    return info.type == .STRUCT && (cast(*Type_Info_Struct) info).name == name;
}

#scope_module

// `file` as the project sees it ("scripts/rotator.jai").
relative_file :: (file: string, project: string) -> string {
    prefix := tprint("%/", project);
    if begins_with(file, prefix) return slice(file, prefix.count, file.count - prefix.count);
    return file;
}

#scope_file

// `path` made absolute against the working directory (at compile time, the build file's folder), with
// links resolved: the compiler reads relative build files from the folder of the file that adds them, and
// names every file it loads by its resolved path, which a prefix test against `project` must match
// (a temporary folder on macOS is under `/var`, a link to `/private/var`).
absolute_path :: (path: string) -> string {
    resolved, found := File_Api.get_absolute_path(path);
    if found return resolved;

    result, failure := Fs.absolute(path);
    if Fs.failed(failure) return path;

    return result;
}

#scope_module

escaped :: (text: string) -> string {
    builder: String_Builder;

    for text {
        if it == #char "\\" || it == #char "\"" append(*builder, "\\");
        append(*builder, it);
    }

    return builder_to_string(*builder,, temp);
}

#scope_file

Fs :: #import "Extensions/File";
File_Api :: #import "File";
