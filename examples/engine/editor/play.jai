// Play, pause, step and stop. Starting to play saves the scene as text (the same text `save_scene`
// writes) and the game's clocks; stopping puts the scene back exactly as it was, whatever the
// simulation did to it. Edits made while playing are discarded with it, so the undo history is cut
// back to where it was when play started.
//
// While the game plays, the viewport shows it through the game's own camera and passes it the keyboard
// and the pointer. Pausing gives the viewport back to the editor, and stopping puts the editor's camera
// back where it was.

// Whether the game is running or paused inside a play session (not in the edit view).
is_playing :: (ed: *Editor) -> bool {
    return ed.game.state != .EDITING;
}

// The entities of the world that a scene file holds, in the order it holds them: ascending index,
// skipping `Editor_Only` ones. The list is in temporary storage.
scene_entities :: (world: *World) -> [..] Entity {
    list: [..] Entity;
    list.allocator = temp;

    for record, index: world.records {
        if record.archetype < 0 continue;

        e := Entity.{ cast(u32) index, record.generation };
        if has(world, e, Editor_Only) continue;

        array_add(*list, e);
    }

    return list;
}

// Saves the scene, the clocks and the history position: what `editor_stop` restores.
take_snapshot :: (ed: *Editor) {
    game := ed.game;

    timeline_restore(ed); // its preview is only on the screen, not in the scene
    Basic.free(ed.snapshot.data);
    ed.snapshot = scene_to_string(*game.world, *game.assets);

    ed.snapshot_entities.count = 0;
    for scene_entities(*game.world) array_add(*ed.snapshot_entities, it);

    ed.snapshot_time = game.time;
    ed.undo_mark = ed.undo.done.count;
    ed.has_snapshot = true;
}

// Leaves the edit view: saves the scene and the editor's camera, and starts the game from the scene.
begin_play_session :: (ed: *Editor) {
    fire_hook(ed, .BEFORE_PLAY);
    release_viewport_pointer(ed);
    take_snapshot(ed);
    ed.edit_camera = ed.camera;
    ed.left_game_camera = false;
    ed.game.time.accumulator = 0;
    if ed.hooks.on_play_start ed.hooks.on_play_start(ed);
}

// Starts playing from the edit view, or resumes from pause. The scene is saved first. The viewport
// gets the keyboard, so the game can be played at once.
editor_play :: (ed: *Editor) {
    game := ed.game;
    if game.state == .PLAYING return;

    if game.state == .EDITING begin_play_session(ed);
    else release_viewport_pointer(ed);

    ed.left_game_camera = false;
    game.state = .PLAYING;
    give_game_input(ed);
    bump_structure(ed);
}

// Pauses a running game. Does nothing in the edit view.
editor_pause :: (ed: *Editor) {
    if ed.game.state != .PLAYING return;

    ed.game.state = .PAUSED;
    take_game_input(ed);
    bump_structure(ed);
}

// Advances the game by exactly one fixed step at the next frame, pausing first (and saving the
// scene, as play does) when the game is in the edit view.
editor_step :: (ed: *Editor) {
    game := ed.game;

    if game.state == .EDITING begin_play_session(ed);
    if game.state == .PLAYING take_game_input(ed);

    game.state = .PAUSED;
    step_once(game);
    bump_structure(ed);
}

// Stops playing and restores the scene, the clocks and the editor's camera as they were when play started.
editor_stop :: (ed: *Editor) {
    game := ed.game;
    if game.state == .EDITING return;

    release_viewport_pointer(ed);
    take_game_input(ed);
    game.state = .EDITING;
    game.step_requested = false;
    ed.camera = ed.edit_camera;

    if ed.has_snapshot restore_snapshot(ed);
    if ed.hooks.on_play_stop ed.hooks.on_play_stop(ed);

    bump_structure(ed);
    fire_hook(ed, .AFTER_PLAY);
}

// --- The game in the viewport ---

// Keeps the viewport's camera on the game's while the game is not being edited, so the editor's rays,
// gizmos and picking agree with the picture. A camera moved while paused stays where it was put until
// the game goes on.
follow_game_camera :: (ed: *Editor) {
    if !is_playing(ed) return;

    if ed.game.state == .PAUSED && !same_view(ed.camera, ed.game_camera) ed.left_game_camera = true;
    if ed.left_game_camera return;

    look_through(*ed.camera, game_view(ed.game));
    ed.game_camera = ed.camera;
}

