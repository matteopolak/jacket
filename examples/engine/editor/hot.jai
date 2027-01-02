// Hot reload in the editor: the project's `scripts/` (game code) and `editor/` (editor plugins) are built into shared
// libraries and swapped into the running editor, with no restart. The editor must be a program built without the
// project's scripts (`main.jai`, started with `--hot-reload`), or the program and the library would both declare the
// same components.
//
// A file watcher tells the editor a `.jai` file under one of the two folders changed. If the folder's sources differ from
// the ones its loaded library was built from, `jaic hot_build.jai` builds a library in the background; when it succeeds
// `reload_library` (modules/Engine/hot.jai) swaps it in, between frames. The console says what happened and the Scripts
// pane shows the status. Component data carries over by field name; if some field changed type incompatibly the play
// session restarts. Undo steps that touch a component whose layout changed are dropped, with the steps before them; so are steps
// that edit a struct inside the library that went.

Hot_Watch :: #import "File_Watcher";

// The two places a library lives: a slot name for `reload_library` and the project folder it is built from.
Hot_Spec :: struct {
    name: string;
    folder: string;
}

HOT_SPECS :: Hot_Spec.[.{ "scripts", "scripts" }, .{ "editor", "editor" }];

// The editor's hot reload state, in `Editor_Scripts.hot`.
Editor_Hot :: struct {
    enabled: bool;
    watcher: Hot_Watch.File_Watcher(Editor);
    watching: [2] bool; // the slot's folder exists and is watched
    changed: [2] bool; // a `.jai` file under the folder changed since the editor last looked
    loaded: [2] u64; // `sources_stamp` of the library loaded in the slot; 0 for none
    failed: [2] u64; // the stamp of the build that failed last: it is not tried again until the sources change
    paths: [2] string; // the library file loaded in each slot (owned), removed when it is replaced
    building: s32 = -1; // the slot being built, -1 for none
    building_stamp: u64;
    library: string; // where the running build writes (owned)
    serial: s32;
    checked_frame: s64;
    status: Hot_Reload_Status;
    message: string; // the last result, one line (owned)
    reloads: s64;
    waiting: bool; // a swap of the editor slot waits one frame for the plugins' widgets to go
    waiting_slot: s32;
    waiting_unload: bool; // the swap is an unload
    waiting_path: string; // the library to load (owned)
    waiting_stamp: u64;
}

// Starts watching the project's folders: from now on a change to a script or a plugin is built and swapped in.
// Call it after `open_project`. Returns false when there is no project or the watcher cannot start.
enable_hot_reload :: (ed: *Editor) -> bool {
    s := *ed.scripts;
    h := *s.hot;

    if h.enabled return true;

    if !s.project.count {
        log("Hot reload: open a project first (--project <folder>)", level = .WARNING);
        return false;
    }

    if !Hot_Watch.init(*h.watcher, hot_file_changed, ed, merge_window_seconds = 0.05) {
        log("Hot reload: cannot watch the project's folders", level = .ERROR);
        return false;
    }

    h.enabled = true;
    h.building = -1;
    watch_hot_folders(ed);

    // Whatever is there now is new to this program: load it.
    for *h.changed it.* = true;

    log("Hot reload: watching %", s.project);
    set_hot_status(ed, .NONE, "waiting for changes");

    return true;
}

// Releases the watcher and what the hot reload state owns.
free_editor_hot :: (ed: *Editor) {
    h := *ed.scripts.hot;

    if h.enabled Hot_Watch.deinit(*h.watcher);

    for *h.paths Basic.free(it.data);

    Basic.free(h.waiting_path.data);

    Basic.free(h.library.data);
    Basic.free(h.message.data);
    h.* = .{};
}

// Runs every frame in hot reload: follows a running build, listens to the watcher and starts a build for a folder
// whose sources changed.
hot_tick :: (ed: *Editor) {
    s := *ed.scripts;
    h := *s.hot;

    if s.building {
        poll_script_build(ed);
        return;
    }

    if h.waiting {
        finish_waiting_swap(ed);
        return;
    }

    Hot_Watch.process_changes(*h.watcher);

    // A folder made after the editor started is picked up a little later.
    if ed.frames - h.checked_frame >= 60 {
        h.checked_frame = ed.frames;
        watch_hot_folders(ed);
    }

    for spec, slot: HOT_SPECS {
        if !h.changed[slot] continue;

        h.changed[slot] = false;

        stamp := sources_stamp(s.project, spec.folder);

        // No files left: the library goes, if there is one (0 is also what a slot that never failed has in `failed`).
        if stamp == 0 {
            if !h.loaded[slot] continue;

            if wait_for_plugin_widgets(ed, cast(s32) slot, "", 0, true) break;

            unload_hot_slot(ed, cast(s32) slot);
            continue;
        }

        if stamp == h.loaded[slot] || stamp == h.failed[slot] continue;

        start_hot_build(ed, cast(s32) slot, stamp);
        break;
    }
}

