// Scripts in the editor: the project's `scripts/` folder is compiled into the editor itself.
//
// This file is the restart flow: a shared library jaic builds is a program of its own, with its own `Transform` and
// `component_registry`, so here the editor is rebuilt with the scripts compiled in (`build.jai` through
// modules/Script_Build) and restarts into the new executable. `hot.jai` is the other flow: libraries swapped in with no
// restart (`--hot-reload`).
//
//  1. a change to a script (or Ctrl+R) starts `jaic build.jai` in the background;
//  2. compile errors go to the console as `scripts/file.jai:line:column: message` and the
//     Scripts pane, and the editor carries on as it was;
//  3. a build that succeeds saves the scene as text (as play mode's snapshot does), the entity
//     handles, the selection, the camera, the history it can keep and the scene's path to
//     `<project>/.build/reload.json`; then `run_editor` replaces the process with the new
//     executable, which loads that file back.
//
// Component data survives through the scene text, field by field: fields that kept their name keep
// their value, new fields take their defaults. Undo steps survive while the components they touch
// keep their layout, carrying the strings and assets their bytes point at by value; a step that holds a
// list with items cannot be carried, and it and the older ones are dropped.

// Where the project's scripts stand.
Script_State :: enum u8 {
    NO_PROJECT; // the editor was opened without a project
    NO_SCRIPTS; // the project has no scripts and this program was built without any
    UP_TO_DATE; // this program was built from the scripts as they are on disk
    OUT_OF_DATE; // a script changed since this program was built
    BUILDING;
    FAILED; // the last build had errors; see `errors`
}

// One compile error, as the console shows it.
Script_Error :: struct {
    file: string; // relative to the project when it is inside it
    line: s32;
    column: s32;
    message: string;
}

// The editor's view of the project's scripts and their build.
Editor_Scripts :: struct {
    project: string; // absolute; "" when there is none
    state: Script_State;
    errors: [..] Script_Error;
    errors_rev: int; // bumped when `errors` is replaced
    auto_build := true; // rebuild when a script changes on disk (not while playing)
    ignore_compiler_variables: bool; // tests: build as an editor started with neither `JAIC` nor `JAIC_STDLIB`
    build_file: string; // the build program; "" is the editor's own `build.jai`
    output: string; // the executable a build writes; "" is `<project>/.build/editor`

    building: bool;
    building_stamp: u64;
    failed_stamp: u64;
    process: Script_Process.Process;
    text: [..] u8; // what the running build printed
    checked_frame: s64;

    hot: Editor_Hot; // hot reload: libraries swapped into the running editor instead of a restart (hot.jai)

    restart: bool; // a build succeeded: the program should restart into `output`
    pending: string; // a script made with New Script, offered for the selection once it is built
    name_edit: Text_Edit;
    name_popup: Popup;
}

// Opens `project` (a folder with `scripts/` and `assets/`) for scripting. The editor then watches
// its scripts. Its assets folder becomes the game's asset root.
open_project :: (ed: *Editor, project: string) {
    s := *ed.scripts;

    Basic.free(s.project.data);

    // The compiler names the files it loads by their resolved paths, so the project goes by that name: errors in its files
    // then come out relative to it.
    resolved, found := Script_File.get_absolute_path(project);

    if found {
        s.project = resolved;
    } else {
        path, failure := Script_Fs.absolute(project);

        s.project = copy_string(ifx Script_Fs.failed(failure) then project else path);
    }

    assets := Script_Fs.join(s.project, "assets");
    if Script_Fs.is_directory(assets) ed.game.assets.root = copy_string(assets);

    s.checked_frame = -1000;
    refresh_script_state(ed);
}

// The folder builds and the reload file go in.
scripts_build_dir :: (ed: *Editor) -> string {
    return Script_Fs.join(ed.scripts.project, ".build");
}

// The executable builds write. Windows names an executable with `.exe`, which the compiler adds to a name without it.
scripts_output :: (ed: *Editor) -> string {
    output := ed.scripts.output;
    if !output.count output = Script_Fs.join(scripts_build_dir(ed), "editor");

    #if OS == .WINDOWS {
        if !ends_with_nocase(output, ".exe") output = tprint("%.exe", output);
    }

    return output;
}

// Where a build writes the new executable before it replaces `scripts_output`. The name keeps the executable's own
// ending, so the compiler writes the file it was asked for.
scripts_next :: (ed: *Editor) -> string {
    output := scripts_output(ed);

    #if OS == .WINDOWS {
        return tprint("%.next.exe", slice(output, 0, output.count - 4));
    } else {
        return tprint("%.next", output);
    }
}

