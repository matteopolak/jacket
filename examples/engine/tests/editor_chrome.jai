// The editor's chrome driven through the UI: hierarchy rows dragged and dropped, their context
// menu, renaming in place, the visibility eye, the menu bar and scene files.

#import "Extensions/Font";

// Runs one editor frame (which publishes what changed to the panes) and lets the UI settle.
chrome_settle :: (rig: *Editor_Rig) {
    frame_all(*rig.ui);
    editor_frame(rig.ed, 1.0 / 60);
    frame_all(*rig.ui);
}

chrome_row :: (rig: *Editor_Rig, name: string) -> *Node {
    dock_select(rig.ed.dock, "hierarchy");
    chrome_settle(rig);
    return find_label(*rig.ui, name);
}

// Drags the row named `from` onto the row named `to`, at `fy` of its height.
chrome_drag_row :: (rig: *Editor_Rig, from: string, to: string, fy: float) {
    ui := *rig.ui;
    node := chrome_row(rig, from);

    send_mouse_move(ui, node.rect.x + 60, node.rect.y + node.rect.h / 2);
    send_mouse_down(ui);
    frame(ui);

    target := find_label(ui, to);

    send_mouse_move(ui, target.rect.x + 60, target.rect.y + target.rect.h * fy);
    frame(ui);
    send_mouse_move(ui, target.rect.x + 62, target.rect.y + target.rect.h * fy);
    frame(ui);

    send_mouse_up(ui);
    chrome_settle(rig);
}

editor_chrome_rows_drop_onto_and_beside :: (t: *Test) {
    rig: Editor_Rig;

    editor_ui_start(*rig);
    defer editor_ui_stop(*rig);
    world := *rig.game.world;

    crate := find_entity(world, "Crate");
    lamp := find_entity(world, "Lamp");
    rotor := find_entity(world, "Rotor");

    // Onto the middle of a row: a child of it.
    chrome_drag_row(*rig, "Crate", "Lamp", 0.5);
    expect_equal(parent_of(world, crate), lamp);
    expect(is_selected(rig.ed, crate));

    // The top quarter of a row: a sibling of it, so under Rotor beside its arm.
    chrome_drag_row(*rig, "Crate", "Arm A", 0.1);
    expect_equal(parent_of(world, crate), rotor);

    // Below every row: back to the root. One undo puts it back under Rotor.
    ui := *rig.ui;
    node := chrome_row(*rig, "Crate");

    send_mouse_move(ui, node.rect.x + 60, node.rect.y + node.rect.h / 2);
    send_mouse_down(ui);
    frame(ui);
    empty := find_label(ui, "hierarchy");

    send_mouse_move(ui, empty.rect.x + 40, empty.rect.y + empty.rect.h - 10);
    frame(ui);
    send_mouse_move(ui, empty.rect.x + 42, empty.rect.y + empty.rect.h - 10);
    frame(ui);
    send_mouse_up(ui);
    chrome_settle(*rig);
    expect_equal(parent_of(world, crate), NO_ENTITY);

    undo(rig.ed);
    expect_equal(parent_of(world, crate), rotor);
} @test

editor_chrome_a_press_on_a_selected_row_keeps_the_selection_for_dragging :: (t: *Test) {
    rig: Editor_Rig;

    editor_ui_start(*rig);
    defer editor_ui_stop(*rig);
    world := *rig.game.world;

    crate := find_entity(world, "Crate");
    ball := find_entity(world, "Ball");
    lamp := find_entity(world, "Lamp");

    select_only(rig.ed, crate);
    select_add(rig.ed, ball);

    chrome_drag_row(*rig, "Ball", "Lamp", 0.5);
    expect_equal(parent_of(world, crate), lamp);
    expect_equal(parent_of(world, ball), lamp);

    // A plain click (no drag) on a selected row narrows the selection to it.
    click(*rig.ui, chrome_row(*rig, "Ball"));
    chrome_settle(*rig);
    expect_equal(rig.ed.selection.count, 1);
    expect(is_selected(rig.ed, ball));
} @test