// The libraries' files: `<project>/.build/hot/<slot>-<n>.<suffix>`.
hot_library_path :: (ed: *Editor, slot: s32) -> string {
    h := *ed.scripts.hot;

    #if OS == .WINDOWS suffix := "dll";
    else #if OS == .MACOS suffix := "dylib";
    else suffix := "so";

    return Script_Fs.join(Script_Fs.join(scripts_build_dir(ed), "hot"), tprint("%-%.%", HOT_SPECS[slot].name, h.serial, suffix));
}

// Starts building the library of one slot in the background; `poll_script_build` follows it.
start_hot_build :: (ed: *Editor, slot: s32, stamp: u64) -> bool {
    s := *ed.scripts;
    h := *s.hot;

    h.serial += 1;

    output := hot_library_path(ed, slot);

    Script_Fs.make_dir(Script_Fs.parent(output), parents = true);

    build_file := ifx s.build_file.count then s.build_file else tprint("%/hot_build.jai", HOT_EDITOR_DIR);
    jaic, compiler_environment, problem := script_compiler(s.ignore_compiler_variables);

    if problem.count {
        set_script_errors(ed, "", problem);
        s.state = .FAILED;
        h.failed[slot] = stamp;
        set_hot_status(ed, .FAILED, problem);
        bump_structure(ed);

        return false;
    }

    s.text.count = 0;
    s.process = .{};

    if !Sys.start_process(*s.process, jaic, build_file, "-no_color", "-", s.project, HOT_SPECS[slot].folder, output, working_directory = s.project, capture_and_return_output = true, environment = compiler_environment) {
        set_script_errors(ed, "", tprint("cannot start the compiler '%'", jaic));
        s.state = .FAILED;
        h.failed[slot] = stamp;
        set_hot_status(ed, .FAILED, tprint("cannot start the compiler '%'", jaic));
        bump_structure(ed);

        return false;
    }

    Basic.free(h.library.data);

    h.library = copy_string(output);
    h.building = slot;
    h.building_stamp = stamp;
    s.building = true;
    s.state = .BUILDING;
    log("Hot reload: building %", HOT_SPECS[slot].folder);
    bump_structure(ed);

    return true;
}

// A hot build ended (`finish_script_build` calls this once it has parsed the errors).
finish_hot_build :: (ed: *Editor, succeeded: bool) {
    s := *ed.scripts;
    h := *s.hot;
    slot := h.building;

    h.building = -1;

    if !succeeded {
        h.failed[slot] = h.building_stamp;
        s.state = .FAILED;

        if !s.errors.count set_script_errors(ed, "", tprint("the build failed:\n%", cast(string) s.text));

        set_hot_status(ed, .FAILED, tprint("the % build failed with % error%", HOT_SPECS[slot].folder, s.errors.count, ifx s.errors.count == 1 then "" else "s"));
        log("Hot reload: %", h.message, level = .ERROR);
        for s.errors log("%", script_error_text(it), level = .ERROR);

        bump_structure(ed);

        return;
    }

    h.failed[slot] = 0;

    if wait_for_plugin_widgets(ed, slot, h.library, h.building_stamp, false) return;

    swap_in_library(ed, slot, h.library, h.building_stamp);
}

// Plugin widgets hold procedures of the library that built them (the library carries its own copy of the UI), so they
// must be gone before that library is unloaded. For the editor's slot, when plugins have widgets showing, this takes the
// plugins' widgets out now and leaves the swap to the next frame, which runs after the UI has built the panes empty.
// Returns whether the swap waits.
wait_for_plugin_widgets :: (ed: *Editor, slot: s32, path: string, stamp: u64, unload: bool) -> bool {
    h := *ed.scripts.hot;

    if HOT_SPECS[slot].name != "editor" || !ed.ui || !has_plugin_widgets(ed) return false;

    quiet_plugins(ed, true);

    Basic.free(h.waiting_path.data);

    h.waiting = true;
    h.waiting_slot = slot;
    h.waiting_unload = unload;
    h.waiting_path = copy_string(path);
    h.waiting_stamp = stamp;

    return true;
}

