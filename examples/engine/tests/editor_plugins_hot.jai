// Editor plugins as a library: the project's `editor/` folder is built with `jaic` into a shared library (the editor's own
// `hot_build.jai` and `plugin_root.jai`), loaded into an editor with a headless UI, changed and swapped. What a reloaded
// library no longer declares disappears; a pane keeps its place in the dock and its state. The tests count what
// happened (entries, entities, builds); they never wait.

#import "Basic";
#import "Extensions/Linear";
#import "String";
#import "Extensions/Testing";
#import "Extensions/UI";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";
#import,dir "../editor";

Plugin_Hot_Fs :: #import "Extensions/File";

// A project folder with a plugin in `editor/`.
Plugin_Project :: struct {
    dir: Plugin_Hot_Fs.Temp_Dir;
}

// An editor with a headless UI, opened on a project, with hot reload watching it.
Plugin_Hot_Rig :: struct {
    game: *Game;
    ui: UI_State;
    ed: *Editor;
    project: Plugin_Project;
}

plugin_hot_start :: (rig: *Plugin_Hot_Rig, source: string) {
    dir, failure := Plugin_Hot_Fs.make_temp_dir("jacket-plugins-");

    assert(!Plugin_Hot_Fs.failed(failure));
    rig.project.dir = dir;

    write_plugin_source(rig, source);

    rig.game = create_game(.{ window = false, threads = 0 });
    register_builtin_components();

    rig.ui = headless(.{ width = 1400, height = 900 });
    rig.ed = create_editor(rig.game, *rig.ui, null, .{
        layout_path = owned_scratch_path(rig, "layout.json"),
        preferences_path = owned_scratch_path(rig, "preferences.json"),
        theme_dir = scratch_dir(),
        demo_scene = false,
    });

    open_project(rig.ed, dir.path);
    frame_all(*rig.ui);
}

plugin_hot_stop :: (rig: *Plugin_Hot_Rig) {
    close_editor(rig.ed);
    free(*rig.ui);
    destroy_game(rig.game);
    erase_owned_scratch(rig, "layout.json");
    erase_owned_scratch(rig, "preferences.json");
    Plugin_Hot_Fs.remove_temp_dir(*rig.project.dir);
}

write_plugin_source :: (rig: *Plugin_Hot_Rig, source: string) {
    directory := Plugin_Hot_Fs.join(rig.project.dir.path, "editor");

    Plugin_Hot_Fs.make_dir(directory, parents = true);
    assert(!Plugin_Hot_Fs.failed(Plugin_Hot_Fs.write_text(Plugin_Hot_Fs.join(directory, "plugin.jai"), source)));
}

// Starts the build of the editor folder and swaps the library in when it ends.
plugin_hot_settle :: (rig: *Plugin_Hot_Rig) {
    rig.ed.scripts.hot.changed[1] = true;
    hot_tick(rig.ed);
    poll_script_build(rig.ed, wait = true);

    // The swap waits a frame, so the plugins' widgets are gone before their library is. The editor publishes what
    // changed at the end of each of its frames; so does this.
    publish_changes(rig.ed);
    frame_all(*rig.ui);
    hot_tick(rig.ed);
    publish_changes(rig.ed);
    frame_all(*rig.ui);
}

// Starts watching and loads what is there.
plugin_hot_enable :: (rig: *Plugin_Hot_Rig) {
    expect(enable_hot_reload(rig.ed));
    plugin_hot_settle(rig);
}

PLUGIN_V1 :: #string END
Stats_Pane :: struct @Pane("Stats") {
    count: s32;
}

draw :: (pane: *Stats_Pane, ed: *Ed.Editor) {
    UI.label("pane v1");
}

make_one :: (ed: *Ed.Editor) {
    e := Ed.spawn_entity(ed, .BOX);
    Ed.set_name(ed, e, "from v1");
} @Command("Make one") @Shortcut("Ctrl+Alt+J")

drop_me :: (ed: *Ed.Editor) {
    Ed.spawn_entity(ed, .EMPTY);
} @Command

Dab_Tool :: struct @Tool("Dab") {
    dabs: s32;
}

press :: (tool: *Dab_Tool, ed: *Ed.Editor, input: Ed.Tool_Input) {
    tool.dabs += 1;
    Ed.spawn_entity(ed, .SPHERE, input.ray.origin + input.ray.direction * 5);
}

lamp_card :: (light: Light, ed: *Ed.Editor, entity: Entity) -> bool {
    UI.label("lamp card v1");
    return true;
} @Inspector

selection_seen :: (ed: *Ed.Editor) {
    log("selection hook v1");
} @On_Selection_Changed
END

