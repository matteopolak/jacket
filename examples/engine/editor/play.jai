// Play, pause, step and stop. Starting to play saves the scene as text (the same text `save_scene`
// writes) and the game's clocks; stopping puts the scene back exactly as it was, whatever the
// simulation did to it. Edits made while playing are discarded with it, so the undo history is cut
// back to where it was when play started.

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

// Starts playing from the edit view, or resumes from pause. The scene is saved first.
editor_play :: (ed: *Editor) {
    game := ed.game;
    if game.state == .PLAYING return;

    if game.state == .EDITING {
        fire_hook(ed, .BEFORE_PLAY);
        take_snapshot(ed);
        game.time.accumulator = 0;
        if ed.hooks.on_play_start ed.hooks.on_play_start(ed);
    }

    game.state = .PLAYING;
    bump_structure(ed);
}

// Pauses a running game. Does nothing in the edit view.
editor_pause :: (ed: *Editor) {
    if ed.game.state != .PLAYING return;

    ed.game.state = .PAUSED;
    bump_structure(ed);
}

// Advances the game by exactly one fixed step at the next frame, pausing first (and saving the
// scene, as play does) when the game is in the edit view.
editor_step :: (ed: *Editor) {
    game := ed.game;

    if game.state == .EDITING {
        fire_hook(ed, .BEFORE_PLAY);
        take_snapshot(ed);
        game.time.accumulator = 0;
        if ed.hooks.on_play_start ed.hooks.on_play_start(ed);
    }

    game.state = .PAUSED;
    step_once(game);
    bump_structure(ed);
}

// Stops playing and restores the scene and the clocks as they were when play started.
editor_stop :: (ed: *Editor) {
    game := ed.game;
    if game.state == .EDITING return;

    game.state = .EDITING;
    game.step_requested = false;

    if ed.has_snapshot restore_snapshot(ed);
    if ed.hooks.on_play_stop ed.hooks.on_play_stop(ed);

    bump_structure(ed);
    fire_hook(ed, .AFTER_PLAY);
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
