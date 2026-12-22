// The editor itself: its state, the dock of panes, and the frame loop.

// Procedures the editor calls at points of the play cycle, so subsystems that keep state of their
// own (physics) can save and restore it with the scene.
Editor_Hooks :: struct {
    on_play_start: (ed: *Editor);
    on_play_stop: (ed: *Editor);
}

// A procedure told that a raw struct the editor edits (render settings, theme) changed.
Raw_Change_Handler :: struct {
    proc: (data: *void, raw: *u8);
    data: *void;
}

// What the viewport pane knows about itself.
Viewport_State :: struct {
    width: int = 640; // the pane's size in pixels (what `on_resize` last said)
    height: int = 360;
    flying: bool; // the right button is down: the pointer looks, WASD moves
    right_travel: float; // how far the pointer moved since the right press: a short one is a click
    move: Vec3; // the movement keys now held (x right, y up, z forward)
    fast: bool;
    pointer_x: float;
    pointer_y: float;
    dragging_gizmo: bool;
    down_x: float; // where a left press began, to tell a click from a drag
    down_y: float;
    left_down: bool;
    orbiting: bool; // alt and the left button: turning around the pivot
    panning: bool; // the middle button
    marquee: bool; // a left drag from empty space: selecting by rectangle
    focus_when_built: bool; // the pane was behind another tab when play started: it takes the keyboard once it is there
    view_hot: int = -2; // the orientation widget's part under the pointer (-1 its centre, -2 none)
}

// Everything the editor is: the game it edits and the state its panes share.
Editor :: struct {
    game: *Game;
    config: Editor_Config;
    ui: *UI_State; // the first window's UI; null when the editor runs without one
    dock: *Dock;
    scope: *Scope; // owns the widgets, signals and effects `editor_build` made; `close_editor` frees it with the UI still alive
    gpu: *Gpu; // the UI's GPU, when there is one
    renderer: *Engine_Renderer;
    owns_renderer: bool;
    viewport_target: Gpu_Texture;
    viewport_frames: Frame_Queue; // the viewport's frames the GPU has not finished
    viewport_view: *Signal(WGPUTextureView);
    viewport_node: *Node;
    viewport_toolbar: *Node; // the bar of tools along the top of the viewport
    viewport_overlay: *Node; // painted over the view: gizmo, marquee, orientation widget

    // Shared state.
    selection: [..] Entity;
    primary: Entity;
    focus_entity: Entity; // the entity the hierarchy last scrolled to
    undo: Undo_Stack;
    structure_rev: int; // bumped when what panes list changes
    values_rev: int; // bumped when a value inside a component changes
    selection_rev: int;
    structure_signal: *Signal(int);
    values_signal: *Signal(int);
    published_structure: int;
    published_values: int;
    published_console: int;
    on_raw_change: Raw_Change_Handler;

    // Play.
    snapshot: string;
    snapshot_entities: [..] Entity;
    snapshot_time: Game_Time;
    undo_mark: s64; // how many steps the history had when play started
    has_snapshot: bool;
    edit_camera: Fly_Camera; // the editor's own camera, put back by Stop
    game_camera: Fly_Camera; // the game's camera as `camera` last followed it
    left_game_camera: bool; // the camera was moved while paused, so it no longer follows the game's
    hooks: Editor_Hooks;
    physics_bytes: [..] u8;

    // Viewport.
    camera: Fly_Camera;
    viewport: Viewport_State;
    gizmo: Gizmo;
    show_grid := true;
    show_scene_gizmos := true; // light, camera and collider outlines in the viewport

    thumbnails: Thumbnails; // pictures of assets for the browser and the inspector
    retired_target: Gpu_Texture; // the last frame's target after a resize, freed one frame later

    // Panes.
    collapsed: [..] Entity; // folded entities of the hierarchy
    hierarchy_filter: Text_Edit;
    rename_edit: Text_Edit;
    renaming: Entity; // the entity whose row shows the rename field
    renaming_selection: int; // the selection when renaming began: a new selection ends it
    hierarchy_drop: *Signal(Hierarchy_Drop_State);
    hierarchy_add_button: *Node;
    create_items: Create_Items;
    component_picks: [..] Component_Pick;
    pane_picks: [EDITOR_PANES.count] Pane_Pick;
    scene_path: string; // the open scene's file ("" until saved)
    saved_step: u64; // `scene_step` when the scene was last saved or opened
    path_edit: Text_Edit;
    path_action: Path_Action;
    path_popup: Popup;
    network_button: *Node;
    network_popup: Popup;
    shown_fps: int; // the status bar's frame rate, refreshed every 30 frames
    console: Console_State;
    console_filter: Text_Edit;
    console_rev: int;
    console_signal: *Signal(int);
    frame_signal: *Signal(s64);
    overlay_signal: *Signal(u64); // `overlay_key`: the viewport overlay paints when it changes
    tools_signal: *Signal(u64); // `tool_state_key`: the viewport's tool buttons paint when it changes
    browser: Asset_Browser;
    theme: Theme;
    preferences: Editor_Preferences;
    theme_path: Text_Edit;
    theme_status: string;
    last_ui_time: float64; // when the timer-driven frame last ran
    net: *Net_Mod.Net;
    net_field: Text_Edit;
    net_message: string; // a literal from `editor_net_host` or `editor_net_join`, so never freed
    timeline: Timeline;
    render_settings: Render_Settings;
    last_frame_dt: float;
    frames: s64;
    scripts: Editor_Scripts; // the project's scripts and their build (scripts.jai)
    plugins: Editor_Plugins; // what the project's `editor/` files registered (plugins.jai)
}