PLUGIN_V2 :: #string END
Stats_Pane :: struct @Pane("Stats") {
    count: s32;
    extra: s32 = 5;
}

draw :: (pane: *Stats_Pane, ed: *Ed.Editor) {
    UI.label("pane v2");
}

make_one :: (ed: *Ed.Editor) {
    e := Ed.spawn_entity(ed, .BOX);
    Ed.set_name(ed, e, "from v2");
} @Command("Make one, again") @Shortcut("Ctrl+Alt+J")

lamp_card :: (light: Light, ed: *Ed.Editor, entity: Entity) -> bool {
    UI.label("lamp card v2");
    return false;
} @Inspector

selection_seen :: (ed: *Ed.Editor) {
    log("selection hook v2");
} @On_Selection_Changed
END

// What a library with a plugin of the wrong shape says.
PLUGIN_WRONG_SHAPE :: #string END
make_one :: (ed: *Ed.Editor, extra: s32) {
} @Command
END

plugin_log_has :: (text: string) -> bool {
    for log_entries if contains(it.text, text) return true;
    return false;
}

editor_plugins_load_from_a_library_and_every_kind_works :: (t: *Test) {
    rig: Plugin_Hot_Rig;

    plugin_hot_start(*rig, PLUGIN_V1);
    defer plugin_hot_stop(*rig);

    ed := rig.ed;

    plugin_hot_enable(*rig);

    expect_equal(ed.scripts.hot.status, Hot_Reload_Status.RELOADED);
    expect_equal(ed.plugins.commands.count, 2);
    expect_equal(ed.plugins.panes.count, 1);
    expect_equal(ed.plugins.tools.count, 1);
    expect_equal(ed.plugins.inspectors.count, 1);
    expect_equal(ed.plugins.hooks.count, 1);

    // A command: the label comes from the note, the procedure's name otherwise, and it is one undo step.
    expect_equal(find_command(ed, "make_one").label, "Make one");
    expect_equal(find_command(ed, "drop_me").label, "Drop me");
    expect(find_command(ed, "make_one").has_shortcut);

    expect(run_command(ed, "make_one"));
    expect(is_valid(find_entity(*rig.game.world, "from v1")));
    expect(undo(ed));
    expect_equal(entity_count(*rig.game.world), 0);

    // A pane: docked, built by the library's draw, with its state kept by the editor.
    expect(dock_is_open(ed.dock, "stats_pane"));
    dock_select(ed.dock, "stats_pane");
    frame_all(*rig.ui);
    expect(find_label(*rig.ui, "pane v1") != null);
    expect(find_label(*rig.ui, "Stats") != null);

    // A tool: a press in the viewport runs the library's code.
    ed.camera = .{ position = .{ 0, 0, 10 }, yaw = 0, pitch = 0, fov = 60, distance = 10 };
    ed.viewport.width = 400;
    ed.viewport.height = 300;

    expect(activate_tool(ed, "dab_tool"));
    viewport_input(ed, .{ kind = .DOWN, x = 200, y = 150, button = .LEFT });
    viewport_input(ed, .{ kind = .UP, x = 200, y = 150, button = .LEFT });
    expect_equal(entity_count(*rig.game.world), 1);
    expect_equal(undo_label(ed), "Dab");
    expect(undo(ed));
    deactivate_tool(ed);

    // An inspector for Light, and a hook for the selection.
    lamp := spawn_with(*rig.game.world, Name.{ intern("lamp") }, Transform.{}, Light.{});

    select_only(ed, lamp);
    expect(plugin_log_has("selection hook v1"));

    dock_select(ed.dock, "inspector");
    frame_all(*rig.ui);
    expect(find_label(*rig.ui, "lamp card v1") != null);
} @test @native_only