// The file a reload saves the editor's state to.
reload_state_path :: (ed: *Editor) -> string {
    return Script_Fs.join(scripts_build_dir(ed), "reload.json");
}

// What this program was built from: the stamp `register_scripts` recorded, 0 without scripts.
built_stamp :: (game: *Game) -> u64 {
    scripts := cast(*Scripts) find_service(game, "scripts");
    return ifx scripts then scripts.stamp else 0;
}

// Looks at the scripts on disk and says whether this program is up to date with them.
refresh_script_state :: (ed: *Editor) {
    s := *ed.scripts;
    if s.building return;

    old := s.state;

    if !s.project.count {
        s.state = .NO_PROJECT;
    } else {
        stamp := scripts_stamp(s.project);
        built := built_stamp(ed.game);

        if stamp == built s.state = ifx stamp then .UP_TO_DATE else .NO_SCRIPTS;
        else if stamp == s.failed_stamp s.state = .FAILED;
        else s.state = .OUT_OF_DATE;
    }

    if s.state != old bump_structure(ed);
}

// Runs every frame: follows a running build, and every second looks for changed scripts,
// rebuilding when one changed (not while playing: the build waits for play to stop).
scripts_tick :: (ed: *Editor) {
    s := *ed.scripts;

    if s.hot.enabled {
        hot_tick(ed);
        return;
    }

    if s.building {
        poll_script_build(ed);
        return;
    }

    if !s.project.count || ed.frames - s.checked_frame < 60 return;

    s.checked_frame = ed.frames;

    refresh_script_state(ed);
    if s.state == .OUT_OF_DATE && s.auto_build && !is_playing(ed) start_script_build(ed);
}

// The compiler that built this editor and the standard library it was given, fixed when the editor was compiled.
SCRIPT_COMPILER :: #run,host Native_Sys.get_path_of_running_executable();
SCRIPT_STDLIB :: #run tprint("%stdlib", Compiler.compiler_get_base_path());

// What starts the script build: the compiler, variables for the compiler alone (in temporary storage), and the reason there is
// none when it cannot be started. `JAIC` names another compiler, which finds its own standard library. Otherwise it is the
// compiler that built the editor with the standard library that compiler used, so the script build sees the same modules as the
// editor itself does; `JAIC_STDLIB`, when set, still wins. The editor's own environment is never changed.
// With `ignore_variables` the two variables are not read (tests of an editor started with neither).
script_compiler :: (ignore_variables := false) -> compiler: string, environment: [] string, problem: string {
    named := ifx ignore_variables then "" else Sys.environment_variable("JAIC");
    if named.count return named, .[], "";

    if !Script_Fs.is_file(SCRIPT_COMPILER) {
        return "", .[], tprint("the compiler that built this editor, '%', is gone: set JAIC to the compiler to build scripts with", SCRIPT_COMPILER);
    }

    if !ignore_variables && Sys.has_environment_variable("JAIC_STDLIB") return SCRIPT_COMPILER, .[], "";

    if !Script_Fs.is_directory(SCRIPT_STDLIB) {
        return "", .[], tprint("the standard library this editor was built with, '%', is gone: set JAIC_STDLIB to the standard library to build scripts with", SCRIPT_STDLIB);
    }

    environment := NewArray(1, string,, temp);
    environment[0] = tprint("JAIC_STDLIB=%", SCRIPT_STDLIB);

    return SCRIPT_COMPILER, environment, "";
}

// Starts building the editor with the project's scripts (Ctrl+R). Returns false when there is no
// project or the compiler cannot be started. A build already running is left to finish.
start_script_build :: (ed: *Editor) -> bool {
    s := *ed.scripts;
    if s.building return true;

    if !s.project.count {
        log("Scripts: open a project first (--project <folder>)", level = .WARNING);
        return false;
    }

    Script_Fs.make_dir(scripts_build_dir(ed), parents = true);

    build_file := ifx s.build_file.count then s.build_file else tprint("%/build.jai", EDITOR_DIR);
    next := scripts_next(ed);
    jaic, compiler_environment, problem := script_compiler(s.ignore_compiler_variables);

    if problem.count {
        set_script_errors(ed, "", problem);
        s.state = .FAILED;
        s.failed_stamp = scripts_stamp(s.project);
        bump_structure(ed);

        return false;
    }

    s.text.count = 0;
    s.building_stamp = scripts_stamp(s.project);

    s.process = .{};
    if !Sys.start_process(*s.process, jaic, build_file, "-no_color", "-", s.project, next, working_directory = s.project, capture_and_return_output = true, environment = compiler_environment) {
        set_script_errors(ed, "", tprint("cannot start the compiler '%'", jaic));
        s.state = .FAILED;
        s.failed_stamp = s.building_stamp;
        bump_structure(ed);

        return false;
    }

    s.building = true;
    s.state = .BUILDING;
    log("Scripts: building");
    bump_structure(ed);

    return true;
}

