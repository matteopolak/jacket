// Opening, saving and replacing scene files: what becomes of the scene, its file, the history and a
// running game, and when the editor asks before unsaved work is lost.

// Two scene files, "first" and "second", with one entity of that name each.
Scene_Files :: struct {
    game: *Game;
    ed: *Editor;
    dir: Fs.Temp_Dir;
    first: string;
    second: string;
}

open_scene_files :: (f: *Scene_Files) {
    f.game = editor_test_game();
    f.ed = editor_test_editor(f.game);

    dir, failure := Fs.make_temp_dir("jacket-scenes-");

    assert(!Fs.failed(failure), "no temporary folder");
    f.dir = dir;

    f.first = write_scene_file(f, "first");
    f.second = write_scene_file(f, "second");
    browser_set_root(f.ed, dir.path);
    expect(editor_open_scene(f.ed, f.first));
}

close_scene_files :: (f: *Scene_Files) {
    close_editor(f.ed);
    destroy_game(f.game);
    Fs.remove_temp_dir(*f.dir);
}

write_scene_file :: (f: *Scene_Files, name: string) -> string {
    path := copy_string(Fs.join(f.dir.path, tprint("%.scene", name)),, temp);

    Fs.write_text(path, tprint("{\"format\":\"jacket-scene\",\"entities\":[{\"id\":0,\"components\":{\"Name\":{\"text\":\"%\"},\"Transform\":{}}}]}", name));

    return path;
}

file_text :: (path: string) -> string {
    text, failure := Fs.read_text(path,, temp);
    expect(!Fs.failed(failure));
    return text;
}

// Loads a file of the root the way the asset browser does, answering its question with yes.
load_in_browser :: (f: *Scene_Files, name: string) -> bool {
    expect_equal(browser_open(f.ed, tprint("d:%.scene", name)), Open_Result.CONFIRM);
    return browser_confirm(f.ed);
}

scene_files_the_browser_opens_a_scene_like_the_menu :: (t: *Test) {
    f: Scene_Files;

    open_scene_files(*f);
    defer close_scene_files(*f);
    ed := f.ed;
    world := *f.game.world;
    before := file_text(f.first);

    // A saved edit, so the saved place in the history is not its start.
    rename_entity(ed, find_entity(world, "first"), "renamed");
    expect(editor_save_scene(ed, f.first));
    first_text := file_text(f.first);

    expect(first_text != before);
    editor_play(ed);

    expect(load_in_browser(*f, "second"));
    expect(!is_playing(ed));
    expect(is_valid(find_entity(world, "second")));
    expect(!is_valid(find_entity(world, "renamed")));
    expect_equal(ed.undo.done.count, 0);
    expect(!scene_is_dirty(ed));

    // Ctrl+S goes to the file that was loaded, not to the one that was open before.
    rename_entity(ed, find_entity(world, "second"), "other");
    save_scene_clicked(ed);
    expect_equal(file_text(f.first), first_text);
    expect(contains(file_text(f.second), "other"));
} @test

scene_files_a_bad_file_changes_nothing :: (t: *Test) {
    f: Scene_Files;

    open_scene_files(*f);
    defer close_scene_files(*f);
    ed := f.ed;
    world := *f.game.world;

    e := find_entity(world, "first");

    rename_entity(ed, e, "renamed");
    select_only(ed, e);

    bad_files := string.["not json {", "[]", "{\"format\":\"other\",\"entities\":[]}", "{}", "{\"entities\":[{\"id\":-4}]}"];

    for text: bad_files {
        path := Fs.join(f.dir.path, "bad.scene");

        Fs.write_text(path, text);
        browser_refresh(ed);

        for from_browser: bool.[false, true] {
            if from_browser expect(!load_in_browser(*f, "bad"));
            else expect(!editor_open_scene(ed, path));

            expect(alive(world, e));
            expect(is_selected(ed, e) && ed.primary == e);
            expect_equal(ed.scene_path, f.first);
            expect(scene_is_dirty(ed));
        }
    }

    // The history still reaches the entity.
    expect(undo(ed));
    expect_equal(get(world, e, Name).text, "first");
    expect(!scene_is_dirty(ed));

    // A running game goes on.
    editor_play(ed);
    expect(!editor_open_scene(ed, Fs.join(f.dir.path, "bad.scene")));
    expect(is_playing(ed));
} @test

scene_files_saving_while_playing_keeps_the_scene_from_before :: (t: *Test) {
    f: Scene_Files;

    open_scene_files(*f);
    defer close_scene_files(*f);
    ed := f.ed;
    world := *f.game.world;

    e := find_entity(world, "first");

    rename_entity(ed, e, "edited");
    expect(editor_save_scene(ed, f.first));
    wanted := file_text(f.first);

    rename_entity(ed, e, "first");
    rename_entity(ed, e, "edited");
    expect(scene_is_dirty(ed));

    editor_play(ed);
    get(world, e, Transform).position.x = 50; // the simulation moved it
    rename_entity(ed, e, "edited while playing");

    expect(editor_save_scene(ed, f.first));
    expect_equal(file_text(f.first), wanted);
    expect(!scene_is_dirty(ed)); // edits made while playing are not part of the scene

    editor_stop(ed);
    expect(!scene_is_dirty(ed));
    expect(undo(ed));
    expect(scene_is_dirty(ed));
} @test

