// The viewport while the game plays: the game's own camera, the keyboard and the pointer go to the
// game, and Stop gives the editor its camera, its keys and its overlays back.

#import "Basic";
#import "Extensions/Linear";
#import "Input";
#import "Extensions/Testing";
#import "Extensions/UI";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";
#import,dir "../editor";

Play_Rig :: struct {
    game: *Game;
    ui: UI_State;
    ed: *Editor;
    camera: Entity;
}

// An editor with a scene of one camera, its own camera moved somewhere else.
play_rig_start :: (rig: *Play_Rig) {
    rig.game = create_game(.{ window = false, threads = 0 });
    rig.ui = headless(.{ width = 1400, height = 900 });
    rig.ed = create_editor(rig.game, *rig.ui, null, .{ layout_path = "", preferences_path = "", demo_scene = false });
    rig.camera = spawn_with(*rig.game.world, Transform.{ position = .{ 3, 4, 5 }, rotation = quat_euler(-0.3, 1.2, 0) }, Camera.{ fov = 40, priority = 5 });
    update_world_matrices(*rig.game.world);
    dock_select(rig.ed.dock, "viewport");
    frame_all(*rig.ui);
    orbit(*rig.ed.camera, 200, 80);
}

play_rig_stop :: (rig: *Play_Rig) {
    close_editor(rig.ed);
    free(*rig.ui);
    destroy_game(rig.game);
}

play_rig_frame :: (rig: *Play_Rig) {
    editor_frame(rig.ed, 1.0 / 60);
    frame_all(*rig.ui);
}

play_shows_the_games_camera_and_stop_restores_the_editors :: (t: *Test) {
    rig: Play_Rig;

    play_rig_start(*rig);
    defer play_rig_stop(*rig);
    ed := rig.ed;
    before := ed.camera;

    expect(length(viewport_view(ed).position - before.position) < 0.001);

    editor_play(ed);
    play_rig_frame(*rig);
    view := viewport_view(ed);

    expect(view.position == .{ 3, 4, 5 } && view.fov == 40);
    expect(length(ed.camera.position - Vec3.{ 3, 4, 5 }) < 0.001);
    expect(abs(ed.camera.yaw - 1.2) < 0.001 && abs(ed.camera.pitch + 0.3) < 0.001);

    // It follows the game's camera as the game moves it.
    get(*rig.game.world, rig.camera, Transform).position = .{ 7, 1, 2 };
    play_rig_frame(*rig);
    expect(viewport_view(ed).position == .{ 7, 1, 2 });

    // Paused, the picture stays until the editor's camera is moved, and Play goes back to the game's.
    editor_pause(ed);
    play_rig_frame(*rig);
    expect(viewport_view(ed).position == .{ 7, 1, 2 });
    pan(*ed.camera, 50, 0, ed.viewport.height);
    play_rig_frame(*rig);
    expect(length(viewport_view(ed).position - Vec3.{ 7, 1, 2 }) > 0.01);
    editor_play(ed);
    play_rig_frame(*rig);
    expect(viewport_view(ed).position == .{ 7, 1, 2 });

    editor_stop(ed);
    play_rig_frame(*rig);
    expect(same_view(ed.camera, before) && ed.camera.distance == before.distance);
    expect(get(*rig.game.world, rig.camera, Transform).position == .{ 3, 4, 5 });
} @Test

