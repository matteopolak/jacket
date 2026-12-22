// The editor's UI driven without a window: the panes built into a headless UI, the theme, the dock
// layout, detached panes, and clicks and keys reaching the models.

#import "Basic";
#import "Extensions/Linear";
#import "String";
#import "Input";
#import "File";
#import "Extensions/Testing";
#import "Extensions/UI";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";
#import,dir "../editor";

Scratch_Fs :: #import "Extensions/File";
Scratch_System :: #import "Extensions/System";

// The system's temporary folder (Windows has no `/tmp`). In temporary storage, so it lasts for the test.
scratch_dir :: () -> string {
    return Scratch_Fs.temp_root();
}

// A file of the given name in the system's temporary folder. In temporary storage, so it lasts for the test.
scratch_path :: (name: string) -> string {
    return tprint("%/%", Scratch_Fs.temp_root(), name);
}

// A file for one rig or test that other tests, or other runs of the suite on this machine, run beside:
// the process and `owner` (the address of the rig on the test's stack) are part of the name, and the
// file does not exist yet. Erase it with `erase_owned_scratch` when the rig stops.
owned_scratch_path :: (owner: *void, name: string) -> string {
    path := owned_scratch_name(owner, name);

    Scratch_Fs.erase(path);

    return path;
}

erase_owned_scratch :: (owner: *void, name: string) {
    Scratch_Fs.erase(owned_scratch_name(owner, name));
}

owned_scratch_name :: (owner: *void, name: string) -> string {
    return scratch_path(tprint("jacket_test_%_%_%", Scratch_System.process_id(), cast(u64) owner, name));
}

// A game, a headless UI and an editor with the demo scene, torn down in reverse by `editor_ui_stop`.
// Each rig has layout and preferences files of its own, so tests running in parallel (and other
// runs of the suite) never load what another test saved.
Editor_Rig :: struct {
    game: *Game;
    ui: UI_State;
    ed: *Editor;
    layout_path: string; // owned unless the rig shares another rig's files
    preferences_path: string;
    shares_files: bool;
}

// Starts a rig. With `share`, the editor uses the files of that rig, as a second editor that starts
// from what the first saved.
editor_ui_start :: (rig: *Editor_Rig, scene := true, scale := 1.0, share: *Editor_Rig = null, height: float = 900) {
    if share {
        rig.layout_path = share.layout_path;
        rig.preferences_path = share.preferences_path;
        rig.shares_files = true;
    } else {
        rig.layout_path = Basic.copy_string(owned_scratch_path(rig, "layout.json"));
        rig.preferences_path = Basic.copy_string(owned_scratch_path(rig, "preferences.json"));
    }

    rig.game = create_game(.{ window = false, threads = 0 });
    rig.ui = headless(.{ width = 1400, height = height, scale = scale });
    rig.ed = create_editor(rig.game, *rig.ui, null, .{
        layout_path = rig.layout_path,
        preferences_path = rig.preferences_path,
        theme_dir = scratch_dir(),
        demo_scene = scene,
    });
    frame_all(*rig.ui);
}

editor_ui_stop :: (rig: *Editor_Rig) {
    close_editor(rig.ed);
    free(*rig.ui);
    destroy_game(rig.game);

    if !rig.shares_files {
        erase_owned_scratch(rig, "layout.json");
        erase_owned_scratch(rig, "preferences.json");
        Basic.free(rig.layout_path.data);
        Basic.free(rig.preferences_path.data);
    }
}

editor_ui_shows :: (rig: *Editor_Rig, text: string) -> bool {
    return find_label(*rig.ui, text) != null;
}

editor_ui_builds_every_pane :: (t: *Test) {
    rig: Editor_Rig;

    editor_ui_start(*rig);
    defer editor_ui_stop(*rig);

    // The default layout shows one tab of each group; select each pane in turn and make sure it builds.
    for pane: EDITOR_PANES {
        dock_select(rig.ed.dock, pane.id);
        frame_all(*rig.ui);
        expect(dock_is_open(rig.ed.dock, pane.id));
    }

    // The hierarchy lists the demo scene.
    dock_select(rig.ed.dock, "hierarchy");
    frame_all(*rig.ui);
    expect(editor_ui_shows(*rig, "Hierarchy"));
    expect(hierarchy_rows(rig.ed, "").count >= 8); // painted on a canvas, so read from the model
} @test