// What the viewport draws: the game's own view while playing, else the editor's camera.
viewport_view :: (ed: *Editor) -> Render_View {
    if is_playing(ed) && !ed.left_game_camera return game_view(ed.game);
    return camera_render_view(ed.camera);
}

// Whether keys go to the game: it plays and the viewport has the keyboard. Without a UI there is no
// other pane, so a playing game always has it.
game_has_keyboard :: (ed: *Editor) -> bool {
    if ed.game.state != .PLAYING return false;
    if !ed.ui return true;

    node := ed.viewport_node;
    return node && node.ui.focus == node && app_focused(ed.ui);
}

// Shows the viewport and gives it the keyboard, with no key held yet and the mouse where the pointer is.
give_game_input :: (ed: *Editor) {
    input := *ed.game.input;

    release_all(input);
    input.mouse = .{ ed.viewport.pointer_x, ed.viewport.pointer_y };
    end_frame(input);

    if !ed.dock return;

    if dock_selected(ed.dock, "viewport") && ed.viewport_node {
        focus_node(ed.viewport_node.ui, ed.viewport_node);
    } else {
        ed.viewport.focus_when_built = true;
        dock_select(ed.dock, "viewport");
    }
}

// The game no longer gets input: it lets go of every key and button it held.
take_game_input :: (ed: *Editor) {
    release_all(*ed.game.input);
    ed.game.input.has_focus = false;
}

// Passes what happened in the viewport to the game, as a window of its own would.
game_input :: (ed: *Editor, event: Gpu_View_Event) {
    input := *ed.game.input;

    if event.kind == {
        case .MOVE;
            mouse_move(input, event.x, event.y);
        case .DOWN;
            mouse_move(input, event.x, event.y);
            mouse_button(input, engine_button(event.button), true);
        case .UP;
            mouse_move(input, event.x, event.y);
            mouse_button(input, engine_button(event.button), false);
        case .WHEEL;
            mouse_wheel(input, wheel_notches(event));
        case .KEY;
            key := engine_key(event.key);
            if key != .NONE && !event.repeat key_event(input, key, true);
        case .KEY_UP;
            key := engine_key(event.key);
            if key != .NONE key_event(input, key, false);
        case .TEXT;
            text_input(input, event.character);
        case .FOCUS_LOST;
            release_all(input);
    }

    ed.viewport.pointer_x = event.x;
    ed.viewport.pointer_y = event.y;
}

// The engine's key for a mouse button.
engine_button :: (button: Mouse_Button) -> Key {
    if #complete button == {
        case .LEFT; return .MOUSE_LEFT;
        case .RIGHT; return .MOUSE_RIGHT;
        case .MIDDLE; return .MOUSE_MIDDLE;
    }
}

// Replaces the world with the saved scene. Entity handles change, so the history, the selection and
// the snapshot's own list are rewritten from old to new by position.
restore_snapshot :: (ed: *Editor) {
    game := ed.game;
    world := *game.world;

    // Edits made while playing are gone with the scene: cut the history back.
    while ed.undo.done.count > ed.undo_mark {
        command := pop(*ed.undo.done);
        free_command(*command);
    }

    for *ed.undo.undone free_command(it);

    ed.undo.undone.count = 0;

    // What the timeline remembers of the entity is from the game that ends here.
    timeline_release_capture(*ed.timeline);

    clear(world);

    // Give every saved entity its old index and generation back: the free list hands the saved
    // indices out lowest first (the scene loads in that order) and each slot's generation is set
    // so that spawning makes the old handle again. Physics, the history and the selection all hold
    // those handles, so nothing needs rewriting and the scene text comes out identical.
    world.free_slots.count = 0;

    for 1..world.records.count {
        index := world.records.count - it;
        saved := false;

        for ed.snapshot_entities if it.index == cast(u32) index {
            saved = true;
            break;
        }

        if !saved && world.records[index].archetype < 0 array_add(*world.free_slots, cast(u32) index);
    }

    for 1..ed.snapshot_entities.count {
        handle := ed.snapshot_entities[ed.snapshot_entities.count - it];
        world.records[handle.index].generation = handle.generation - 1;
        array_add(*world.free_slots, handle.index);
    }

    result := load_scene(game, ed.snapshot);

    // If anything about that went differently, rewrite handles by position as a fallback.
    if result.ok remap_handles(ed, ed.snapshot_entities, result.entities);

    ed.snapshot_entities.count = 0;
    for result.entities array_add(*ed.snapshot_entities, it);

    game.time = ed.snapshot_time;
    game.time.accumulator = 0;
    ed.has_snapshot = false;

    after_scene_change(ed, true);
}