playing_passes_keys_and_the_pointer_to_the_game :: (t: *Test) {
    rig: Play_Rig;

    play_rig_start(*rig);
    defer play_rig_stop(*rig);
    ed := rig.ed;
    ui := *rig.ui;
    input := *rig.game.input;
    box := create_entity(ed, .BOX);

    select_only(ed, box);
    mode := ed.gizmo.mode;

    // The toolbar's button plays, and the viewport has the keyboard at once.
    click(ui, find_label(ui, "Play"));
    play_rig_frame(*rig);
    expect(game_has_keyboard(ed) && ui.focus == ed.viewport_node);
    expect(ed.viewport_toolbar == null);
    expect(rig.game.view_size == .{ cast(float) ed.viewport.width, cast(float) ed.viewport.height });

    // Held keys, including those that are editor shortcuts, reach the game only.
    send_key(ui, cast(Key_Code) #char "R");
    send_key(ui, .DELETE);
    send_text(ui, "r");
    frame(ui);
    expect(key_down(input, .R) && key_pressed(input, .R) && key_down(input, .DELETE));
    expect(input.text.count == 1 && input.text[0] == #char "r");
    expect(ed.gizmo.mode == mode && alive(*rig.game.world, box));
    play_rig_frame(*rig);
    expect(key_down(input, .R) && !key_pressed(input, .R));
    send_key_up(ui, cast(Key_Code) #char "R");
    frame(ui);
    expect(!key_down(input, .R) && key_released(input, .R));

    // The pointer, in pixels of the picture, and the buttons and wheel. The selection stays.
    rect := ed.viewport_node.rect;
    scale := ui.text.scale;

    send_mouse_move(ui, rect.x + 30, rect.y + 20);
    send_mouse_down(ui, .RIGHT);
    send_mouse_move(ui, rect.x + 40, rect.y + 20);
    send_wheel(ui, 0, -1);
    frame(ui);
    expect(abs(input.mouse.x - 40 * scale) < 0.01 && abs(input.mouse.y - 20 * scale) < 0.01);
    expect(key_down(input, .MOUSE_RIGHT) && !ed.viewport.flying);
    expect(input.wheel > 0);
    send_mouse_up(ui, .RIGHT);
    click(ui, ed.viewport_node);
    frame(ui);
    expect(!key_down(input, .MOUSE_RIGHT) && key_released(input, .MOUSE_LEFT));
    expect(is_selected(ed, box));

    // Pausing lets go of what is held, and the viewport is the editor's again.
    editor_pause(ed);
    expect(!key_down(input, .DELETE));
    play_rig_frame(*rig);
    expect(ed.viewport_toolbar != null);
    send_key(ui, cast(Key_Code) #char "R");
    frame(ui);
    expect(!key_down(input, .R) && ed.gizmo.mode == .SCALE);

    // The play shortcut stops the game from inside it.
    editor_play(ed);
    play_rig_frame(*rig);
    primary: Modifiers;

    #if OS == .MACOS primary.super = true;
    else primary.ctrl = true;
    send_key(ui, cast(Key_Code) #char "P", primary);
    frame(ui);
    expect(!is_playing(ed) && !key_down(input, .P));
} @Test

another_pane_with_the_keyboard_keeps_it_from_the_game :: (t: *Test) {
    rig: Play_Rig;

    play_rig_start(*rig);
    defer play_rig_stop(*rig);
    ed := rig.ed;
    ui := *rig.ui;
    input := *rig.game.input;

    editor_play(ed);
    play_rig_frame(*rig);
    send_key(ui, cast(Key_Code) #char "W");
    frame(ui);
    expect(key_down(input, .W));

    // Moving the focus lets the keys go.
    focus_node(ui, find_label(ui, "Stop"));
    expect(!key_down(input, .W) && !game_has_keyboard(ed));
    send_key(ui, cast(Key_Code) #char "W");
    frame(ui);
    expect(!key_down(input, .W));

    // A click into the picture gives it back.
    click(ui, ed.viewport_node);
    frame(ui);
    expect(game_has_keyboard(ed));
} @Test

playing_brings_the_viewport_to_the_front :: (t: *Test) {
    rig: Play_Rig;

    play_rig_start(*rig);
    defer play_rig_stop(*rig);
    ed := rig.ed;

    // Behind the console's tab there is no viewport; Play shows it with the keyboard.
    dock_move(ed.dock, "viewport", "console", .CENTER);
    play_rig_frame(*rig);
    expect(ed.viewport_node != null && ed.viewport_toolbar != null);
    dock_select(ed.dock, "console");
    play_rig_frame(*rig);
    expect(ed.viewport_node == null && ed.viewport_toolbar == null);

    editor_play(ed);
    play_rig_frame(*rig);
    expect(dock_selected(ed.dock, "viewport"));
    expect(game_has_keyboard(ed));
} @Test