editor_plugins_reload_swaps_code_keeps_panes_in_place_and_drops_what_is_gone :: (t: *Test) {
    rig: Plugin_Hot_Rig;

    plugin_hot_start(*rig, PLUGIN_V1);
    defer plugin_hot_stop(*rig);

    ed := rig.ed;

    plugin_hot_enable(*rig);
    expect_equal(ed.plugins.commands.count, 2);

    // The user moves the pane into a window of its own and the pane counts something.
    dock_select(ed.dock, "stats_pane");
    frame_all(*rig.ui);

    window := editor_detach_pane(ed, "stats_pane", 300, 200);

    frame_all(*rig.ui);
    expect(window != Window_Id.{});

    (cast(*s32) find_pane(ed, "stats_pane").state.data).* = 42;
    expect(activate_tool(ed, "dab_tool"));

    before := dock_save(ed.dock);

    defer Basic.free(before.data);

    // A new version: the pane has a new field, the tool and one command are gone.
    write_plugin_source(*rig, PLUGIN_V2);
    plugin_hot_settle(*rig);

    expect_equal(ed.scripts.hot.status, Hot_Reload_Status.RELOADED);
    expect_equal(ed.scripts.hot.reloads, 2);

    // What the library still declares has the new procedures; what it no longer declares is gone.
    expect_equal(ed.plugins.commands.count, 1);
    expect_equal(find_command(ed, "make_one").label, "Make one, again");
    expect(find_command(ed, "drop_me") == null);
    expect_equal(ed.plugins.tools.count, 0);
    expect_equal(active_tool_id(ed), "");

    run_command(ed, "make_one");
    expect(is_valid(find_entity(*rig.game.world, "from v2")));
    expect(undo(ed));

    // The pane stayed where the user put it, with its state: `count` kept its value, `extra` has its default.
    after := dock_save(ed.dock);

    defer Basic.free(after.data);

    expect_equal(after, before);
    expect(dock_window(ed.dock, "stats_pane") != Window_Id.{});

    state := find_pane(ed, "stats_pane").state;

    expect_equal((cast(*s32) state.data).*, 42);
    expect_equal((cast(*s32) (cast(*u8) state.data + 4)).*, 5);

    frame_all(*rig.ui);

    // The pane's window shows the new library's widgets.
    shown := window_ui(*rig.ui, window);

    expect(find_label(shown, "pane v2") != null);
    expect(find_label(shown, "pane v1") == null);

    // The hook and the inspector are the new library's.
    lamp := spawn_with(*rig.game.world, Name.{ intern("lamp") }, Transform.{}, Light.{});

    select_only(ed, lamp);
    expect(plugin_log_has("selection hook v2"));
    expect_equal(ed.plugins.hooks.count, 1);

    dock_select(ed.dock, "inspector");
    frame_all(*rig.ui);
    expect(find_label(*rig.ui, "lamp card v2") != null);

    // The whole folder goes: so do the plugins and the pane.
    Plugin_Hot_Fs.erase(Plugin_Hot_Fs.join(Plugin_Hot_Fs.join(rig.project.dir.path, "editor"), "plugin.jai"));
    plugin_hot_settle(*rig);

    expect_equal(ed.plugins.commands.count, 0);
    expect_equal(ed.plugins.panes.count, 0);
    expect_equal(ed.plugins.inspectors.count, 0);
    expect_equal(ed.plugins.hooks.count, 0);
    expect(!dock_is_open(ed.dock, "stats_pane"));
} @test @native_only

editor_plugins_a_failed_build_keeps_the_running_plugins :: (t: *Test) {
    rig: Plugin_Hot_Rig;

    plugin_hot_start(*rig, PLUGIN_V1);
    defer plugin_hot_stop(*rig);

    ed := rig.ed;

    plugin_hot_enable(*rig);
    expect_equal(ed.plugins.commands.count, 2);

    // A procedure of the wrong shape is reported at its own line, and the old plugins keep running.
    write_plugin_source(*rig, PLUGIN_WRONG_SHAPE);
    plugin_hot_settle(*rig);

    expect_equal(ed.scripts.hot.status, Hot_Reload_Status.FAILED);
    expect(ed.scripts.errors.count > 0);
    expect(contains(script_error_text(ed.scripts.errors[0]), "make_one is noted @Command, so must be (*Editor), returning nothing"));
    expect(contains(ed.scripts.errors[0].file, "plugin.jai"));
    expect_equal(ed.scripts.errors[0].line, 1);

    expect_equal(ed.plugins.commands.count, 2);
    expect(run_command(ed, "make_one"));
    expect(is_valid(find_entity(*rig.game.world, "from v1")));
} @test @native_only

// A library that builds and registers, then disagrees with the program about a component: its attach fails.
PLUGIN_CONFLICT :: #string END
Extra_Pane :: struct @Pane("Extra") {
    seen: s32;
}

draw :: (pane: *Extra_Pane, ed: *Ed.Editor) {
    UI.label("pane extra");
}

make_one :: (ed: *Ed.Editor) {
    Ed.spawn_entity(ed, .BOX);
} @Command("Make one, replaced") @Shortcut("Ctrl+Alt+J")

extra_command :: (ed: *Ed.Editor) {
} @Command

Light :: struct {
    gap: s32;
}

odd_card :: (light: Light, ed: *Ed.Editor, entity: Entity) -> bool {
    return false;
} @Inspector

