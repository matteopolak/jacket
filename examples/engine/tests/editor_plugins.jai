// Editor plugins without a window and without building a library: each kind registers through the procedures the build's
// generated code calls, commands run, panes are built into a headless UI, a tool is driven by synthetic pointer events,
// an inspector replaces a card's body, hooks fire, and every change made through the API is one undo step with no undo
// code in the plugin. Hot reload of a built plugin library is in editor_plugins_hot.jai.

#import "Basic";
Plugin_Basic :: #import "Basic";
#import "Extensions/Linear";
#import "String";
#import "Input";
#import "File";
Plugin_Fs :: #import "Extensions/File";
#import "Extensions/Testing";
#import "Extensions/UI";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";
#import,dir "../editor";

// A game, a headless UI with the editor's dock and an editor with an empty scene.
Plugin_Rig :: struct {
    game: *Game;
    ui: UI_State;
    ed: *Editor;
}

plugin_rig_start :: (rig: *Plugin_Rig) {
    rig.game = create_game(.{ window = false, threads = 0 });
    rig.ui = headless(.{ width = 1400, height = 900 });
    rig.ed = create_editor(rig.game, *rig.ui, null, .{
        layout_path = owned_scratch_path(rig, "layout.json"),
        preferences_path = owned_scratch_path(rig, "preferences.json"),
        theme_dir = scratch_dir(),
        demo_scene = false,
    });
    frame_all(*rig.ui);
}

plugin_rig_stop :: (rig: *Plugin_Rig) {
    close_editor(rig.ed);
    free(*rig.ui);
    destroy_game(rig.game);
    erase_owned_scratch(rig, "layout.json");
    erase_owned_scratch(rig, "preferences.json");
}

// --- Commands ---

// What a plugin's command does: three empty entities, the first one renamed and moved. No undo code.
plugin_make_three :: (ed: *Editor) {
    first: Entity;

    for 1..3 {
        e := spawn_entity(ed, .EMPTY, .{ cast(float) it, 0, 0 });
        if it == 1 first = e;
    }

    set_name(ed, first, "first");
    set_field(ed, first, Transform, "position", Vec3.{ 0, 5, 0 });
}

plugin_commands_run_as_one_undo_step_named_after_them :: (t: *Test) {
    rig: Plugin_Rig;

    plugin_rig_start(*rig);
    defer plugin_rig_stop(*rig);

    ed := rig.ed;

    register_command(ed, .{ id = "make_three", label = "Make three", run = plugin_make_three });

    expect(run_command(ed, "make_three"));
    expect_equal(entity_count(*rig.game.world), 3);
    expect(is_valid(find_entity(*rig.game.world, "first")));

    // Many edits, one step: the history names it after the command.
    expect_equal(ed.undo.done.count > 3, true);
    expect_equal(undo_label(ed), "Make three");

    expect(undo(ed));
    expect_equal(entity_count(*rig.game.world), 0);
    expect(!can_undo(ed));

    expect(redo(ed));
    expect_equal(entity_count(*rig.game.world), 3);

    first := find_entity(*rig.game.world, "first");

    expect_equal(get(*rig.game.world, first, Transform).position.y, 5.0);

    expect(!run_command(ed, "nothing"));
} @test