// Reads what the build printed and finishes it once it has ended. With `wait`, blocks until then
// (tests and headless tools).
poll_script_build :: (ed: *Editor, wait := false) {
    s := *ed.scripts;
    if !s.building return;

    out: [4096] u8;
    err: [4096] u8;

    while true {
        ok, out_count, err_count := Script_Process.read_from_process(*s.process, out, err, timeout_ms = ifx wait then -1 else 0);
        for 0..out_count - 1 array_add(*s.text, out[it]);
        for 0..err_count - 1 array_add(*s.text, err[it]);

        if !ok || (out_count == 0 && err_count == 0) {
            if !wait || (s.process.output.eof && s.process.error.eof) break;
        }
    }

    known, result := Script_Process.get_process_result(*s.process, timeout_ms = ifx wait then -1 else 0);
    if known && result.type == .STILL_RUNNING return;

    // Whatever is left in the pipes.
    while !s.process.output.eof || !s.process.error.eof {
        ok, out_count, err_count := Script_Process.read_from_process(*s.process, out, err, timeout_ms = -1);
        for 0..out_count - 1 array_add(*s.text, out[it]);
        for 0..err_count - 1 array_add(*s.text, err[it]);
        if !ok break;
    }

    Script_Process.deinit(*s.process);
    s.building = false;

    succeeded := known && result.type == .EXITED && result.exit_code == 0;

    finish_script_build(ed, succeeded);
}

// Moves the finished build `next` to `output`, replacing what is there. Returns why it could not, or "".
install_script_build :: (next: string, output: string) -> string {
    aside := "";

    // Windows cannot overwrite a running program, only rename it, and after its first reload the editor runs from
    // `output`. A build still running keeps its name, so the next one is moved to a name that is free.
    #if OS == .WINDOWS {
        if Script_Fs.is_file(output) {
            for 0..99 {
                name := tprint("%.old%", output, it);

                if !Script_Fs.is_file(name) || !Script_Fs.failed(Script_Fs.erase(name)) {
                    aside = name;
                    break;
                }
            }

            if aside.count {
                failure := Script_Fs.move(output, aside);
                if Script_Fs.failed(failure) return Script_Fs.describe(failure);
            }
        }
    }

    failure := Script_Fs.move(next, output, overwrite = true);
    if !Script_Fs.failed(failure) return "";

    if aside.count Script_Fs.move(aside, output);

    return Script_Fs.describe(failure);
}

// Reports a finished build. A success moves the new executable into place and asks for a reload.
finish_script_build :: (ed: *Editor, succeeded: bool) {
    s := *ed.scripts;
    text := cast(string) s.text;
    errors := parse_script_errors(text, s.project);

    for *s.errors free_script_error(it);

    s.errors.count = 0;
    for errors array_add(*s.errors, it);

    array_free(errors);
    s.errors_rev += 1;

    if s.hot.building >= 0 {
        finish_hot_build(ed, succeeded);
        return;
    }

    if succeeded {
        failure := install_script_build(scripts_next(ed), scripts_output(ed));

        if failure.count {
            set_script_errors(ed, "", tprint("cannot move the build into place: %", failure));
            succeeded = false;
        }
    }

    if !succeeded {
        if !s.errors.count set_script_errors(ed, "", tprint("the build failed:\n%", text));

        s.state = .FAILED;
        s.failed_stamp = s.building_stamp;
        log("Scripts: the build failed with % error%", s.errors.count, ifx s.errors.count == 1 then "" else "s", level = .ERROR);
        for s.errors log("%", script_error_text(it), level = .ERROR);

        bump_structure(ed);

        return;
    }

    log("Scripts: built; reloading");
    s.failed_stamp = 0;
    request_reload(ed);
}

// Saves the editor's state and asks the app to end, so `run_editor` restarts into the new build.
// Play stops first: the reload keeps the edit view's scene.
request_reload :: (ed: *Editor) -> bool {
    if is_playing(ed) editor_stop(ed);

    if !save_reload_state(ed, reload_state_path(ed)) {
        log("Scripts: cannot save the editor's state to %", reload_state_path(ed), level = .ERROR);
        return false;
    }

    ed.scripts.restart = true;
    if ed.ui ed.ui.quit = true;

    return true;
}