odd_hook :: (ed: *Ed.Editor) {
    log("selection hook conflict");
} @On_Selection_Changed
END

// What the editor holds of its plugins, to compare before and after a load.
Plugin_Snapshot :: struct {
    commands: [..] string;
    labels: [..] string;
    panes: [..] string;
    tools: [..] string;
    inspectors: s64;
    hooks: s64;
}

plugin_snapshot :: (ed: *Editor) -> Plugin_Snapshot {
    snapshot: Plugin_Snapshot;

    for ed.plugins.commands {
        array_add(*snapshot.commands, it.id);
        array_add(*snapshot.labels, it.label);
    }

    for ed.plugins.panes array_add(*snapshot.panes, it.id);
    for ed.plugins.tools array_add(*snapshot.tools, it.id);

    snapshot.inspectors = ed.plugins.inspectors.count;
    snapshot.hooks = ed.plugins.hooks.count;

    return snapshot;
}

free_snapshot :: (snapshot: *Plugin_Snapshot) {
    array_free(snapshot.commands);
    array_free(snapshot.labels);
    array_free(snapshot.panes);
    array_free(snapshot.tools);
}

expect_same_plugins :: (a: Plugin_Snapshot, b: Plugin_Snapshot) {
    expect_equal(a.commands.count, b.commands.count);
    expect_equal(a.panes.count, b.panes.count);
    expect_equal(a.tools.count, b.tools.count);
    expect_equal(a.inspectors, b.inspectors);
    expect_equal(a.hooks, b.hooks);

    for a.commands expect_equal(it, b.commands[it_index]);
    for a.labels expect_equal(it, b.labels[it_index]);
    for a.panes expect_equal(it, b.panes[it_index]);
    for a.tools expect_equal(it, b.tools[it_index]);
}

editor_plugins_a_failed_attach_leaves_the_editor_as_it_was :: (t: *Test) {
    rig: Plugin_Hot_Rig;

    plugin_hot_start(*rig, PLUGIN_V1);
    defer plugin_hot_stop(*rig);

    ed := rig.ed;

    plugin_hot_enable(*rig);

    before := plugin_snapshot(ed);

    defer free_snapshot(*before);

    // The library builds and registers a command, a pane and a hook; then its component of the program's name is refused.
    write_plugin_source(*rig, PLUGIN_CONFLICT);
    plugin_hot_settle(*rig);

    expect_equal(ed.scripts.hot.status, Hot_Reload_Status.FAILED);
    expect(contains(ed.scripts.hot.message, "Light"));

    // Nothing of the failed library is left and what it replaced is back: the old plugins still run.
    after := plugin_snapshot(ed);

    defer free_snapshot(*after);

    expect_same_plugins(before, after);
    expect(find_command(ed, "extra_command") == null);
    expect(find_pane(ed, "extra_pane") == null);
    expect_equal(find_command(ed, "make_one").label, "Make one");
    expect(find_command(ed, "make_one").has_shortcut);

    expect(run_command(ed, "make_one"));
    expect(is_valid(find_entity(*rig.game.world, "from v1")));
    expect(undo(ed));

    dock_select(ed.dock, "stats_pane");
    frame_all(*rig.ui);
    expect(find_label(*rig.ui, "pane v1") != null);

    lamp := spawn_with(*rig.game.world, Name.{ intern("lamp") }, Transform.{}, Light.{});

    select_only(ed, lamp);
    expect(plugin_log_has("selection hook v1"));
    expect(!plugin_log_has("selection hook conflict"));
} @test @native_only

// --- The showcase's plugins ---

Plugin_Sys :: #import "Extensions/System";

PLUGIN_SHOWCASE :: #run Plugin_Hot_Fs.normalize(tprint("%/../games/showcase", #filepath));

#if OS == .WINDOWS PLUGIN_SUFFIX :: "dll";

else #if OS == .MACOS PLUGIN_SUFFIX :: "dylib";
else PLUGIN_SUFFIX :: "so";

// Builds the showcase's `editor/` folder with the editor's own build file into `output`.
build_showcase_plugins :: (output: string) -> bool {
    jaic := Plugin_Sys.environment_variable("JAIC");

    assert(jaic.count > 0, "JAIC names the compiler this test builds with: run the test with `jacket test`, which sets it");

    result := Plugin_Sys.run(jaic, tprint("%/hot_build.jai", EDITOR_FOLDER), "-no_color", "-", PLUGIN_SHOWCASE, "editor", output);

    defer Plugin_Sys.free_run(*result);

    if !Plugin_Sys.succeeded(result) print("%\n", result.out);

    return Plugin_Sys.succeeded(result);
}