// The swap that waited: the widgets are gone, so the library can be replaced.
finish_waiting_swap :: (ed: *Editor) {
    h := *ed.scripts.hot;

    h.waiting = false;

    if h.waiting_unload unload_hot_slot(ed, h.waiting_slot);
    else swap_in_library(ed, h.waiting_slot, h.waiting_path, h.waiting_stamp);

    quiet_plugins(ed, false);
}

// What a component's layout was before a reload: to tell, after it, which ones changed.
Hot_Layout :: struct {
    id: s32;
    layout: u64;
}

// Loads the library at `path` into the slot's place in the running editor, between frames.
swap_in_library :: (ed: *Editor, slot: s32, path: string, stamp: u64) {
    s := *ed.scripts;
    h := *s.hot;
    game := ed.game;

    before: [..] Hot_Layout;
    before.allocator = temp;

    for component_registry if it.owner && !it.retired array_add(*before, .{ it.id, component_layout(*component_registry[it_index]) });

    going := leave_library(ed, HOT_SPECS[slot].name);

    result := reload_library(game, HOT_SPECS[slot].name, path);

    if result.status == .FAILED {
        s.state = .FAILED;
        h.failed[slot] = stamp;
        set_hot_status(ed, .FAILED, result.message);
        log("Hot reload: %", result.message, level = .ERROR);
        Script_Fs.erase(path);
        bump_structure(ed);

        return;
    }

    // The library that was replaced is unloaded: its file can go.
    if h.paths[slot].count {
        Script_Fs.erase(h.paths[slot]);
        Basic.free(h.paths[slot].data);
    }

    h.paths[slot] = copy_string(path);
    h.loaded[slot] = stamp;
    h.reloads += 1;
    s.state = .UP_TO_DATE;

    for result.notes log("Hot reload: %", it, level = .INFO);

    drop_steps(ed, going);
    forget_undo_after_reload(ed, before);
    sync_plugin_panes(ed);

    if result.status == .RESTART_NEEDED {
        set_hot_status(ed, .RESTART_NEEDED, tprint("reloaded %: restarted the play session, a field changed its type", HOT_SPECS[slot].name));
        log("Hot reload: %", h.message, level = .WARNING);
        restart_play_session(ed);
    } else {
        set_hot_status(ed, .RELOADED, result.message);
        log("Hot reload: %", h.message);
    }

    bump_structure(ed);
}

// Every file of a folder is gone: the slot's library goes with them.
unload_hot_slot :: (ed: *Editor, slot: s32) {
    h := *ed.scripts.hot;
    before: [..] Hot_Layout;
    before.allocator = temp;

    for component_registry if it.owner && !it.retired array_add(*before, .{ it.id, component_layout(*component_registry[it_index]) });

    going := leave_library(ed, HOT_SPECS[slot].name);

    result := unload_library(ed.game, HOT_SPECS[slot].name);

    if result.status == .FAILED return;

    if h.paths[slot].count {
        Script_Fs.erase(h.paths[slot]);
        Basic.free(h.paths[slot].data);
        h.paths[slot] = "";
    }

    h.loaded[slot] = 0;
    drop_steps(ed, going);
    forget_undo_after_reload(ed, before);
    sync_plugin_panes(ed);
    set_hot_status(ed, .RELOADED, result.message);
    log("Hot reload: %", h.message);
    bump_structure(ed);
}

// Stops the play session and starts it again from the scene as it was.
restart_play_session :: (ed: *Editor) {
    if ed.game.state == .EDITING return;

    editor_stop(ed);
    editor_play(ed);
}

// What the history and the clipboard hold of the slot's library: component bytes are made to outlive it, and the
// steps on structs that are in it (a plugin's own settings) are returned, to be dropped once it is gone.
leave_library :: (ed: *Editor, slot_name: string) -> [..] u64 {
    keep :: (ed: *Editor, slot_name: string, command: *Command, going: *[..] u64) {
        if command.raw {
            if hot_library_holds(ed.game, slot_name, command.raw) array_add(going, command.id);
            return;
        }

        if !uses_component(command.kind) return;

        info := component_registry[command.component];

        keep_component_memory(ed.game, slot_name, *info, command.offset, command.before);
        keep_component_memory(ed.game, slot_name, *info, command.offset, command.after);
    }

    going: [..] u64;
    going.allocator = temp;

    for *ed.undo.done keep(ed, slot_name, it, *going);
    for *ed.undo.undone keep(ed, slot_name, it, *going);

    clipboard := *inspector_state.clipboard;

    if clipboard.component >= 0 {
        info := component_registry[clipboard.component];
        keep_component_memory(ed.game, slot_name, *info, 0, clipboard.bytes);
    }

    return going;
}