// Options for `create_editor`.
Editor_Config :: struct {
    layout_path := "editor_layout.json"; // where the dock layout is saved and loaded
    preferences_path := "editor_preferences.json"; // where the preferences are saved and loaded
    theme_dir := "."; // where theme files are written
    demo_scene := true; // fill an empty world with the procedural demo scene
    external_mount := false; // the caller mounts `editor_build` itself (as `run_app`'s build proc)
    drive_frames := false; // the UI's own timers call `editor_frame` (for `run_app`, which has no frame hook)
}

// Makes an editor for a game. With a `ui` the panes are built into a dock and mounted in it; with
// none the editor is just its models (selection, undo, play, picking), which is what most tests use.
// `gpu` is the UI's GPU: when given, the editor makes a renderer on its device for the viewport.
// Release it with `close_editor`.
create_editor :: (game: *Game, ui: *UI_State = null, gpu: *Gpu = null, config := Editor_Config.{}) -> *Editor {
    ed := New(Editor);
    ed.game = game;
    ed.ui = ui;
    ed.gpu = gpu;
    ed.config = config;

    register_builtin_components();
    enable_physics(game); // so a scene with rigid bodies simulates when Play starts
    enable_navigation(game);

    // The game has no way to remove a system, so the editor is found through a service that
    // `close_editor` empties; a game can hold one editor at a time.
    for *game.services if it.name == "editor" it.data = ed;

    if !find_service(game, "editor") {
        add_service(game, "editor", ed);
        add_system(game, "editor render", .RENDER, editor_render_system, order = 1000, edit_mode = true);
    }

    ed.plugins.layout = plugin_layout_stamp();
    ed.plugins.pane_build = plugin_pane_build;

    ed.hooks.on_play_start = default_play_start;
    ed.hooks.on_play_stop = default_play_stop;

    if config.demo_scene && entity_count(*game.world) == 0 load_demo_scene(game);

    update_world_matrices(*game.world);

    game.state = .EDITING;

    if gpu create_viewport_renderer(ed);
    if ui build_editor_ui(ed);

    return ed;
}

// Releases the editor and everything it owns, including the widgets it built (not the game, the UI or the GPU).
// The UI must still be alive; free it afterwards.
close_editor :: (ed: *Editor) {
    if ed.scope {
        push_ui(ed.ui);
        free(ed.scope);
        pop_ui();
        ed.scope = null;
    }

    for *ed.game.services if it.name == "editor" && it.data == ed it.data = null;

    timeline_restore(ed);
    destroy_viewport_renderer(ed);

    free(*ed.gizmo);
    free(*ed.thumbnails);
    free_undo(*ed.undo);
    free_timeline(*ed.timeline);
    array_free(ed.selection);
    array_free(ed.snapshot_entities);
    array_free(ed.physics_bytes);
    Basic.free(ed.snapshot.data);
    free_editor_panes(ed);
    free_editor_plugins(ed);
    free_editor_scripts(ed);

    Basic.free(ed);
}

// Saves the physics state when play starts, if the game has physics.
default_play_start :: (ed: *Editor) {
    ed.physics_bytes.count = 0;
    if physics(ed.game) save_physics(ed.game, *ed.physics_bytes);
}

// Puts the physics state back when play stops.
default_play_stop :: (ed: *Editor) {
    if physics(ed.game) && ed.physics_bytes.count load_physics(ed.game, ed.physics_bytes);
}

// Runs one frame: the game ticks by `dt` (simulating only while playing, or for one step), the
// camera flies, the timeline plays, the overlays are drawn and the viewport renders.
editor_frame :: (ed: *Editor, dt: float) {
    game := ed.game;

    ed.frames += 1;
    ed.last_frame_dt = dt;

    end_plugin_actions(ed);
    sync_plugin_panes(ed);

    prune_selection(ed);
    viewport_update(ed, dt);
    timeline_tick(ed, dt);

    tick(game, dt); // renders the viewport in its RENDER stage (`editor_render_system`)
    thumbnail_tick(ed);

    console_poll(ed);
    scripts_tick(ed);
    browser_tick(ed);
    publish_changes(ed);
}