// The game's screen-space drawing starts below the viewport's toolbar, in pixels of the viewport's
// texture (the window's scale times the layout units), and at the corner until the toolbar has
// been laid out.
editor_ui_viewport_origin_clears_the_toolbar :: (t: *Test) {
    for display: float.[1, 2] {
        rig: Editor_Rig;

        editor_ui_start(*rig, scale = display);
        defer editor_ui_stop(*rig);

        scale := rig.ui.text.scale; // the display's scale times the editor's zoom

        dock_select(rig.ed.dock, "viewport");
        frame_all(*rig.ui);

        bar := rig.ed.viewport_toolbar.rect;
        view := rig.ed.viewport_node.rect;
        origin := viewport_ui_origin(rig.ed);
        below := (bar.y + bar.h - view.y + (bar.y - view.y)) * scale;

        expect(bar.h > 0);
        expect(origin.x == 0);
        expect(abs(origin.y - below) < 0.001);
        expect(origin.y > (bar.y + bar.h - view.y) * scale);
        expect(origin.y < view.h * scale);

        rig.ed.viewport_toolbar = null;
        expect(viewport_ui_origin(rig.ed).y == 0);
    }
} @test

// The game's screen-space text wraps before the orientation widget, keeping the gap the widget keeps
// from the viewport's edge, at any scale, and uses the whole width until the toolbar is laid out.
editor_ui_viewport_text_stops_before_the_orientation_widget :: (t: *Test) {
    for display: float.[1, 2] {
        rig: Editor_Rig;

        editor_ui_start(*rig, scale = display);
        defer editor_ui_stop(*rig);

        scale := rig.ui.text.scale; // the display's scale times the editor's zoom

        dock_select(rig.ed.dock, "viewport");
        frame_all(*rig.ui);

        center, radius := view_widget_frame(rig.ed);
        origin := viewport_ui_origin(rig.ed);
        width := viewport_ui_width(rig.ed);
        widget_left := center.x - radius;

        expect(width > 0);
        expect(abs(origin.x + width - (widget_left - 10 * scale)) < 0.001, tprint("the text ends at %, the widget starts at %", origin.x + width, widget_left));
        expect(abs(rig.ed.viewport.width - (center.x + radius) - 10 * scale) < 0.001);

        rig.ed.viewport_toolbar = null;
        expect(viewport_ui_width(rig.ed) == 0);
    }
} @test

// In a window too short for the asset pane's toolbar, list and status line the pane scrolls, and the list
// keeps a row that can be scrolled to and takes the keyboard.
editor_ui_a_short_asset_pane_keeps_its_list :: (t: *Test) {
    rig: Editor_Rig;

    editor_ui_start(*rig, height = 300);
    defer editor_ui_stop(*rig);

    dock_select(rig.ed.dock, "assets");
    frame_all(*rig.ui);
    editor_frame(rig.ed, 1.0 / 60);
    frame_all(*rig.ui);

    list := rig.ed.browser.grid;

    expect(list != null);
    expect(list.rect.w > 0 && list.rect.h > 0, tprint("the list is % by %", list.rect.w, list.rect.h));

    pane := list.parent;
    while pane && !pane.scrolls pane = pane.parent;

    assert(pane != null, "nothing around the list scrolls");
    send_mouse_move(*rig.ui, pane.rect.x + 4, pane.rect.y + 4);
    send_scroll(*rig.ui, 0, 1000);
    frame_all(*rig.ui);
    expect(list.clip.h > 0, tprint("the list at % is clipped to %", list.rect.y, list.clip.h));
} @test