// A timeline preview is on the screen only: neither the game nor the saved file gets it.
scene_files_saving_while_playing_leaves_the_timeline_preview_out :: (t: *Test) {
    f: Scene_Files;

    open_scene_files(*f);
    defer close_scene_files(*f);
    ed := f.ed;
    world := *f.game.world;

    e := spawn_with(world, Name.{ intern("lamp") }, Transform.{}, Light.{ intensity = 3 });

    timeline_set_entity(ed, e);
    track := timeline_add_track(ed, "Light.intensity");

    timeline_add_key(ed, track, 0, 1);
    timeline_add_key(ed, track, 2, 9);
    timeline_scrub(ed, 2);

    editor_play(ed);
    timeline_scrub(ed, 1);
    expect(editor_save_scene(ed, f.first));
    expect(contains(file_text(f.first), "\"intensity\": 3"));

    // What the timeline remembered while playing went with the game.
    get(world, e, Light).intensity = 20;
    editor_stop(ed);
    timeline_restore(ed);
    expect_equal(get(world, e, Light).intensity, 3.0);
} @test

scene_files_the_dirty_mark_knows_which_edit_was_saved :: (t: *Test) {
    f: Scene_Files;

    open_scene_files(*f);
    defer close_scene_files(*f);
    ed := f.ed;
    e := find_entity(*f.game.world, "first");

    rename_entity(ed, e, "a");
    expect(editor_save_scene(ed, f.first));

    undo(ed);
    expect(scene_is_dirty(ed));
    redo(ed);
    expect(!scene_is_dirty(ed));

    // As many steps as at the save, but another scene.
    undo(ed);
    rename_entity(ed, e, "b");
    expect(scene_is_dirty(ed));

    // A drag that goes on after a save folds into the step that was saved.
    position := editor_field(Transform, "position");
    where := component_target(e, component_id(Transform));

    begin_drag(ed);
    set_field_vector(ed, where, position, .{ 1, 0, 0, 0 });
    expect(editor_save_scene(ed, f.first));
    steps := ed.undo.done.count;

    set_field_vector(ed, where, position, .{ 2, 0, 0, 0 });
    end_drag(ed);
    expect_equal(ed.undo.done.count, steps);
    expect(scene_is_dirty(ed));
} @test

scene_files_the_dirty_mark_outlives_forgotten_steps :: (t: *Test) {
    f: Scene_Files;

    open_scene_files(*f);
    defer close_scene_files(*f);
    ed := f.ed;
    e := find_entity(*f.game.world, "first");

    // The oldest step falls off the history, so undoing everything does not reach the opened scene.
    ed.undo.limit = 3;
    for 1..4 rename_entity(ed, e, tprint("name %", it));

    while undo(ed) {}

    expect_equal(get(*f.game.world, e, Name).text, "name 1");
    expect(scene_is_dirty(ed));
} @test

scene_files_undo_while_playing_stops_at_the_edits_from_before :: (t: *Test) {
    f: Scene_Files;

    open_scene_files(*f);
    defer close_scene_files(*f);
    ed := f.ed;
    world := *f.game.world;
    e := find_entity(world, "first");

    rename_entity(ed, e, "a");
    rename_entity(ed, e, "b");

    editor_play(ed);
    expect(!can_undo(ed));
    expect_equal(undo_label(ed), "");
    expect(!undo(ed));

    rename_entity(ed, e, "while playing");
    expect(can_undo(ed));
    expect(undo(ed));
    expect(!undo(ed));
    expect_equal(get(world, e, Name).text, "b");

    editor_stop(ed);
    expect_equal(ed.undo.done.count, 2);
    expect(undo(ed));
    expect_equal(get(world, e, Name).text, "a");
    expect(undo(ed));
    expect_equal(get(world, e, Name).text, "first");
} @test

// Many edits while playing push the history past its limit: only their own steps are forgotten.
scene_files_edits_while_playing_do_not_push_out_the_history :: (t: *Test) {
    f: Scene_Files;

    open_scene_files(*f);
    defer close_scene_files(*f);
    ed := f.ed;
    world := *f.game.world;
    e := find_entity(world, "first");

    ed.undo.limit = 3;
    rename_entity(ed, e, "a");
    rename_entity(ed, e, "b");

    editor_play(ed);
    for 1..6 rename_entity(ed, e, tprint("play %", it));

    editor_stop(ed);
    expect_equal(ed.undo.done.count, 2);
    expect_equal(get(world, e, Name).text, "b");
    expect(undo(ed));
    expect(undo(ed));
    expect_equal(get(world, e, Name).text, "first");
} @test