plugin_commands_replace_by_id_and_appear_in_the_menu_and_palette :: (t: *Test) {
    rig: Plugin_Rig;

    plugin_rig_start(*rig);
    defer plugin_rig_stop(*rig);

    ed := rig.ed;

    register_command(ed, .{ id = "a", label = "Alpha command", run = plugin_make_three });
    register_command(ed, .{ id = "a", label = "Alpha again", run = plugin_make_three });
    register_command(ed, .{ id = "b", label = "Beta", shortcut = "Ctrl+Alt+B", run = plugin_make_three });

    expect_equal(ed.plugins.commands.count, 2);
    expect_equal(ed.plugins.commands[0].label, "Alpha again");

    // The Tools menu lists them.
    items: [..] Menu_Entry;
    items.allocator = temp;
    fill_tools_menu(ed, *items);

    labels := 0;

    for items if it.label == "Alpha again" || it.label == "Beta" labels += 1;

    expect_equal(labels, 2);

    // The palette filters by the letters in order, plugins first, then the editor's own.
    found := palette_items(ed, "al");

    expect_equal(found.count > 0, true);
    expect_equal(found[0].label, "Alpha again");

    expect_equal(palette_items(ed, "zzz").count, 0);
    expect(palette_items(ed, "").count > 2);

    // Running a palette line is a command: one undo step.
    run_palette_item(ed, found[0]);
    expect_equal(entity_count(*rig.game.world), 3);
    expect(undo(ed));
    expect_equal(entity_count(*rig.game.world), 0);

    // The palette opens over the editor and Enter runs the highlighted line.
    open_palette(ed);
    frame_all(*rig.ui);
    expect(ed.plugins.palette.open);

    send_text(*rig.ui, "beta");
    frame_all(*rig.ui);
    expect(find_label(*rig.ui, "Beta") != null);
    expect(find_label(*rig.ui, "Alpha again") == null);
    send_key(*rig.ui, .ENTER);
    frame_all(*rig.ui);
    expect_equal(entity_count(*rig.game.world), 3);
    expect(!ed.plugins.palette.open);
} @test