editor_chrome_context_menu_creates_children_and_renames :: (t: *Test) {
    rig: Editor_Rig;

    editor_ui_start(*rig);
    defer editor_ui_stop(*rig);
    world := *rig.game.world;
    ui := *rig.ui;
    lamp := find_entity(world, "Lamp");

    node := chrome_row(*rig, "Lamp");

    send_mouse_move(ui, node.rect.x + 60, node.rect.y + node.rect.h / 2);
    send_mouse_down(ui, .RIGHT);
    send_mouse_up(ui, .RIGHT);
    chrome_settle(*rig);
    expect(is_selected(rig.ed, lamp));

    click(ui, find_label(ui, "Create Child"));
    chrome_settle(*rig);
    click(ui, find_label(ui, "Camera"));
    chrome_settle(*rig);

    created := rig.ed.primary;

    expect(created != lamp);
    expect(has(world, created, Camera));
    expect_equal(parent_of(world, created), lamp);

    // F2 opens the name field in the row; Enter renames.
    editor_shortcut(rig.ed, .F2, .{});
    chrome_settle(*rig);
    expect_equal(rig.ed.renaming, created);
    set_contents(*rig.ed.rename_edit, "Lamp Camera");
    rename_submit(rig.ed);
    chrome_settle(*rig);
    expect_equal(name_of(world, created), "Lamp Camera");
    expect(find_label(ui, "Lamp Camera") != null);

    // Selecting something else ends a rename that was not submitted.
    begin_rename(rig.ed, created);
    select_only(rig.ed, lamp);
    chrome_settle(*rig);
    expect_equal(rig.ed.renaming, NO_ENTITY);
} @test

editor_chrome_the_eye_hides_a_mesh :: (t: *Test) {
    rig: Editor_Rig;

    editor_ui_start(*rig);
    defer editor_ui_stop(*rig);
    world := *rig.game.world;
    ui := *rig.ui;
    crate := find_entity(world, "Crate");

    node := chrome_row(*rig, "Crate");

    send_mouse_move(ui, node.rect.x + node.rect.w - 14, node.rect.y + node.rect.h / 2);
    send_mouse_down(ui);
    send_mouse_up(ui);
    chrome_settle(*rig);
    expect(is_hidden(rig.ed, crate));
    expect(!is_selected(rig.ed, crate)); // the eye does not select

    undo(rig.ed);
    expect(!is_hidden(rig.ed, crate));

    // Entities without a mesh have no eye.
    expect(!set_entity_visible(rig.ed, find_entity(world, "Sun"), false));
} @test

editor_chrome_menu_bar_creates_and_toggles_components :: (t: *Test) {
    rig: Editor_Rig;

    editor_ui_start(*rig);
    defer editor_ui_stop(*rig);
    world := *rig.game.world;
    ui := *rig.ui;

    click(ui, find_label(ui, "Entity"));
    chrome_settle(*rig);
    click(ui, find_label(ui, "Effects"));
    chrome_settle(*rig);
    click(ui, find_label(ui, "Fire"));
    chrome_settle(*rig);

    fire := rig.ed.primary;

    expect(has(world, fire, Particle_Emitter));
    expect_equal(name_of(world, fire), "Fire");
    expect_equal(parent_of(world, fire), NO_ENTITY);
    icon, tint := entity_icon(rig.game, fire);

    expect_equal(icon, Icon.PARTICLES);

    undo(rig.ed);
    expect(!alive(world, fire));

    // Component toggles a component on the selection.
    crate := find_entity(world, "Crate");

    select_only(rig.ed, crate);
    click(ui, find_label(ui, "Component"));
    chrome_settle(*rig);
    expect(!has(world, crate, Audio_Source));
    click(ui, find(ui, .{ label = "Audio", role = .MENU_ITEM, match_role = true })); // not the assets' Audio folder
    chrome_settle(*rig);
    click(ui, find(ui, .{ label = "Audio Source", role = .MENU_ITEM, match_role = true }));
    chrome_settle(*rig);
    expect(has(world, crate, Audio_Source));
    undo(rig.ed);
    expect(!has(world, crate, Audio_Source));
} @test