// The editor's part of the game's RENDER stage: the overlays and the viewport. Rendering inside the
// game's frame lets the profiler count its draws and time with that frame.
editor_render_system :: (game: *Game) {
    ed := cast(*Editor) find_service(game, "editor");
    if !ed return;

    follow_game_camera(ed);

    game.debug.depth_test = true; // the gizmo is drawn over the view by the UI, not with these lines
    if game.state != .PLAYING draw_viewport_overlays(ed);

    draw_navigation_overlay(ed);
    render_viewport(ed);
}

// Tells the UI what changed since the last frame: panes that read the revision signals update.
publish_changes :: (ed: *Editor) {
    if ed.structure_signal && ed.published_structure != ed.structure_rev {
        ed.published_structure = ed.structure_rev;
        set(ed.structure_signal, ed.structure_rev);
    }

    if ed.frame_signal set(ed.frame_signal, ed.frames);
    if ed.overlay_signal set(ed.overlay_signal, overlay_key(ed));
    if ed.tools_signal set(ed.tools_signal, tool_state_key(ed));

    if ed.values_signal && ed.published_values != ed.values_rev {
        ed.published_values = ed.values_rev;
        set(ed.values_signal, ed.values_rev);
    }
}

// The panes: their ids, titles and builders.
Pane_Info :: struct {
    id: string;
    title: string;
    build: (ed: *Editor);
}

EDITOR_PANES :: Pane_Info.[
    .{ "viewport", "Viewport", build_viewport_pane },
    .{ "hierarchy", "Hierarchy", build_hierarchy_pane },
    .{ "inspector", "Inspector", build_inspector_pane },
    .{ "assets", "Assets", build_assets_pane },
    .{ "console", "Console", build_console_pane },
    .{ "profiler", "Profiler", build_profiler_pane },
    .{ "render", "Render", build_render_pane },
    .{ "physics", "Physics", build_physics_pane },
    .{ "navigation", "Navigation", build_navigation_pane },
    .{ "timeline", "Timeline", build_timeline_pane },
    .{ "scripts", "Scripts", build_scripts_pane },
    .{ "theme", "Theme", build_theme_pane },
    .{ "preferences", "Preferences", build_preferences_pane },
];

// The layout the editor starts with: the hierarchy on the left, the viewport over the assets,
// console, profiler and timeline in the middle, the inspector over the settings on the right.
DEFAULT_LAYOUT :: #string END
{"areas":[{"root":{"axis":"horizontal","ratio":0.2,
 "first":{"tabs":["hierarchy"]},
 "second":{"axis":"horizontal","ratio":0.72,
  "first":{"axis":"vertical","ratio":0.64,"first":{"tabs":["viewport"]},"second":{"tabs":["assets","console","scripts","profiler","timeline"],"active":0}},
  "second":{"axis":"vertical","ratio":0.62,"first":{"tabs":["inspector"]},"second":{"tabs":["render","physics","navigation","theme"],"active":0}}}}}]}
END

// Builds the dock, the toolbar and every pane into the editor's UI.
build_editor_ui :: (ed: *Editor) {
    ed.theme = editor_theme();
    ed.dock = create_dock(ed.ui);
    ed.on_raw_change = .{ editor_raw_changed, ed };

    set_contents(*ed.theme_path, tprint("%/theme.json", ed.config.theme_dir));
    set_contents(*ed.net_field, "7777");

    if !ed.config.external_mount mount(ed.ui, ed, editor_build);
}

// Declares the editor's whole UI: the signals the panes read, every pane, the toolbar and the dock,
// then restores the layout. This is the build procedure `create_editor` mounts, or the one a
// caller with `external_mount` hands to `run_app`.
editor_build :: (ed: *Editor) {
    // The widgets' cleanups read the editor, so they run in `close_editor`, before the editor is freed, and not
    // when the UI is freed.
    ed.scope = scope();
    push_scope(ed.scope);
    defer pop_scope();

    ed.structure_signal = signal(0);
    ed.values_signal = signal(0);
    ed.console_signal = signal(0);
    ed.frame_signal = signal(cast(s64) 0);
    ed.overlay_signal = signal(cast(u64) 0);
    ed.tools_signal = signal(cast(u64) 0);
    ed.viewport_view = signal(cast(WGPUTextureView) null);

    for pane: EDITOR_PANES dock_pane(ed.dock, pane.id, pane.title, ed, pane.build);
    for ed.plugins.panes dock_pane(ed.dock, it.id, it.title, it, ed.plugins.pane_build);

    dock_central(ed.dock, "viewport"); // the viewport takes the space a bigger window gives

    for column(.{ grow = 1 }) {
        build_menu_bar(ed);
        build_toolbar(ed);
        dock_view(ed.dock);
        build_status_bar(ed);
    }

    ed.ui.on_key = .{ editor_global_key, ed };
    set_close_handler(ed.ui, MAIN_WINDOW, close_handler(ed, ask_close));

    error := dock_load(ed.dock, DEFAULT_LAYOUT);
    if error.count log("layout: %", error, level = .WARNING);

    editor_load_layout(ed);

    // A layout does not know the plugins' panes: they show where a new pane goes.
    for ed.plugins.panes if !dock_is_open(ed.dock, it.id) dock_select(ed.dock, it.id);

    editor_load_preferences(ed);
    apply_preferences(ed);
    apply_saved_theme(ed);

    if ed.config.drive_frames {
        ed.last_ui_time = ed.ui.now;
        after(frame_interval(ed.preferences, app_focused(ed.ui)), handler(ed, editor_timer_frame));
    }
}