// Removes the steps with these ids: they edit structs that no longer exist, and nothing else depends on them.
drop_steps :: (ed: *Editor, ids: [] u64) {
    if !ids.count return;

    drop :: (steps: *[..] Command, ids: [] u64) -> s64 {
        kept := 0;
        dropped := 0;

        for *command: steps.* {
            gone := false;

            for id: ids if id == command.id gone = true;

            if gone {
                free_command(command);
                dropped += 1;
                continue;
            }

            steps.*[kept] = command.*;
            kept += 1;
        }

        steps.count = kept;

        return dropped;
    }

    dropped := drop(*ed.undo.done, ids);

    drop(*ed.undo.undone, ids);

    if dropped {
        ed.undo_mark = max(ed.undo_mark - dropped, 0);
        ed.saved_step = new_step_id(*ed.undo); // no step has it: the scene is not as saved
    }
}

// Drops the undo steps that touch a component whose layout changed, and the steps before them: their saved bytes are
// the old layout's.
forget_undo_after_reload :: (ed: *Editor, before: [] Hot_Layout) {
    changed: [..] s32;
    changed.allocator = temp;

    for before {
        info := *component_registry[it.id];
        if info.retired || component_layout(info) != it.layout array_add(*changed, it.id);
    }

    if !changed.count return;

    // A copied component of the old layout cannot be pasted into the new one.
    for changed if it == inspector_state.clipboard.component inspector_state.clipboard.component = -1;

    dropped := drop_steps_touching(*ed.undo.done, changed);

    drop_steps_touching(*ed.undo.undone, changed);

    if dropped {
        ed.undo_mark = max(ed.undo_mark - dropped, 0);
        ed.saved_step = new_step_id(*ed.undo); // no step has it: the scene is not as saved
    }
}

// Removes the steps up to and including the last one that edits a component in `ids`; returns how many.
drop_steps_touching :: (steps: *[..] Command, ids: [] s32) -> s64 {
    last := -1;

    for command, index: steps.* {
        if !uses_component(command.kind) continue;

        for id: ids if id == command.component last = index;
    }

    if last < 0 return 0;

    for 0..last free_command(*steps.*[it]);

    removed := last + 1;

    for index: 0..steps.count - removed - 1 steps.*[index] = steps.*[index + removed];

    steps.count -= removed;

    return removed;
}

// A short sentence for the Scripts pane.
hot_status_text :: (ed: *Editor) -> string {
    h := *ed.scripts.hot;

    if h.building >= 0 return tprint("Hot reload: building %…", HOT_SPECS[h.building].folder);

    return tprint("Hot reload: %", h.message);
}

// The watcher's callback: remembers which folder a `.jai` file changed in.
hot_file_changed :: (watcher: *Hot_Watch.File_Watcher(Editor), change: *Hot_Watch.File_Change, ed: *Editor) {
    if !ends_with(change.full_path, ".jai") return;

    s := *ed.scripts;

    for spec, slot: HOT_SPECS {
        if contains(change.full_path, tprint("/%/", spec.folder)) s.hot.changed[slot] = true;
    }
}

#scope_file

HOT_EDITOR_DIR :: #filepath;

Script_Process :: #import "Process";
Script_Fs :: #import "Extensions/File";
Sys :: #import "Extensions/System";

// Watches the folders that exist and are not watched yet.
watch_hot_folders :: (ed: *Editor) {
    s := *ed.scripts;
    h := *s.hot;

    for spec, slot: HOT_SPECS {
        if h.watching[slot] continue;

        folder := Script_Fs.join(s.project, spec.folder);

        if !Script_Fs.is_directory(folder) continue;

        if Hot_Watch.add_directories(*h.watcher, folder) {
            h.watching[slot] = true;
            h.changed[slot] = true;
        }
    }
}

set_hot_status :: (ed: *Editor, status: Hot_Reload_Status, message: string) {
    h := *ed.scripts.hot;

    h.status = status;

    Basic.free(h.message.data);
    h.message = copy_string(message);
}