editor_ui_selecting_shows_the_inspector :: (t: *Test) {
    rig: Editor_Rig;

    editor_ui_start(*rig);
    defer editor_ui_stop(*rig);

    crate := find_entity(*rig.game.world, "Crate");

    expect(is_valid(crate));
    select_only(rig.ed, crate);
    editor_frame(rig.ed, 1.0 / 60);
    frame_all(*rig.ui);

    expect(editor_ui_shows(*rig, "Transform"));
    expect(editor_ui_shows(*rig, "Mesh_Renderer") || editor_ui_shows(*rig, "Mesh Renderer"));

    // Editing through the model repaints the inspector's widgets without a rebuild.
    transform := component_target(crate, component_id(Transform));
    fields := struct_fields(type_info(Transform),, temp);

    set_field_vector(rig.ed, transform, find_field(fields, "position").*, .{ 4, 5, 6, 0 });
    editor_frame(rig.ed, 1.0 / 60);
    frame_all(*rig.ui);
    expect(get(*rig.game.world, crate, Transform).position == Vec3.{ 4, 5, 6 });

    // Selecting nothing empties it.
    clear_selection(rig.ed);
    editor_frame(rig.ed, 1.0 / 60);
    frame_all(*rig.ui);
    expect(!editor_ui_shows(*rig, "Mesh_Renderer") && !editor_ui_shows(*rig, "Mesh Renderer"));
} @test

editor_ui_clicking_the_hierarchy_selects :: (t: *Test) {
    rig: Editor_Rig;

    editor_ui_start(*rig);
    defer editor_ui_stop(*rig);

    dock_select(rig.ed.dock, "hierarchy");
    frame_all(*rig.ui);

    rows := hierarchy_rows(rig.ed, "");

    expect(rows.count > 2);

    hierarchy_click(rig.ed, rows[0].entity, .{});
    expect(is_selected(rig.ed, rows[0].entity));
    hierarchy_click(rig.ed, rows[2].entity, .{ shift = true });
    expect(is_selected(rig.ed, rows[0].entity) && is_selected(rig.ed, rows[2].entity));
    hierarchy_click(rig.ed, rows[2].entity, .{ ctrl = true });
    expect(!is_selected(rig.ed, rows[2].entity));
    hierarchy_click(rig.ed, rows[1].entity, .{});
    expect_equal(rig.ed.selection.count, 1);

    // Dropping on a row reparents; on empty space unparents.
    select_only(rig.ed, rows[0].entity);
    expect_equal(hierarchy_drop(rig.ed, rows[1].entity), 1);
    expect_equal(parent_of(*rig.game.world, rows[0].entity), rows[1].entity);
    expect_equal(hierarchy_drop(rig.ed, NO_ENTITY), 1);
    expect_equal(parent_of(*rig.game.world, rows[0].entity), NO_ENTITY);
} @test

editor_ui_toolbar_play_and_stop :: (t: *Test) {
    rig: Editor_Rig;

    editor_ui_start(*rig);
    defer editor_ui_stop(*rig);

    before := scene_to_string(*rig.game.world, *rig.game.assets);

    defer Basic.free(before.data);

    click(*rig.ui, find_label(*rig.ui, "Play"));
    frame_all(*rig.ui);
    expect(is_playing(rig.ed));
    for 1..20 editor_frame(rig.ed, 1.0 / 60);

    frame_all(*rig.ui);

    click(*rig.ui, find_label(*rig.ui, "Stop"));
    frame_all(*rig.ui);
    expect(!is_playing(rig.ed));

    after := scene_to_string(*rig.game.world, *rig.game.assets);

    defer Basic.free(after.data);
    expect_equal(after, before);
} @test