// One frame from the UI's timer: runs `editor_frame` by the time since the last one, and sets the
// next timer. The UI loop wakes for it, so the editor keeps rendering without input.
editor_timer_frame :: (ed: *Editor) {
    now := ed.ui.now;
    dt := cast(float) clamp(now - ed.last_ui_time, 0.0, 0.1);

    ed.last_ui_time = now;

    editor_frame(ed, dt);
    after(frame_interval(ed.preferences, app_focused(ed.ui)), handler(ed, editor_timer_frame));
}

// Called when a raw struct the editor edits changes: the theme goes live, the renderer takes new settings.
editor_raw_changed :: (data: *void, raw: *u8) {
    ed := cast(*Editor) data;
    if raw == cast(*u8) *ed.theme apply_theme(ed);

    if raw == cast(*u8) *ed.preferences {
        apply_preferences(ed);
        editor_save_preferences(ed);
    }
}

// Shortcuts that work in every pane, not while typing: the tools, framing, undo, redo, duplicate
// and delete (see `editor_shortcut`). While the game has the keyboard, only those for play and pause.
editor_global_key :: (data: *void, ui: *UI_State, event: Input_Event) -> bool {
    ed := cast(*Editor) data;

    if event.kind != .KEY || event.repeat return false;
    if game_has_keyboard(ed) return is_play_shortcut(event.key, event.mods) && editor_shortcut(ed, event.key, event.mods);
    if zoom_shortcut(ed, event.key, event.mods) return true;
    if browser_has_focus(ed) return false;
    if ui.focus && (ui.focus.role == .TEXT_FIELD || ui.focus.role == .TEXT_EDITOR) return false;

    return editor_shortcut(ed, event.key, event.mods);
}

// Releases what the panes hold (text edits, signals live in the UI).
free_editor_panes :: (ed: *Editor) {
    free_browser(ed);
    free(*ed.hierarchy_filter);
    free(*ed.rename_edit);
    free(*ed.path_edit);
    array_free(ed.component_picks);
    Basic.free(ed.scene_path.data);
    free(*ed.console_filter);
    free(*ed.theme_path);
    free(*ed.net_field);
    editor_net_stop(ed);
    array_free(ed.collapsed);
    Basic.free(ed.theme_status.data);

    if ed.ui {
        ed.ui.on_key = .{};
        set_close_handler(ed.ui, MAIN_WINDOW, .{});
    }
}

// --- Layout and windows ---

// Writes the dock layout to `config.layout_path`. Returns false when the file cannot be written.
editor_save_layout :: (ed: *Editor) -> bool {
    if !ed.dock return false;

    text := dock_save(ed.dock, true);
    defer Basic.free(text.data);

    return write_entire_file(ed.config.layout_path, text);
}

// Restores the layout saved by `editor_save_layout`, if there is one. Returns an error message,
// empty when it worked or there was no file.
editor_load_layout :: (ed: *Editor) -> string {
    if !ed.dock return "";

    text, ok := read_entire_file(ed.config.layout_path);
    if !ok return "";

    defer Basic.free(text.data);

    return dock_load(ed.dock, text);
}

// Puts every pane back where the default layout has it.
editor_reset_layout :: (ed: *Editor) -> string {
    if !ed.dock return "";
    return dock_load(ed.dock, DEFAULT_LAYOUT);
}

// Moves a pane into a window of its own at a screen position.
editor_detach_pane :: (ed: *Editor, id: string, x: float = 120, y: float = 120) -> Window_Id {
    if !ed.dock return .{};
    return dock_detach(ed.dock, id, x, y);
}

// Puts a pane that was detached back into the main window's dock (beside the viewport's tabs).
editor_attach_pane :: (ed: *Editor, id: string) {
    if !ed.dock return;

    window := dock_window(ed.dock, id);
    if window == .{} return;

    dock_redock(ed.dock, window);
    dock_select(ed.dock, id);
}