EDITOR_FOLDER :: #run Plugin_Hot_Fs.normalize(tprint("%/../editor", #filepath));

editor_plugins_the_showcase_plugins_work :: (t: *Test) {
    dir, failure := Plugin_Hot_Fs.make_temp_dir("jacket-showcase-plugins-");

    assert(!Plugin_Hot_Fs.failed(failure));
    defer Plugin_Hot_Fs.remove_temp_dir(*dir);

    library := Plugin_Hot_Fs.join(dir.path, tprint("showcase-editor.%", PLUGIN_SUFFIX));

    expect(build_showcase_plugins(library));

    game := create_game(.{ window = false, threads = 0 });

    register_builtin_components();
    defer destroy_game(game);

    ui := headless(.{ width = 1400, height = 900 });

    defer free(*ui);

    ed := create_editor(game, *ui, null, .{
        layout_path = owned_scratch_path(t, "showcase_layout.json"),
        preferences_path = owned_scratch_path(t, "showcase_preferences.json"),
        theme_dir = scratch_dir(),
        demo_scene = false,
    });

    defer close_editor(ed);

    frame_all(*ui);

    result := reload_library(game, "editor", library);

    expect_equal(result.status, Hot_Reload_Status.RELOADED);
    sync_plugin_panes(ed);
    frame_all(*ui);

    expect(find_command(ed, "scatter_selected") != null);
    expect(find_pane(ed, "stats_pane") != null);
    expect(find_tool(ed, "paint_tool") != null);
    expect_equal(ed.plugins.inspectors.count, 1);

    // Scatter selected: six copies of each selected entity, one undo step.
    crate := create_entity(ed, .BOX, .{ 2, 0, 0 });

    clear_undo(ed);
    select_only(ed, crate);

    expect(run_command(ed, "scatter_selected"));
    expect_equal(entity_count(*game.world), 1 + 6);
    expect_equal(selected_entities(ed).count, 6);
    expect_equal(undo_label(ed), "Scatter selected");
    expect(undo(ed));
    expect_equal(entity_count(*game.world), 1);
    expect(!can_undo(ed));

    // The stats pane counts what the scene holds.
    dock_select(ed.dock, "stats_pane");
    frame_all(*ui);
    expect(find_label(*ui, tprint("% entities, % selected", entity_count(*game.world), ed.selection.count)) != null);
    expect(find_label(*ui, "1 meshes, 0 lights") != null);

    // The labels follow the scene without the pane being built again.
    spawn_entity(ed, .POINT_LIGHT);
    editor_frame(ed, 1.0 / 60);
    frame_all(*ui);
    expect(find_label(*ui, "1 meshes, 1 lights") != null);
    expect(undo(ed));

    // The paint tool leaves blobs where a drag touches the ground: a plane under the camera.
    ground := create_entity(ed, .PLANE, .{ 0, 0, 0 });

    set_field(ed, ground, Transform, "scale", Vec3.{ 20, 1, 20 });
    end_plugin_actions(ed);
    clear_undo(ed);

    ed.camera = .{ position = .{ 0, 8, 0.1 }, yaw = 0, pitch = -89, fov = 60, distance = 8 };
    ed.viewport.width = 400;
    ed.viewport.height = 300;

    expect(activate_tool(ed, "paint_tool"));

    before := entity_count(*game.world);

    viewport_input(ed, .{ kind = .DOWN, x = 200, y = 150, button = .LEFT });
    for 1..8 viewport_input(ed, .{ kind = .MOVE, x = 200 + cast(float) it * 25, y = 150 });

    viewport_input(ed, .{ kind = .UP, x = 400, y = 150, button = .LEFT });

    painted := entity_count(*game.world) - before;

    expect(painted >= 2); // spaced blobs along the drag
    expect_equal(undo_label(ed), "Paint");
    expect(undo(ed));
    expect_equal(entity_count(*game.world), before);
    expect(!can_undo(ed));

    // The Light inspector: a preset button changes the colour, one undo step.
    lamp := spawn_with(*game.world, Name.{ intern("lamp") }, Transform.{}, Light.{});

    select_only(ed, lamp);
    dock_select(ed.dock, "inspector");
    frame_all(*ui);

    click(*ui, find_label(*ui, "Warm"));
    frame_all(*ui);
    editor_frame(ed, 1.0 / 60);

    expect(get(*game.world, lamp, Light).color.b < 0.6);
    expect(undo(ed));
    expect(get(*game.world, lamp, Light).color.b > 0.8);
} @test @native_only