editor_ui_theme_round_trips_and_applies :: (t: *Test) {
    rig: Editor_Rig;

    editor_ui_start(*rig);
    defer editor_ui_stop(*rig);

    path := owned_scratch_path(t, "theme.json");

    defer erase_owned_scratch(t, "theme.json");
    original := theme_to_json(rig.ed.theme);

    defer Basic.free(original.data);

    // An edit through the pane's model reaches the UI at once, and is one undo step.
    edited := rig.ed.theme;
    edited.accent = .{ 1, 0, 0, 1 };
    edited.radius = 9;
    expect(set_theme_value(rig.ed, edited, "Edit theme"));
    frame_all(*rig.ui);
    expect(rig.ui.theme_value.accent == Color.{ 1, 0, 0, 1 });
    expect_equal(rig.ui.theme_value.radius, 9.0);

    // Save, change again, load: the file brings the edit back.
    expect(theme_save(rig.ed, path));
    theme_preset(rig.ed, .LIGHT);
    expect(rig.ui.theme_value.accent != Color.{ 1, 0, 0, 1 });
    expect_equal(theme_load(rig.ed, path), "");
    expect(rig.ui.theme_value.accent == Color.{ 1, 0, 0, 1 });

    saved := theme_to_json(rig.ed.theme);

    defer Basic.free(saved.data);
    file, ok := read_entire_file(path);

    defer Basic.free(file.data);
    expect(ok);
    expect_equal(file, saved);

    // Undo walks back to the starting theme.
    while can_undo(rig.ed) undo(rig.ed);

    back := theme_to_json(rig.ed.theme);

    defer Basic.free(back.data);
    expect_equal(back, original);
    expect(rig.ui.theme_value.accent == rig.ed.theme.accent);

    // A bad file is an error, not a crash.
    expect(theme_load(rig.ed, owned_scratch_path(t, "no_such_theme.json")) != "");
} @test

editor_ui_applies_a_bundled_theme_from_its_pane :: (t: *Test) {
    rig: Editor_Rig;

    editor_ui_start(*rig);
    defer editor_ui_stop(*rig);

    dock_select(rig.ed.dock, "theme");
    frame_all(*rig.ui);

    nord, _ := bundled_theme("nord", rig.ed.theme);

    expect(rig.ui.theme_value.background != nord.background);
    click(*rig.ui, find_label(*rig.ui, "Nord"));
    frame_all(*rig.ui);
    expect_equal(rig.ui.theme_value.background, nord.background);
    expect_equal(rig.ui.theme_value.syntax_keyword, nord.syntax_keyword);
    expect_equal(rig.ui.theme_value.font_size, rig.ed.theme.font_size); // the sizes stay

    // A bundled theme is one undo step.
    undo(rig.ed);
    frame_all(*rig.ui);
    expect(rig.ui.theme_value.background != nord.background);

    expect(!theme_bundled(rig.ed, "no-such-theme"));
} @test

editor_ui_remembers_the_bundled_theme :: (t: *Test) {
    first: Editor_Rig;

    editor_ui_start(*first);

    expect(theme_bundled(first.ed, "dracula"));
    expect_equal(first.ed.preferences.theme, "dracula");

    dracula, _ := bundled_theme("dracula", first.ed.theme);

    // A second editor on the same files starts in that theme.
    second: Editor_Rig;

    editor_ui_start(*second, share = *first);
    expect_equal(second.ed.theme.background, dracula.background);
    expect_equal(second.ui.theme_value.background, dracula.background);
    editor_ui_stop(*second);

    // A preset is not a bundled theme: it is forgotten, so the next start is the default look.
    theme_preset(first.ed, .MIDNIGHT);
    expect_equal(first.ed.preferences.theme, "");

    third: Editor_Rig;

    editor_ui_start(*third, share = *first);
    expect(third.ed.theme.background != dracula.background);
    editor_ui_stop(*third);
    editor_ui_stop(*first);

    // An id this version does not know is ignored.
    path := owned_scratch_path(t, "unknown_theme_preferences.json");

    defer Scratch_Fs.erase(path);
    write_entire_file(path, "{\"theme\": \"retired-theme\"}");

    rig: Editor_Rig;

    editor_ui_start(*rig);
    defer editor_ui_stop(*rig);

    rig.ed.config.preferences_path = path;
    expect_equal(editor_load_preferences(rig.ed), "");
    expect_equal(rig.ed.preferences.theme, "");
    expect(!apply_saved_theme(rig.ed));
} @test