// The compile errors in a build's output, from lines `path:line:column: error...: message`. Paths
// inside `project` are made relative to it. The strings are owned by the result's items.
//
// ```jai
// errors := parse_script_errors("/p/scripts/a.jai:3:7: error[type-mismatch]: no\n    code\n", "/p");
// assert(errors.count == 1 && errors[0].file == "scripts/a.jai" && errors[0].line == 3 && errors[0].message == "no");
// ```
parse_script_errors :: (text: string, project: string) -> [..] Script_Error {
    result: [..] Script_Error;
    rest := text;

    while rest.count {
        line := rest;
        newline := find_index_from_left(rest, #char "\n");

        if newline >= 0 {
            line = slice(rest, 0, newline);
            rest = slice(rest, newline + 1, rest.count - newline - 1);
        } else {
            rest = "";
        }

        error, ok := parse_error_line(line, project);
        if ok array_add(*result, error);
    }

    return result;
}

// A compile error as one line: `scripts/a.jai:3:7: message`.
script_error_text :: (error: Script_Error) -> string {
    if !error.file.count return error.message;
    return tprint("%:%:%: %", error.file, error.line, error.column, error.message);
}

// Releases an error's strings.
free_script_error :: (error: *Script_Error) {
    Basic.free(error.file.data);
    Basic.free(error.message.data);
    error.* = .{};
}

// Releases what the scripts state holds (`close_editor` calls it).
free_editor_scripts :: (ed: *Editor) {
    s := *ed.scripts;
    if s.building {
        Script_Process.kill_process(*s.process);
        Script_Process.deinit(*s.process);
    }

    for *s.errors free_script_error(it);

    free_editor_hot(ed);
    array_free(s.errors);
    array_free(s.text);
    Basic.free(s.project.data);
    Basic.free(s.pending.data);
    free(*s.name_edit);
    s.* = .{};
}

// --- New Script ---

// The file a new script would get for this component name ("Health" -> "scripts/health.jai"),
// relative to the project; "" when the name is not a valid struct name.
script_file_for :: (name: string) -> string {
    if !is_script_name(name) return "";

    builder: String_Builder;

    append(*builder, "scripts/");

    for name {
        lower := it;

        if it >= #char "A" && it <= #char "Z" {
            if it_index > 0 && name[it_index - 1] != #char "_" append(*builder, "_");
            lower = it + (#char "a" - #char "A");
        }

        append(*builder, lower);
    }

    append(*builder, ".jai");

    return builder_to_string(*builder,, temp);
}

// Whether `name` can name a script's struct: letters, digits and `_`, starting with a capital.
is_script_name :: (name: string) -> bool {
    if !name.count || name[0] < #char "A" || name[0] > #char "Z" return false;

    for name {
        letter := (it >= #char "a" && it <= #char "z") || (it >= #char "A" && it <= #char "Z");
        digit := it >= #char "0" && it <= #char "9";
        if !letter && !digit && it != #char "_" return false;
    }

    return true;
}

// The text of a new script for component `name`: a commented spinning component with `start` and
// `update`, ready to edit.
script_source :: (name: string) -> string {
    return replace(SCRIPT_TEMPLATE, "NAME", name);
}

// Writes a new script for component `name` into the project, then builds; once the build is in,
// the Scripts pane offers to add the component to the selection. Returns the file's path
// (temporary), or "" (with a console line) when the name is not valid, the file exists or cannot
// be written.
create_script :: (ed: *Editor, name: string) -> string {
    s := *ed.scripts;
    file := script_file_for(name);

    if !file.count {
        log("Scripts: '%' is not a valid name: use letters, digits and _, starting with a capital (Health, Door_Opener)", name, level = .ERROR);
        return "";
    }

    if !s.project.count {
        log("Scripts: open a project first (--project <folder>)", level = .ERROR);
        return "";
    }

    if find_component(name) {
        log("Scripts: a component named % exists already", name, level = .ERROR);
        return "";
    }

    path := Script_Fs.join(s.project, file);

    if Script_Fs.exists(path) {
        log("Scripts: % exists already", file, level = .ERROR);
        return "";
    }

    Script_Fs.make_dir(Script_Fs.parent(path), parents = true);
    failure := Script_Fs.write_text(path, script_source(name,, temp));

    if Script_Fs.failed(failure) {
        log("Scripts: cannot write %: %", file, Script_Fs.describe(failure), level = .ERROR);
        return "";
    }

    Basic.free(s.pending.data);
    s.pending = copy_string(name);
    log("Scripts: created %", file);

    start_script_build(ed);

    return path;
}

// The script component New Script made, once this program has it; null before.
pending_script :: (ed: *Editor) -> *Component_Info {
    if !ed.scripts.pending.count return null;
    return find_component(ed.scripts.pending);
}

// Adds the pending new script's component to the selected entity, as the Scripts pane's button does.
add_pending_script :: (ed: *Editor) -> bool {
    info := pending_script(ed);
    e := selected_entity(ed);

    if !info || !is_valid(e) return false;

    added := add_component_cmd(ed, e, info);

    Basic.free(ed.scripts.pending.data);
    ed.scripts.pending = "";
    bump_structure(ed);

    return added;
}

// Opens the New Script popup: a name field; Enter creates the script.
ask_script_name :: (ed: *Editor) {
    if !ed.ui return;

    set_contents(*ed.scripts.name_edit, "");
    anchor := UI_Rect.{ ed.ui.size.x / 2 - 180, 36, 360, 0 };
    ed.scripts.name_popup = popup(ed.ui, anchor, ed, build_script_name_popup);
}

// --- Saving and restoring the editor across a reload ---

// Saves what a reload carries to `path`: the scene as text with its entity handles, the assets made by code, the
// scene's path, the selection, the camera, the history that can be kept and the pending new script.
save_reload_state :: (ed: *Editor, path: string) -> bool {
    game := ed.game;
    state: Reload_State;

    preview := timeline_suspend_preview(ed);

    state.scene = scene_to_string(*game.world, *game.assets);
    timeline_resume_preview(ed, preview);

    defer Basic.free(state.scene.data);

    state.entities.allocator = temp;
    for scene_entities(*game.world) array_add(*state.entities, saved(it));

    state.assets = carried_assets(*game.assets);
    state.scene_path = ed.scene_path;
    state.dirty = scene_is_dirty(ed);
    state.pending = ed.scripts.pending;

    state.selection.allocator = temp;
    for ed.selection array_add(*state.selection, saved(it));

    state.primary = saved(ed.primary);

    camera := ed.camera;

    state.camera = .{ camera.position.x, camera.position.y, camera.position.z, camera.yaw, camera.pitch, camera.distance, camera.ortho_size, camera.fov, camera.speed, camera.orthographic };

    state.done.allocator = temp;
    state.undone.allocator = temp;
    for *ed.undo.done array_add(*state.done, save_command(*game.assets, it));
    for *ed.undo.undone array_add(*state.undone, save_command(*game.assets, it));

    text := Json.to_json(state, pretty = true);

    defer Basic.free(text.data);

    return !Script_Fs.failed(Script_Fs.write_text(path, text));
}

// Puts back what `save_reload_state` saved: the scene with the same entity handles, the selection,
// the camera and the history steps whose components kept their layout. Returns false, with the
// editor unchanged, when the file cannot be read.
load_reload_state :: (ed: *Editor, path: string) -> bool {
    text, failure := Script_Fs.read_text(path);
    if Script_Fs.failed(failure) return false;

    defer Basic.free(text.data);

    state, error := Json.from_json(Reload_State, text);
    if error.kind != .NONE {
        log("Scripts: cannot read %: %", path, Json.error_text(error), level = .ERROR);
        return false;
    }

    game := ed.game;
    handles := NewArray(state.entities.count, Entity,, temp);

    for state.entities handles[it_index] = entity_of(it);

    clear_undo(ed);
    restore_carried_assets(*game.assets, state.assets);
    result := load_scene_with_handles(game, state.scene, handles);

    if !result.ok {
        log("Scripts: cannot load the saved scene: %", result.error, level = .ERROR);
        return false;
    }

    if result.warnings log("Scripts: the scene came back with % warnings (renamed or removed fields and components)", result.warnings, level = .WARNING);

    // The history, newest last, as far back as it can be kept.
    keep_commands(*game.assets, *ed.undo.done, state.done);
    keep_commands(*game.assets, *ed.undo.undone, state.undone);

    for *ed.undo.undone it.id = new_step_id(*ed.undo);

    for *ed.undo.done {
        it.id = new_step_id(*ed.undo);
        ed.undo.next_group = max(ed.undo.next_group, it.group + 1);
        ed.undo.next_token = max(ed.undo.next_token, it.merge_token + 1);
    }

    ed.selection.count = 0;
    for state.selection array_add(*ed.selection, entity_of(it));

    ed.primary = entity_of(state.primary);
    ed.selection_rev += 1;

    // Loading should give every entity its old handle; if anything went differently, rewrite the
    // handles by position.
    remap_handles(ed, handles, result.entities);

    set_scene_path(ed, state.scene_path);
    ed.saved_step = ifx state.dirty then new_step_id(*ed.undo) else scene_step(ed);

    c := state.camera;

    ed.camera.position = .{ c.x, c.y, c.z };
    ed.camera.yaw = c.yaw;
    ed.camera.pitch = c.pitch;
    ed.camera.distance = c.distance;
    ed.camera.ortho_size = c.ortho_size;
    ed.camera.fov = c.fov;
    ed.camera.speed = c.speed;
    ed.camera.orthographic = c.orthographic;
    ed.camera.glide = 0;

    Basic.free(ed.scripts.pending.data);
    ed.scripts.pending = copy_string(state.pending);
    if pending_script(ed) log("Scripts: % is ready; add it from the Scripts pane or the Component menu", state.pending);

    after_scene_change(ed, true);

    return true;
}

// Loads a scene into an emptied world so that its entities get exactly `handles`, in file order
// (what play mode's restore does): the free list hands out those slots, lowest first, with their
// generations set one short.
load_scene_with_handles :: (game: *Game, text: string, handles: [] Entity) -> Scene_Load {
    world := *game.world;

    clear(world);

    // Spawning once makes the world's tables, so slots can be added below.
    despawn(world, spawn(world));

    top: u32 = 0;
    for handles top = max(top, it.index + 1);
    while world.records.count < top array_add(*world.records, .{});

    world.free_slots.count = 0;

    for 1..world.records.count {
        index := world.records.count - it;
        wanted := false;

        for handles if it.index == cast(u32) index {
            wanted = true;
            break;
        }

        if !wanted && world.records[index].archetype < 0 array_add(*world.free_slots, cast(u32) index);
    }

    for 1..handles.count {
        handle := handles[handles.count - it];
        world.records[handle.index].generation = handle.generation - 1;
        array_add(*world.free_slots, handle.index);
    }

    return load_scene(game, text);
}

// A layout fingerprint of a component: its size and its members' names, offsets and sizes. Undo
// steps on a component are kept across a reload only while this stays the same.
component_layout :: (info: *Component_Info) -> u64 {
    hash: u64 = 0xcbf2_9ce4_8422_2325;

    mix :: (hash: *u64, value: u64) {
        for 0..7 {
            hash.* ^= (value >> cast(u64) (it * 8)) & 0xff;
            hash.* *= 0x100_0000_01b3;
        }
    }

    mix(*hash, cast(u64) info.size);

    for member: info.info.members {
        for cast([] u8) member.name mix(*hash, it);
        mix(*hash, cast(u64) member.offset_in_bytes);
        mix(*hash, cast(u64) member.type.runtime_size);
        mix(*hash, cast(u64) member.type.type);
    }

    return hash;
}

// Replaces the errors with one message that has no place in a file.
set_script_errors :: (ed: *Editor, file: string, message: string) {
    s := *ed.scripts;
    for *s.errors free_script_error(it);

    s.errors.count = 0;
    array_add(*s.errors, .{ file = copy_string(file), message = copy_string(message) });
    s.errors_rev += 1;
}

#scope_file

EDITOR_DIR :: #filepath;

// What a reload carries over, as JSON.
Reload_State :: struct {
    scene: string;
    entities: [..] Saved_Entity;
    scene_path: string;
    dirty: bool;
    pending: string;
    selection: [..] Saved_Entity;
    primary: Saved_Entity;
    camera: Saved_Camera;
    done: [..] Saved_Command;
    undone: [..] Saved_Command;
    assets: [..] Carried_Asset; // those made by code: the scene and the history name them
}

Saved_Entity :: struct {
    index: u32;
    generation: u32;
}

Saved_Camera :: struct {
    x, y, z: float;
    yaw: float;
    pitch: float;
    distance: float;
    ortho_size: float;
    fov: float;
    speed: float;
    orthographic: bool;
}

// A history step with its component named rather than numbered, and its bytes as hex.
Saved_Command :: struct {
    kind: s32;
    keepable: bool; // false: it pointed into this program's memory (a raw struct)
    label: string;
    group: u64;
    entity: Saved_Entity;
    component: string;
    layout: u64;
    offset: s64;
    before: string;
    after: string;
    before_texts: [..] Component_Text; // the strings and assets `before` points at
    after_texts: [..] Component_Text;
    merge_token: u64;
    list: [..] Saved_Entity;
    text: string;
    exists_after: bool;
    parent: Saved_Entity;
    parent_after: Saved_Entity;
    local_before: string;
    local_after: string;
    has_transform: bool;
}

saved :: (e: Entity) -> Saved_Entity {
    return .{ e.index, e.generation };
}

entity_of :: (e: Saved_Entity) -> Entity {
    return .{ e.index, e.generation };
}

save_command :: (assets: *Assets, command: *Command) -> Saved_Command {
    result: Saved_Command;
    result.kind = cast(s32) command.kind;
    result.keepable = command.raw == null && !command.layout; // arrays do not survive the process
    result.label = command.label;
    result.group = command.group;
    result.entity = saved(command.entity);
    result.offset = command.offset;
    result.merge_token = command.merge_token;
    result.text = command.text;
    result.exists_after = command.exists_after;
    result.parent = saved(command.parent);
    result.parent_after = saved(command.parent_after);
    result.local_before = hex(bytes_of(*command.local_before));
    result.local_after = hex(bytes_of(*command.local_after));
    result.has_transform = command.has_transform;

    result.list.allocator = temp;
    for command.list array_add(*result.list, saved(it));

    if uses_component(command.kind) && command.raw == null && command.component >= 0 && command.component < component_registry.count {
        info := *component_registry[command.component];

        result.component = info.name;
        result.layout = component_layout(info);

        // The bytes hold pointers into this program: what they point at goes beside them, by value.
        before := array_copy(command.before,, temp);
        after := array_copy(command.after,, temp);
        before_texts, before_ok := detach_component_bytes(assets, info, command.offset, before);
        after_texts, after_ok := detach_component_bytes(assets, info, command.offset, after);

        result.keepable = result.keepable && before_ok && after_ok;
        result.before = hex(before);
        result.after = hex(after);
        result.before_texts = before_texts;
        result.after_texts = after_texts;
    }

    return result;
}

// Rebuilds `commands` from saved steps (oldest first), keeping only those after the newest one
// that cannot be kept: a step depends on the ones before it.
keep_commands :: (assets: *Assets, commands: *[..] Command, saved_list: [] Saved_Command) {
    first := 0;

    for saved_list {
        _, ok := restore_command(assets, it, check_only = true);
        if !ok first = it_index + 1;
    }

    for index: first..saved_list.count - 1 {
        command, ok := restore_command(assets, saved_list[index], check_only = false);
        if ok array_add(commands, command);
    }
}

// Rebuilds one command from a saved step; false when it no longer fits the components.
// With `check_only`, nothing is allocated: only the answer matters.
restore_command :: (assets: *Assets, s: Saved_Command, check_only: bool) -> Command, bool {
    command: Command;
    kind := cast(Command_Kind) s.kind;

    if !s.keepable return command, false;

    info: *Component_Info;

    if uses_component(kind) {
        info = find_component(s.component);
        if !info || component_layout(info) != s.layout return command, false;
    }

    local_before, ok1 := unhex_into(s.local_before, size_of(Transform));
    local_after, ok2 := unhex_into(s.local_after, size_of(Transform));

    if !ok1 || !ok2 return command, false;
    if check_only return command, true;

    command.kind = kind;
    command.label = copy_string(s.label);
    command.group = s.group;
    command.entity = entity_of(s.entity);
    if info command.component = info.id;

    command.offset = s.offset;
    command.before = unhex(s.before);
    command.after = unhex(s.after);

    if info {
        attach_component_bytes(assets, info, command.offset, command.before, s.before_texts);
        attach_component_bytes(assets, info, command.offset, command.after, s.after_texts);
    }

    command.merge_token = s.merge_token;
    for s.list array_add(*command.list, entity_of(it));

    command.text = copy_string(s.text);
    command.exists_after = s.exists_after;
    command.parent = entity_of(s.parent);
    command.parent_after = entity_of(s.parent_after);
    memcpy(*command.local_before, local_before.data, size_of(Transform));
    memcpy(*command.local_after, local_after.data, size_of(Transform));
    command.has_transform = s.has_transform;

    return command, true;
}

bytes_of :: (value: *$T) -> [] u8 {
    result: [] u8;
    result.data = cast(*u8) value;
    result.count = size_of(T);
    return result;
}

hex :: (bytes: [] u8) -> string {
    digits :: "0123456789abcdef";
    result := alloc_string(bytes.count * 2,, temp);

    for bytes {
        result[it_index * 2] = digits[it >> 4];
        result[it_index * 2 + 1] = digits[it & 0xf];
    }

    return result;
}

unhex :: (text: string) -> [..] u8 {
    result: [..] u8;
    bytes, ok := unhex_into(text, text.count / 2);
    if ok for bytes array_add(*result, it);
    return result;
}

// The bytes of `text` (hex), in temporary storage; false unless it holds exactly `count` bytes.
unhex_into :: (text: string, count: s64) -> [] u8, bool {
    if text.count != count * 2 return .[], false;

    value :: (c: u8) -> s32 {
        if c >= #char "0" && c <= #char "9" return c - #char "0";
        if c >= #char "a" && c <= #char "f" return c - #char "a" + 10;
        return -1;
    }

    result := NewArray(count, u8,, temp);

    for 0..count - 1 {
        high := value(text[it * 2]);
        low := value(text[it * 2 + 1]);
        if high < 0 || low < 0 return .[], false;
        result[it] = cast(u8) (high * 16 + low);
    }

    return result, true;
}

// One line of compiler output as an error: `path:line:column: error...: message`.
parse_error_line :: (line: string, project: string) -> Script_Error, bool {
    error: Script_Error;

    marker := find_index_from_left(line, ": error");

    if marker < 0 return error, false;

    location := slice(line, 0, marker);
    after := slice(line, marker + 7, line.count - marker - 7);

    // `[code]: message` or `: message`
    colon := find_index_from_left(after, ": ");

    if colon < 0 return error, false;

    message := slice(after, colon + 2, after.count - colon - 2);

    // The location ends in `:line:column`.
    second := find_index_from_right(location, #char ":");

    if second < 0 return error, false;

    first := find_index_from_right(slice(location, 0, second), #char ":");
    if first < 0 return error, false;

    line_number, ok1 := string_to_int(slice(location, first + 1, second - first - 1));
    column, ok2 := string_to_int(slice(location, second + 1, location.count - second - 1));

    if !ok1 || !ok2 return error, false;

    file := slice(location, 0, first);

    // Either separator and any spelling of the folder, as the compiler's messages and the project path may differ on Windows.
    if project.count && file.count && Script_Fs.is_within(file, project) {
        relative, ok := Script_Fs.relative_to(file, project);

        if ok file = relative;
    }

    error.file = copy_string(file);
    error.line = cast(s32) line_number;
    error.column = cast(s32) column;
    error.message = copy_string(message);

    return error, true;
}

build_script_name_popup :: (ed: *Editor) {
    for column(.{ gap = 8, padding = 12, width = 360 }) {
        for row(.{ gap = 6, align = .CENTER }) {
            icon(.SCRIPT, .{ size = theme().control_size, color = theme().accent });
            label("New script");
        }

        label("The component's name, such as Health or Door_Opener.", .{ muted = true, size = small_size() });

        field := text_field(*ed.scripts.name_edit, .{ font = .SANS, placeholder = "Name", on_submit = handler(ed, script_name_confirmed) });

        focus_node(ed.ui, field);

        for row(.{ gap = 6 }) {
            spacer();
            button("Cancel", .{ variant = .SUBTLE, on_click = handler(ed, (ed: *Editor) {
                close_popup(ed.scripts.name_popup);
            }) });
            button("Create", .{ variant = .PRIMARY, on_click = handler(ed, script_name_confirmed) });
        }
    }
}

script_name_confirmed :: (ed: *Editor) {
    name := copy_string(trim(contents(*ed.scripts.name_edit)),, temp);
    close_popup(ed.scripts.name_popup);
    if name.count create_script(ed, name);
}

SCRIPT_TEMPLATE :: #string END
// NAME: a script component. Add it to an entity from the Component menu or the Scripts pane.
//
// A script is ordinary Jai. A struct noted @Script is a component: its fields show in the
// inspector (notes such as @Range work as on any component) and are saved with the scene.
// `start` and `update` are found by their names; their first argument says which component they
// belong to. The Engine, Engine_Math, Linear, Basic and Math modules are already in scope.

NAME :: struct @Script {
    speed: float = 90; @Range(-720,720) // degrees per second
    axis: Vec3 = .{ 0, 1, 0 };
}

// Runs once for each entity with a NAME, before its first update in play mode.
start :: (self: *NAME, entity: Entity, game: *Game) {
}

// Runs every frame in play mode. Note the struct @EditMode as well to run it in the editor too.
update :: (self: *NAME, entity: Entity, game: *Game, dt: float) {
    t := transform(game, entity);
    if !t return;

    angle := self.speed * dt * PI / 180;
    t.rotation = normalize_or(quat_axis_angle(normalize_or_zero(self.axis), angle) * t.rotation, Quat.IDENTITY);
}
END

#load "../modules/Script_Build/files.jai";

Script_Process :: #import "Process";
Script_Fs :: #import "Extensions/File";
Script_File :: #import "File";
Json :: #import "Extensions/Json";
Sys :: #import "Extensions/System";
Native_Sys :: #import "System";
Compiler :: #import "Compiler";