// Applying a prefab forgets the history. Edits made after that while playing still go with the game.
scene_files_stop_drops_edits_made_after_the_history_was_forgotten :: (t: *Test) {
    f: Scene_Files;

    open_scene_files(*f);
    defer close_scene_files(*f);
    ed := f.ed;
    e := find_entity(*f.game.world, "first");

    rename_entity(ed, e, "a");
    rename_entity(ed, e, "b");
    editor_play(ed);
    clear_undo(ed);
    rename_entity(ed, e, "c");
    expect(can_undo(ed));
    editor_stop(ed);

    expect_equal(ed.undo.done.count, 0);
    expect_equal(get(*f.game.world, e, Name).text, "b");
} @test

// A drag that is still open when play starts must not change the step from before play.
scene_files_a_drag_across_play_leaves_the_step_before_it :: (t: *Test) {
    f: Scene_Files;

    open_scene_files(*f);
    defer close_scene_files(*f);
    ed := f.ed;
    world := *f.game.world;
    e := find_entity(world, "first");
    position := editor_field(Transform, "position");
    where := component_target(e, component_id(Transform));

    begin_drag(ed);
    set_field_vector(ed, where, position, .{ 1, 0, 0, 0 });
    editor_play(ed);
    set_field_vector(ed, where, position, .{ 7, 0, 0, 0 });
    end_drag(ed);
    editor_stop(ed);

    undo(ed);
    redo(ed);
    expect_equal(get(world, e, Transform).position.x, 1.0);
} @test

scene_files_new_and_open_ask_when_work_would_be_lost :: (t: *Test) {
    f: Scene_Files;

    open_scene_files(*f);
    defer close_scene_files(*f);
    ed := f.ed;
    world := *f.game.world;
    ctrl := Modifiers.{ ctrl = true, super = true }; // the main modifier of every system

    rename_entity(ed, find_entity(world, "first"), "edited");

    editor_shortcut(ed, #char "N", ctrl);
    expect(is_valid(find_entity(world, "edited")));
    expect(ed.browser.pending != .NONE);
    expect(contains(browser_question(ed), "first.scene"));

    browser_cancel(ed);
    expect(is_valid(find_entity(world, "edited")));

    ed.path_action = .OPEN_SCENE;
    set_contents(*ed.path_edit, f.second);
    path_confirmed(ed);
    expect(is_valid(find_entity(world, "edited")));
    expect(contains(browser_question(ed), "second.scene"));
    expect(browser_confirm(ed));
    expect(is_valid(find_entity(world, "second")));
    expect_equal(ed.scene_path, f.second);

    // With nothing to lose there is no question.
    editor_shortcut(ed, #char "N", ctrl);
    expect(ed.browser.pending == .NONE);
    expect_equal(scene_entities(world).count, 0);
    expect_equal(ed.scene_path, "");
} @test

scene_files_closing_the_window_asks_when_work_would_be_lost :: (t: *Test) {
    rig: Editor_Rig;

    editor_ui_start(*rig);
    defer editor_ui_stop(*rig);
    ed := rig.ed;
    ui := *rig.ui;

    // What the window system does when the user closes the window.
    close_window_by_hand :: (ui: *UI_State) -> bool {
        asked := ui.windows[0].on_close;
        return !asked.proc || asked.proc(asked.data, ui, MAIN_WINDOW);
    }

    expect(close_window_by_hand(ui));

    rename_entity(ed, find_entity(*rig.game.world, "Crate"), "Edited");
    expect(!close_window_by_hand(ui));
    chrome_settle(*rig);
    click(ui, find_label(ui, "Cancel"));
    chrome_settle(*rig);
    expect(!ui.quit);
    expect(find_label(ui, "Close Without Saving") == null);

    // A question that replaces another shows its own text and answers.
    editor_shortcut(ed, #char "N", .{ ctrl = true, super = true });
    chrome_settle(*rig);
    expect(!close_window_by_hand(ui));
    chrome_settle(*rig);
    click(ui, find_label(ui, "Close Without Saving"));
    chrome_settle(*rig);
    expect(ui.quit);
    expect(is_valid(find_entity(*rig.game.world, "Edited")));
} @test

scene_files_saving_while_playing_replaces_the_old_file :: (t: *Test) {
    f: Scene_Files;

    open_scene_files(*f);
    defer close_scene_files(*f);
    ed := f.ed;
    old := Fs.join(f.dir.path, "first.old",, temp);

    // Another name for the file of before: written in place, it would change too.
    assert(file_link(old, f.first));
    before := file_text(old);

    rename_entity(ed, find_entity(*f.game.world, "first"), "renamed");

    editor_play(ed);
    expect(editor_save_scene(ed, f.first));
    editor_stop(ed);

    expect(contains(file_text(f.first), "renamed"));
    expect_equal(file_text(old), before);
} @test