editor_ui_dock_layout_round_trips :: (t: *Test) {
    rig: Editor_Rig;

    editor_ui_start(*rig);
    defer editor_ui_stop(*rig);

    dock_move(rig.ed.dock, "console", "viewport", .LEFT);
    frame_all(*rig.ui);
    expect(editor_save_layout(rig.ed));
    saved := dock_save(rig.ed.dock, true);

    defer Basic.free(saved.data);

    expect_equal(editor_reset_layout(rig.ed), "");
    frame_all(*rig.ui);
    reset := dock_save(rig.ed.dock, true);

    defer Basic.free(reset.data);
    expect(reset != saved);

    expect_equal(editor_load_layout(rig.ed), "");
    frame_all(*rig.ui);
    loaded := dock_save(rig.ed.dock, true);

    defer Basic.free(loaded.data);
    expect_equal(loaded, saved);

    // A second editor starts from the saved layout.
    rig2: Editor_Rig;

    editor_ui_start(*rig2, share = *rig);
    defer editor_ui_stop(*rig2);
    again := dock_save(rig2.ed.dock, true);

    defer Basic.free(again.data);
    expect_equal(again, saved);
} @test

editor_ui_panes_detach_and_redock :: (t: *Test) {
    rig: Editor_Rig;

    editor_ui_start(*rig);
    defer editor_ui_stop(*rig);
    editor_reset_layout(rig.ed);
    frame_all(*rig.ui);

    expect_equal(window_count(*rig.ui), 1);
    window := editor_detach_pane(rig.ed, "profiler", 600, 80);

    frame_all(*rig.ui);
    expect_equal(window_count(*rig.ui), 2);
    expect(dock_window(rig.ed.dock, "profiler") == window);

    // The pane keeps working in its window.
    for 1..5 editor_frame(rig.ed, 1.0 / 60);

    frame_all(*rig.ui);

    editor_attach_pane(rig.ed, "profiler");
    frame_all(*rig.ui);
    expect_equal(window_count(*rig.ui), 1);
    expect(dock_window(rig.ed.dock, "profiler") == MAIN_WINDOW);
} @test