editor_chrome_scene_files_save_open_and_start_new :: (t: *Test) {
    rig: Editor_Rig;

    editor_ui_start(*rig);
    defer editor_ui_stop(*rig);
    world := *rig.game.world;
    path := scratch_path("jacket_editor_chrome_scene.json");

    defer file_delete(path);

    expect(!scene_is_dirty(rig.ed));
    rename_entity(rig.ed, find_entity(world, "Crate"), "Box Of Things");
    expect(scene_is_dirty(rig.ed));

    // A setting of the editor's own is not a scene change.
    saved_before := rig.ed.saved_undo_count;

    rig.ed.saved_undo_count = scene_edit_count(rig.ed);
    service := navigation(rig.game);
    flags := Field.{ name = "debug", label = "show", kind = .FLAGS, size = size_of(type_of(service.debug_flags)), type = type_info(type_of(service.debug_flags)) };
    flags.enum_info = cast(*Type_Info_Enum) flags.type;
    set_field_enum(rig.ed, raw_target(*service.debug_flags, "Navigation debug"), flags, 1);
    expect(!scene_is_dirty(rig.ed));
    rig.ed.saved_undo_count = saved_before;

    expect(editor_save_scene(rig.ed, path));
    expect(!scene_is_dirty(rig.ed));
    expect_equal(scene_title(rig.ed), "jacket_editor_chrome_scene.json");

    // Saving over the file that is already there replaces it.
    expect(editor_save_scene(rig.ed, path));
    expect(!scene_is_dirty(rig.ed));
    count := scene_entities(world).count;

    editor_new_scene(rig.ed);
    chrome_settle(*rig);
    expect_equal(scene_entities(world).count, 0);
    expect_equal(scene_title(rig.ed), "Untitled");

    expect(editor_open_scene(rig.ed, path));
    chrome_settle(*rig);
    expect_equal(scene_entities(world).count, count);
    expect(alive(world, find_entity(world, "Box Of Things")));
    expect_equal(rig.ed.undo.done.count, 0);

    // A file that is not a scene leaves the scene as it was.
    bad := scratch_path("jacket_editor_chrome_bad.json");

    defer file_delete(bad);
    write_entire_file(bad, "not a scene {");
    expect(!editor_open_scene(rig.ed, bad));
    expect_equal(scene_entities(world).count, count);
    expect_equal(scene_title(rig.ed), "jacket_editor_chrome_scene.json");
} @test

editor_chrome_play_button_turns_into_stop :: (t: *Test) {
    rig: Editor_Rig;

    editor_ui_start(*rig);
    defer editor_ui_stop(*rig);
    ui := *rig.ui;

    expect(find_label(ui, "Stop") == null);
    click(ui, find_label(ui, "Play"));
    chrome_settle(*rig);
    expect(is_playing(rig.ed));
    expect(find_label(ui, "Stop") != null);

    click(ui, find_label(ui, "Pause"));
    chrome_settle(*rig);
    expect(rig.game.state == .PAUSED);

    click(ui, find_label(ui, "Stop"));
    chrome_settle(*rig);
    expect(!is_playing(rig.ed));
} @test

editor_chrome_elide_fits_text :: (t: *Test) {
    ui := headless();

    defer free(*ui);
    style := Text_Style.{ font = .SANS, size = 13 };

    expect_equal(elide(*ui, "Short", style, 1000), "Short");
    cut := elide(*ui, "A rather long entity name", style, 60);

    expect(ends_with(cut, "…"));
    expect(text_width(*ui.text, cut, style) <= 60);
    expect_equal(elide(*ui, "Anything", style, 0), "");
} @test

editor_chrome_viewport_right_click_opens_menus :: (t: *Test) {
    rig: Editor_Rig;

    editor_ui_start(*rig);
    defer editor_ui_stop(*rig);
    ed := rig.ed;
    world := *rig.game.world;

    right_click :: (ed: *Editor, p: Vec2, travel := 0.0) {
        viewport_input(ed, .{ kind = .DOWN, x = p.x, y = p.y, button = .RIGHT });
        if travel > 0 viewport_input(ed, .{ kind = .MOVE, x = p.x + travel, y = p.y, dx = travel });
        viewport_input(ed, .{ kind = .UP, x = p.x + travel, y = p.y, button = .RIGHT });
    }

    // On the crate: it is selected and its menu opens.
    crate := find_entity(world, "Crate");
    at, visible := world_to_pixel(ed.camera, ed.viewport.width, ed.viewport.height, get(world, crate, Transform).position);

    expect(visible);
    right_click(ed, at);
    chrome_settle(*rig);
    expect_equal(ed.primary, crate);
    expect(find_label(*rig.ui, "Create Child") != null);
    close_all_popups(*rig.ui);
    chrome_settle(*rig);

    // A right drag only looks around.
    select_only(ed, NO_ENTITY);
    right_click(ed, at, travel = 30);
    chrome_settle(*rig);
    expect(!is_valid(ed.primary));
    expect(find_label(*rig.ui, "Create Child") == null);

    // Over the sky: the create menu.
    right_click(ed, .{ 4, 4 });
    chrome_settle(*rig);
    expect(find_label(*rig.ui, "3D Object") != null);
} @test