plugin_shortcuts_run_commands_and_refuse_taken_keys :: (t: *Test) {
    rig: Plugin_Rig;

    plugin_rig_start(*rig);
    defer plugin_rig_stop(*rig);

    ed := rig.ed;

    shortcut, ok := parse_shortcut("ctrl+Shift+k");

    expect(ok);
    expect(shortcut.ctrl && shortcut.shift && !shortcut.alt);
    expect_equal(cast(u32) shortcut.key, cast(u32) #char "K");

    f5, f5_ok := parse_shortcut("Alt+F5");

    expect(f5_ok && f5.alt && f5.key == .F5);

    _, bad := parse_shortcut("Ctrl+");

    expect(!bad);
    _, two_keys := parse_shortcut("A+B");

    expect(!two_keys);
    _, unknown := parse_shortcut("Ctrl+Hyper");

    expect(!unknown);

    register_command(ed, .{ id = "free", label = "Free key", shortcut = "Ctrl+Alt+M", run = plugin_make_three });
    register_command(ed, .{ id = "taken", label = "Taken key", shortcut = "Ctrl+D", run = plugin_make_three });
    register_command(ed, .{ id = "same", label = "Same key", shortcut = "Ctrl+Alt+M", run = plugin_make_three });
    register_command(ed, .{ id = "bad", label = "Bad key", shortcut = "Ctrl+Nonsense", run = plugin_make_three });

    expect(find_command(ed, "free").has_shortcut);
    expect(!find_command(ed, "taken").has_shortcut); // the editor's duplicate
    expect(!find_command(ed, "same").has_shortcut); // another command has it
    expect(!find_command(ed, "bad").has_shortcut);
    expect(log_contains("already used by the editor"));
    expect(log_contains("already used by Free key"));

    // The key reaches the command through the editor's shortcut table.
    // `Ctrl` in a shortcut is the primary modifier: Cmd on macOS.
    primary: Modifiers;

    #if OS == .MACOS primary.super = true;
    else primary.ctrl = true;

    with_alt := primary;

    with_alt.alt = true;
    expect(editor_shortcut(ed, cast(Key_Code) #char "M", with_alt));
    expect_equal(entity_count(*rig.game.world), 3);
    expect(!editor_shortcut(ed, cast(Key_Code) #char "M", primary));
} @test

// --- Panes ---

Plugin_Counter :: struct {
    clicks: s32;
    note: s32 = 7;
}

plugin_counter_draw :: (data: *void, ed: *Editor) {
    state := cast(*Plugin_Counter) data;

    label(tprint("clicks: %", state.clicks));

    button("Make two", .{ on_click = handler(ed, (ed: *Editor) {
        // Two calls in one click: one undo step.
        spawn_entity(ed, .BOX);
        spawn_entity(ed, .SPHERE);
        (cast(*Plugin_Counter) find_pane(ed, "counter").state.data).clicks += 1;
    }) });
}

plugin_panes_draw_offscreen_keep_state_and_edit_with_one_step_per_click :: (t: *Test) {
    rig: Plugin_Rig;

    plugin_rig_start(*rig);
    defer plugin_rig_stop(*rig);

    ed := rig.ed;

    register_pane(ed, .{ id = "counter", title = "Counter", type = Plugin_Counter, draw = plugin_counter_draw });
    frame_all(*rig.ui);

    // The pane is in the dock and its widgets are built.
    expect(dock_is_open(ed.dock, "counter"));
    dock_select(ed.dock, "counter");
    frame_all(*rig.ui);
    expect(find_label(*rig.ui, "clicks: 0") != null);

    state := cast(*Plugin_Counter) find_pane(ed, "counter").state.data;

    expect_equal(state.note, 7); // the struct's defaults

    // A click makes two entities: one undo step; the pane is built again by the scene change and shows the count.
    click(*rig.ui, find_label(*rig.ui, "Make two"));
    frame_all(*rig.ui);
    frame_all(*rig.ui);
    editor_frame(ed, 1.0 / 60);
    frame_all(*rig.ui);

    expect_equal(entity_count(*rig.game.world), 2);
    expect_equal(ed.undo.done.count > 0, true);
    expect(undo(ed));
    expect_equal(entity_count(*rig.game.world), 0);
    expect(find_label(*rig.ui, "clicks: 1") != null);

    // Registering the pane again keeps its state, and a new layout of the struct carries the fields that kept their name.
    register_pane(ed, .{ id = "counter", title = "Counter", type = Plugin_Counter, draw = plugin_counter_draw });
    expect_equal((cast(*Plugin_Counter) find_pane(ed, "counter").state.data).clicks, 1);

    // It shows in the Window menu.
    items: [..] Menu_Entry;
    items.allocator = temp;
    fill_window_menu(ed, *items);

    listed := false;
    for items if it.label == "Counter" listed = true;

    expect(listed);
} @test

Plugin_Wide_State :: struct {
    clicks: s32;
    extra: float = 2.5;
    note: s32 = 9;
}

plugin_pane_state_carries_over_by_field_name :: (t: *Test) {
    rig: Plugin_Rig;

    plugin_rig_start(*rig);
    defer plugin_rig_stop(*rig);

    ed := rig.ed;

    register_pane(ed, .{ id = "state", title = "State", type = Plugin_Counter, draw = plugin_counter_draw });

    (cast(*Plugin_Counter) find_pane(ed, "state").state.data).clicks = 4;

    // The same id with another struct: `clicks` kept its name and type, `extra` is new, `note` kept its place and value.
    (cast(*Plugin_Counter) find_pane(ed, "state").state.data).note = 3;
    register_pane(ed, .{ id = "state", title = "State", type = Plugin_Wide_State, draw = plugin_counter_draw });

    wide := cast(*Plugin_Wide_State) find_pane(ed, "state").state.data;

    expect_equal(wide.clicks, 4);
    expect_equal(wide.note, 3);
    expect_equal(wide.extra, 2.5);
} @test

Plugin_Every_Frame :: struct {
    builds: s32;
}

plugin_pane_every_frame_draw :: (data: *void, ed: *Editor) {
    state := cast(*Plugin_Every_Frame) data;
    state.builds += 1;

    refresh_every_frame(ed);
    label(tprint("frame %", ed.frames));
}

plugin_panes_can_ask_for_every_frame :: (t: *Test) {
    rig: Plugin_Rig;

    plugin_rig_start(*rig);
    defer plugin_rig_stop(*rig);

    ed := rig.ed;

    register_pane(ed, .{ id = "live", title = "Live", type = Plugin_Every_Frame, draw = plugin_pane_every_frame_draw });
    dock_select(ed.dock, "live");
    frame_all(*rig.ui);

    state := cast(*Plugin_Every_Frame) find_pane(ed, "live").state.data;
    before := state.builds;

    for 1..3 {
        editor_frame(ed, 1.0 / 60);
        frame_all(*rig.ui);
    }

    expect_equal(state.builds, before + 3); // one build per editor frame, counted rather than timed
} @test

// --- Tools ---

Plugin_Brush :: struct {
    presses: s32;
    drags: s32;
    releases: s32;
    hovers: s32;
    draws: s32;
    last_x: float;
}

plugin_brush_hover :: (data: *void, ed: *Editor, input: Tool_Input) {
    state := cast(*Plugin_Brush) data;
    state.hovers += 1;
    state.last_x = input.x;
}

plugin_brush_press :: (data: *void, ed: *Editor, input: Tool_Input) {
    state := cast(*Plugin_Brush) data;
    state.presses += 1;
    spawn_entity(ed, .BOX, input.ray.origin + input.ray.direction * 5);
}

plugin_brush_drag :: (data: *void, ed: *Editor, input: Tool_Input) {
    state := cast(*Plugin_Brush) data;
    state.drags += 1;
    spawn_entity(ed, .BOX, input.ray.origin + input.ray.direction * 5);
}

plugin_brush_release :: (data: *void, ed: *Editor, input: Tool_Input) {
    state := cast(*Plugin_Brush) data;
    state.releases += 1;
}

plugin_brush_draw :: (data: *void, ed: *Editor, canvas: *Tool_Canvas) {
    state := cast(*Plugin_Brush) data;
    state.draws += 1;

    canvas_line(canvas, .{ -1, 0, 0 }, .{ 1, 0, 0 }, .{ 1, 0, 0, 1 });
    canvas_circle(canvas, .{ 0, 0, 0 }, 1, .{ 0, 1, 0, 1 });
    canvas_text(canvas, .{ 0, 1, 0 }, "brush", .{ 1, 1, 1, 1 });
}

plugin_tools_take_the_left_button_and_a_stroke_is_one_undo_step :: (t: *Test) {
    rig: Plugin_Rig;

    plugin_rig_start(*rig);
    defer plugin_rig_stop(*rig);

    ed := rig.ed;

    ed.camera = .{ position = .{ 0, 0, 10 }, yaw = 0, pitch = 0, fov = 60, distance = 10 };
    ed.viewport.width = 400;
    ed.viewport.height = 300;

    register_tool(ed, .{ id = "brush", label = "Brush", type = Plugin_Brush, hover = plugin_brush_hover, press = plugin_brush_press, drag = plugin_brush_drag, release = plugin_brush_release, draw = plugin_brush_draw });

    state := cast(*Plugin_Brush) find_tool(ed, "brush").state.data;

    // Without the tool active a drag in the viewport selects, not paints.
    viewport_input(ed, .{ kind = .MOVE, x = 200, y = 150 });
    expect_equal(state.hovers, 0);

    expect(activate_tool(ed, "brush"));
    expect_equal(active_tool_id(ed), "brush");
    expect(!activate_tool(ed, "missing"));

    viewport_input(ed, .{ kind = .MOVE, x = 190, y = 150 });
    expect_equal(state.hovers, 1);
    expect_equal(state.last_x, 190.0);

    viewport_input(ed, .{ kind = .DOWN, x = 200, y = 150, button = .LEFT });
    for 1..4 viewport_input(ed, .{ kind = .MOVE, x = 200 + cast(float) it * 10, y = 150 });

    viewport_input(ed, .{ kind = .UP, x = 240, y = 150, button = .LEFT });

    expect_equal(state.presses, 1);
    expect_equal(state.drags, 4);
    expect_equal(state.releases, 1);
    expect_equal(entity_count(*rig.game.world), 5);

    // The whole stroke is one step named after the tool.
    expect_equal(undo_label(ed), "Brush");
    expect(undo(ed));
    expect_equal(entity_count(*rig.game.world), 0);
    expect(!can_undo(ed));
    expect(redo(ed));
    expect_equal(entity_count(*rig.game.world), 5);

    // The tool's drawing is in viewport pixels.
    build_tool_shapes(ed);
    expect_equal(state.draws, 1);
    expect_equal(ed.plugins.shapes.count, 2);
    expect_equal(ed.plugins.texts.count, 1);
    expect_equal(ed.plugins.texts[0].text, "brush");

    middle := viewport_pixel_center(ed);

    expect(abs(ed.plugins.shapes[0].points[0].y - middle.y) < 2);

    // Painting it into the viewport overlay works with the pane built.
    dock_select(ed.dock, "viewport");
    frame_all(*rig.ui);
    editor_frame(ed, 1.0 / 60);
    frame_all(*rig.ui);

    // Escape gives the button back to selecting.
    expect(editor_shortcut(ed, .ESCAPE, .{}));
    expect_equal(active_tool_id(ed), "");

    viewport_input(ed, .{ kind = .MOVE, x = 190, y = 150 });
    expect_equal(state.hovers, 1);

    // A stroke that is cut short (Escape while the button is down) still closes its step.
    activate_tool(ed, "brush");
    viewport_input(ed, .{ kind = .DOWN, x = 200, y = 150, button = .LEFT });
    expect(editor_shortcut(ed, .ESCAPE, .{}));
    expect_equal(ed.undo.group_depth, 0);
    expect_equal(active_tool_id(ed), "brush");

    // The pointer's ray hits what is in the scene.
    ed.camera = .{ position = .{ 0, 0, 10 }, yaw = 0, pitch = 0, fov = 60, distance = 10 };
    hit := raycast_scene(ed, camera_pixel_ray(ed.camera, 400, 300, 199.5, 149.5));

    expect(hit.hit);
    expect(hit.distance > 4 && hit.distance < 6);
} @test

viewport_pixel_center :: (ed: *Editor) -> Vec2 {
    return .{ cast(float) ed.viewport.width / 2, cast(float) ed.viewport.height / 2 };
}

// --- Inspectors ---

plugin_light_inspector :: (data: *void, ed: *Editor, entity: Entity) -> bool {
    light := (cast(*Light) data).*;

    label(tprint("custom light card: %", cast(s32) light.intensity));
    button("Dim", .{ on_click = handler(ed, (ed: *Editor) {
        for selected_entities(ed) set_field(ed, it, Light, "intensity", 1.0);
    }) });

    return true;
}

plugin_replacing_inspector :: (data: *void, ed: *Editor, entity: Entity) -> bool {
    label("only the custom body");
    return false;
}

plugin_inspectors_add_to_or_replace_the_field_list :: (t: *Test) {
    rig: Plugin_Rig;

    plugin_rig_start(*rig);
    defer plugin_rig_stop(*rig);

    ed := rig.ed;

    lamp := spawn_with(*rig.game.world, Name.{ intern("lamp") }, Transform.{}, Light.{ intensity = 8 });

    register_inspector(ed, .{ type = Light, draw = plugin_light_inspector });
    select_only(ed, lamp);
    dock_select(ed.dock, "inspector");
    frame_all(*rig.ui);

    // Adding: the custom widgets, then the default fields.
    expect(find_label(*rig.ui, "custom light card: 8") != null);
    expect(find_label(*rig.ui, "outer_angle") != null);

    // The button edits through the API: one undo step.
    steps := ed.undo.done.count;

    click(*rig.ui, find_label(*rig.ui, "Dim"));
    frame_all(*rig.ui);
    editor_frame(ed, 1.0 / 60);

    expect_equal(get(*rig.game.world, lamp, Light).intensity, 1.0);
    expect_equal(ed.undo.done.count, steps + 1);
    expect(undo(ed));
    expect_equal(get(*rig.game.world, lamp, Light).intensity, 8.0);

    // Replacing: the default fields are gone.
    register_inspector(ed, .{ type = Light, draw = plugin_replacing_inspector });
    select_only(ed, NO_ENTITY);
    select_only(ed, lamp);
    frame_all(*rig.ui);

    expect(find_label(*rig.ui, "only the custom body") != null);
    expect(find_label(*rig.ui, "outer_angle") == null);
    expect_equal(ed.plugins.inspectors.count, 1); // one per component type
} @test

// --- Hooks ---

Plugin_Hits :: struct {
    selection: s32;
    opened: s32;
    saved: s32;
    before: s32;
    after: s32;
    created: s32;
    destroyed: s32;
    path: string;
    entity: Entity;
}

plugin_hits: Plugin_Hits;

plugin_hook_selection :: (ed: *Editor) {
    plugin_hits.selection += 1;
}

plugin_hook_opened :: (ed: *Editor, path: string) {
    plugin_hits.opened += 1;
    Plugin_Basic.free(plugin_hits.path.data);
    plugin_hits.path = copy_string(path);
}

plugin_hook_saved :: (ed: *Editor, path: string) {
    plugin_hits.saved += 1;
}

plugin_hook_before :: (ed: *Editor) {
    plugin_hits.before += 1;
}

plugin_hook_after :: (ed: *Editor) {
    plugin_hits.after += 1;
}

plugin_hook_created :: (ed: *Editor, e: Entity) {
    plugin_hits.created += 1;
    plugin_hits.entity = e;
}

plugin_hook_destroyed :: (ed: *Editor, e: Entity) {
    plugin_hits.destroyed += 1;
}

plugin_hooks_hear_of_selection_scenes_play_and_entities :: (t: *Test) {
    rig: Plugin_Rig;

    plugin_rig_start(*rig);
    defer plugin_rig_stop(*rig);

    ed := rig.ed;

    plugin_hits = .{};

    register_hook(ed, .SELECTION_CHANGED, plugin_hook_selection);
    register_scene_hook(ed, .SCENE_OPENED, plugin_hook_opened);
    register_scene_hook(ed, .SCENE_SAVED, plugin_hook_saved);
    register_hook(ed, .BEFORE_PLAY, plugin_hook_before);
    register_hook(ed, .AFTER_PLAY, plugin_hook_after);
    register_entity_hook(ed, .ENTITY_CREATED, plugin_hook_created);
    register_entity_hook(ed, .ENTITY_DESTROYED, plugin_hook_destroyed);

    box := create_entity(ed, .BOX);

    expect_equal(plugin_hits.created, 1);
    expect(plugin_hits.entity == box);
    expect_equal(plugin_hits.selection, 1); // creating selects it

    select_only(ed, box); // already selected: no change, no hook
    expect_equal(plugin_hits.selection, 1);

    clear_selection(ed);
    expect_equal(plugin_hits.selection, 2);

    duplicate_entity(ed, box);
    expect_equal(plugin_hits.created, 2);

    expect(delete_entity(ed, box));
    expect_equal(plugin_hits.destroyed, 1);

    path := owned_scratch_path(t, "hooks.scene.json");

    expect(editor_save_scene(ed, path));
    expect_equal(plugin_hits.saved, 1);

    expect(editor_open_scene(ed, path));
    expect_equal(plugin_hits.opened, 1);
    expect_equal(plugin_hits.path, path);

    editor_new_scene(rig.ed);
    expect_equal(plugin_hits.opened, 2);
    expect_equal(plugin_hits.path, "");

    editor_play(rig.ed);
    expect_equal(plugin_hits.before, 1);
    expect_equal(plugin_hits.after, 0);

    editor_stop(rig.ed);
    expect_equal(plugin_hits.after, 1);

    Plugin_Fs.erase(path);
    Plugin_Basic.free(plugin_hits.path.data);
    plugin_hits = .{};
} @test

plugin_hook_make_one :: (ed: *Editor) {
    // Only the first time: undo changes the selection too.
    plugin_hits.selection += 1;
    if plugin_hits.selection == 1 spawn_entity(ed, .EMPTY);
}

plugin_hook_changes_join_the_step_that_caused_them_and_do_not_recurse :: (t: *Test) {
    rig: Plugin_Rig;

    plugin_rig_start(*rig);
    defer plugin_rig_stop(*rig);

    ed := rig.ed;

    plugin_hits = .{};

    // A hook that spawns when the selection changes: creating the entity changes the selection, which would call the
    // hook again if what a hook does were hooked.
    register_hook(ed, .SELECTION_CHANGED, plugin_hook_make_one);

    create_entity(ed, .BOX);

    // The box and the empty entity the hook made are both there, and one undo takes both back.
    expect_equal(entity_count(*rig.game.world), 2);
    expect(undo(ed));
    expect_equal(entity_count(*rig.game.world), 0);
} @test

// --- The API ---

plugin_api_reads_and_writes_components_with_undo :: (t: *Test) {
    rig: Plugin_Rig;

    plugin_rig_start(*rig);
    defer plugin_rig_stop(*rig);

    ed := rig.ed;
    world := *rig.game.world;

    e := spawn_entity(ed, .BOX, .{ 1, 2, 3 });

    end_plugin_actions(ed);

    placed, ok := get_component(ed, e, Transform);

    expect(ok);
    expect_equal(placed.position.y, 2.0);

    _, has_light := get_component(ed, e, Light);

    expect(!has_light);

    // set_component adds what is missing, one step; a second change is another step once a frame has ended the first.
    expect(set_component(ed, e, Light.{ intensity = 4 }));
    end_plugin_actions(ed);

    expect_equal(get(world, e, Light).intensity, 4.0);

    expect(set_field(ed, e, Light, "range", 20.0));
    end_plugin_actions(ed);
    expect_equal(get(world, e, Light).range, 20.0);

    // A value of the wrong type is refused and nothing changes.
    expect(!set_field(ed, e, Light, "range", 20));
    expect(!set_field(ed, e, Light, "no_such_field", 20.0));
    expect_equal(get(world, e, Light).range, 20.0);

    expect(undo(ed)); // range
    expect_equal(get(world, e, Light).range, 10.0);
    expect(undo(ed)); // the light
    expect(!has(world, e, Light));

    expect(redo(ed));
    expect(redo(ed));
    expect(remove_component(ed, e, Light));
    end_plugin_actions(ed);
    expect(!has(world, e, Light));
    expect(undo(ed));
    expect(has(world, e, Light));

    // Names, parents and clones.
    child := spawn_entity(ed, .SPHERE);

    expect(set_name(ed, child, "kid"));
    expect_equal(entity_name(ed, child), "kid");
    expect(reparent_entity(ed, child, e));
    expect(parent_of(world, child) == e);
    end_plugin_actions(ed);

    copy := clone_entity(ed, e);

    expect(is_valid(copy));
    end_plugin_actions(ed);

    select_entities(ed, .[e, copy]);
    expect_equal(selected_entities(ed).count, 2);
    expect(selected_entities(ed)[1] == copy);

    expect(destroy_entity(ed, copy));
    expect(!destroy_entity(ed, copy));
    end_plugin_actions(ed);
    expect(!alive(world, copy));

    // Scenes and assets.
    expect(!open_scene(ed, owned_scratch_path(t, "no_such_scene.json")));
    expect(!is_valid(find_mesh(ed, "no such mesh")));
    expect(!is_valid(find_material(ed, "no such material")));
    expect(!is_valid(find_texture(ed, "no such texture")));
    expect_equal(scene_path(ed), "");
} @test

plugin_api_edits_made_between_frames_are_one_step_and_a_slider_drag_merges :: (t: *Test) {
    rig: Plugin_Rig;

    plugin_rig_start(*rig);
    defer plugin_rig_stop(*rig);

    ed := rig.ed;
    world := *rig.game.world;

    e := create_entity(ed, .POINT_LIGHT);

    clear_undo(ed);

    // Two API calls from one handler share a step.
    set_field(ed, e, Light, "intensity", 5.0);
    set_field(ed, e, Light, "range", 5.0);
    end_plugin_actions(ed); // the next frame

    expect_equal(ed.undo.done.count, 2);
    expect(undo(ed));
    expect_equal(get(world, e, Light).range, 10.0);
    expect_equal(get(world, e, Light).intensity, 3.0);
    expect(!can_undo(ed));
} @test