editor_ui_shortcuts :: (t: *Test) {
    rig: Editor_Rig;

    editor_ui_start(*rig);
    defer editor_ui_stop(*rig);

    box := create_entity(rig.ed, .BOX);
    // The primary modifier: Cmd on macOS, Ctrl elsewhere.
    primary: Modifiers;

    #if OS == .MACOS primary.super = true;
    else primary.ctrl = true;

    expect(editor_shortcut(rig.ed, cast(Key_Code) #char "Z", primary));
    expect(!alive(*rig.game.world, box));
    expect(editor_shortcut(rig.ed, cast(Key_Code) #char "Y", primary));
    expect(alive(*rig.game.world, find_entity(*rig.game.world, "Box")));

    expect(editor_shortcut(rig.ed, cast(Key_Code) #char "E", .{}));
    expect(rig.ed.gizmo.mode == .ROTATE);
    expect(editor_shortcut(rig.ed, cast(Key_Code) #char "R", .{}));
    expect(rig.ed.gizmo.mode == .SCALE);
    expect(editor_shortcut(rig.ed, cast(Key_Code) #char "W", .{}));
    expect(rig.ed.gizmo.mode == .TRANSLATE);

    // The tool keys work whichever pane has the focus, but not while typing.
    click(*rig.ui, find_label(*rig.ui, "Floor"));
    send_key(*rig.ui, cast(Key_Code) #char "E");
    frame(*rig.ui);
    expect(rig.ed.gizmo.mode == .ROTATE);
    focus_node(*rig.ui, find_label(*rig.ui, "Search"));
    send_key(*rig.ui, cast(Key_Code) #char "R");
    frame(*rig.ui);
    expect(rig.ed.gizmo.mode == .ROTATE);

    select_only(rig.ed, find_entity(*rig.game.world, "Floor"));
    count := entity_count(*rig.game.world);

    expect(editor_shortcut(rig.ed, Key_Code.DELETE, .{}));
    expect_equal(entity_count(*rig.game.world), count - 1);
} @test

editor_ui_net_adapter_reports_state :: (t: *Test) {
    rig: Editor_Rig;

    editor_ui_start(*rig, false);
    defer editor_ui_stop(*rig);

    // Joining nothing fails with a message and leaves the editor usable.
    expect(editor_net_status(rig.ed) != "");
    editor_net_stop(rig.ed);
} @test

editor_ui_timer_drives_frames :: (t: *Test) {
    // What `run_app` does: the caller mounts `editor_build`, and the UI's timers run the frames.
    game := create_game(.{ window = false, threads = 0 });

    defer destroy_game(game);
    ui := headless(.{ width = 1200, height = 800 });

    defer free(*ui);

    ed := create_editor(game, *ui, null, .{
        layout_path = owned_scratch_path(t, "layout.json"),
        preferences_path = owned_scratch_path(t, "preferences.json"),
        demo_scene = false,
        external_mount = true,
        drive_frames = true,
    });

    defer close_editor(ed);

    mount(*ui, ed, editor_build);
    frame_all(*ui);
    expect(find_label(*ui, "Hierarchy") != null);

    start := ed.frames;

    for 1..10 {
        ui.now += 1.0 / 60;
        frame_all(*ui);
    }

    expect(ed.frames >= start + 8);
    expect(ed.last_frame_dt > 0 && ed.last_frame_dt < 0.1);
} @test

editor_frames_follow_the_preferences :: (t: *Test) {
    prefs: Editor_Preferences;

    // The display paces a focused editor; behind other apps it slows down.
    expect_equal(frame_interval(prefs, true), 1.0 / 240);
    expect_equal(frame_interval(prefs, false), 1.0 / 10);

    prefs.frame_rate_limit = 30;
    expect_equal(frame_interval(prefs, true), 1.0 / 30);
    prefs.background_frame_rate = 60;
    expect_equal(frame_interval(prefs, false), 1.0 / 30);

    // Without vsync or a limit it draws as fast as it can.
    prefs = .{ vsync = false };
    expect_equal(frame_interval(prefs, true), 0.0);
} @test

editor_preferences_are_saved_when_edited :: (t: *Test) {
    rig: Editor_Rig;

    editor_ui_start(*rig);
    defer editor_ui_stop(*rig);
    ed := rig.ed;

    dock_select(ed.dock, "preferences");
    chrome_settle(*rig);
    expect(find_label(*rig.ui, "Performance") != null);

    ed.preferences.frame_rate_limit = 72;
    ed.on_raw_change.proc(ed.on_raw_change.data, cast(*u8) *ed.preferences);

    ed.preferences = .{};
    editor_load_preferences(ed);
    expect_equal(ed.preferences.frame_rate_limit, 72);

    ed.preferences = .{};
    editor_save_preferences(ed);
} @test

press_zoom_key :: (ui: *UI_State, key: Key_Code, mods: Modifiers) {
    send_key(ui, key, mods);
    frame_all(ui);
}

editor_zoom_shortcuts_change_the_scale_and_are_saved :: (t: *Test) {
    path := owned_scratch_path(t, "zoom_preferences.json");

    Scratch_Fs.erase(path);

    game := create_game(.{ window = false, threads = 0 });

    defer destroy_game(game);
    ui := headless(.{ width = 1400, height = 900, scale = 2 });

    defer free(*ui);
    ed := create_editor(game, *ui, null, .{
        layout_path = owned_scratch_path(t, "zoom_layout.json"),
        preferences_path = path,
        theme_dir = scratch_dir(),
        demo_scene = false,
    });

    defer close_editor(ed);
    frame_all(*ui);

    // A new editor starts at zoom 1, on top of the display's scale, with the editor's larger theme.
    expect_equal(ui_zoom(*ui), 1.0);
    expect_near(ui.text.scale, 2.0, 0.001);
    expect_near(ed.theme.font_size, 13 * EDITOR_THEME_SCALE, 0.001);

    primary := Modifiers.{};

    #if OS == .MACOS primary.super = true;
    else primary.ctrl = true;

    press_zoom_key(*ui, cast(Key_Code) #char "=", primary);
    frame_all(*ui);
    expect_equal(ui_zoom(*ui), 1.1);
    expect_equal(ed.preferences.ui_zoom, 1.1);
    expect_near(ui.text.scale, 2.2, 0.001);
    expect_near(ui.size.x, 1400.0 / 1.1, 0.01);

    press_zoom_key(*ui, cast(Key_Code) #char "+", primary);
    expect_equal(ui_zoom(*ui), 1.25);

    press_zoom_key(*ui, cast(Key_Code) #char "-", primary);
    press_zoom_key(*ui, cast(Key_Code) #char "-", primary);
    expect_equal(ui_zoom(*ui), 1.0);

    // Without the primary key the same characters are not shortcuts.
    press_zoom_key(*ui, cast(Key_Code) #char "=", .{});
    expect_equal(ui_zoom(*ui), 1.0);

    // It stops at the ends of the range.
    for 1..20 press_zoom_key(*ui, cast(Key_Code) #char "=", primary);

    expect_equal(ui_zoom(*ui), 2.0);
    for 1..20 press_zoom_key(*ui, cast(Key_Code) #char "-", primary);

    expect_equal(ui_zoom(*ui), 0.8);

    // The saved zoom comes back, and Actual Size returns to 1.
    press_zoom_key(*ui, cast(Key_Code) #char "=", primary);
    ed.preferences = .{};
    editor_load_preferences(ed);
    expect_equal(ed.preferences.ui_zoom, 0.9);

    press_zoom_key(*ui, cast(Key_Code) #char "0", primary);
    expect_equal(ui_zoom(*ui), 1.0);

    // The menu and the palette offer the same commands.
    expect(contains_palette_item(ed, "Zoom In"));
    expect(contains_palette_item(ed, "Zoom Out"));
    expect(contains_palette_item(ed, "Actual Size"));

    Scratch_Fs.erase(path);
} @test

editor_preferences_load_what_the_file_has_and_report_a_bad_file :: (t: *Test) {
    path := owned_scratch_path(t, "partial_preferences.json");

    game := create_game(.{ window = false, threads = 0 });

    defer destroy_game(game);
    ed := create_editor(game, null, null, .{ preferences_path = path, demo_scene = false });

    defer close_editor(ed);

    // A missing field keeps its default and an unknown one is ignored.
    write_entire_file(path, "{\"ui_zoom\": 2, \"from_a_later_version\": [1]}");
    expect_equal(editor_load_preferences(ed), "");
    expect_equal(ed.preferences.ui_zoom, 2.0);
    expect(ed.preferences.vsync);
    expect_equal(ed.preferences.background_frame_rate, 10);

    // A broken file is reported and changes nothing.
    write_entire_file(path, "{\"ui_zoom\": ");
    expect(editor_load_preferences(ed).count > 0);
    expect_equal(ed.preferences.ui_zoom, 2.0);

    write_entire_file(path, "{\"ui_zoom\": \"big\"}");
    expect(editor_load_preferences(ed).count > 0);
    expect_equal(ed.preferences.ui_zoom, 2.0);

    Scratch_Fs.erase(path);
} @test

contains_palette_item :: (ed: *Editor, label: string) -> bool {
    for palette_items(ed, label) if it.label == label return true;
    return false;
}

editor_idle_frames_do_no_ui_work :: (t: *Test) {
    rig: Editor_Rig;

    editor_ui_start(*rig);
    defer editor_ui_stop(*rig);
    ui := *rig.ui;

    select_only(rig.ed, find_entity(*rig.game.world, "Floor"));
    for 1..3 chrome_settle(*rig);

    // Nothing changed: nothing paints, so nothing needs presenting.
    reset_stats(ui);
    chrome_settle(*rig);
    expect_equal(ui.stats.nodes_painted, 0);
    expect_equal(ui.stats.commands_written, 0);

    // Turning the grid off repaints the viewport's tool buttons, not the rest.
    rig.ed.show_grid = !rig.ed.show_grid;
    reset_stats(ui);
    chrome_settle(*rig);
    expect(ui.stats.nodes_painted > 0 && ui.stats.nodes_painted <= 12);
} @test

// The network popup's error messages are literals, which closing the editor must not free.
editor_ui_closes_after_a_network_message :: (t: *Test) {
    rig: Editor_Rig;

    editor_ui_start(*rig);
    defer editor_ui_stop(*rig);

    set_contents(*rig.ed.net_field, "");
    toolbar_net_join(rig.ed);
    expect(rig.ed.net_message.count > 0);
} @test
