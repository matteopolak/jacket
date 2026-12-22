// The inspector driven through the UI: folding cards, the component menu, Add Component search,
// scrubbing vectors, drop-downs, the colour picker, asset slots and editing several entities.

// Selects entities by name (the first alone, the rest added) and lets the inspector rebuild.
inspector_select :: (rig: *Editor_Rig, names: ..string) {
    reset_inspector_state();

    for names {
        e := find_entity(*rig.game.world, it);
        assert(is_valid(e));
        if it_index == 0 select_only(rig.ed, e);
        else select_add(rig.ed, e);
    }

    chrome_settle(rig);
}

inspector_field_node :: (rig: *Editor_Rig, label: string) -> *Node {
    node := find_label(*rig.ui, label);
    assert(node != null);
    return node;
}

// Presses on a node at a fraction of its width, moves by `dx` points and releases.
inspector_drag :: (rig: *Editor_Rig, node: *Node, fx: float, dx: float) {
    ui := *rig.ui;
    x := node.rect.x + node.rect.w * fx;
    y := node.rect.y + node.rect.h / 2;

    send_mouse_move(ui, x, y);
    frame(ui);
    send_mouse_down(ui);
    frame(ui);
    send_mouse_move(ui, x + dx / 2, y);
    frame(ui);
    send_mouse_move(ui, x + dx, y);
    frame(ui);
    send_mouse_up(ui);
    chrome_settle(rig);
}

// The Add Component button, scrolled into view: it sits under every card, so in a short inspector
// it starts below the visible part and the pointer cannot reach it.
inspector_add_button :: (rig: *Editor_Rig) -> *Node {
    add := inspector_field_node(rig, "Add Component");
    page := add.parent;

    while page && !page.scrolls page = page.parent;

    expect(page != null);
    send_mouse_move(*rig.ui, page.rect.x + 100, page.rect.y + page.rect.h / 2);

    for 1..60 {
        if add.clip.h >= add.rect.h - 0.5 break;

        send_scroll(*rig.ui, 0, 40);
        chrome_settle(rig);
        add = inspector_field_node(rig, "Add Component");
    }

    expect(add.clip.h >= add.rect.h - 0.5);

    return add;
}

editor_inspector_cards_fold_and_remember :: (t: *Test) {
    rig: Editor_Rig;

    editor_ui_start(*rig);
    defer editor_ui_stop(*rig);
    defer reset_inspector_state();
    inspector_select(*rig, "Crate");

    transform := component_id(Transform);

    expect(find_label(*rig.ui, "scale.0") != null);
    expect(!component_folded(transform));

    click(*rig.ui, find_label(*rig.ui, "Transform"));
    chrome_settle(*rig);
    expect(component_folded(transform));
    expect(find_label(*rig.ui, "scale.0") == null);

    // Selecting another entity keeps the card folded: the state belongs to the component type.
    select_only(rig.ed, find_entity(*rig.game.world, "Ball"));
    chrome_settle(*rig);
    expect(find_label(*rig.ui, "scale.0") == null);

    click(*rig.ui, find_label(*rig.ui, "Transform"));
    chrome_settle(*rig);
    expect(!component_folded(transform));
    expect(find_label(*rig.ui, "scale.0") != null);
    reset_inspector_state();
} @test

editor_inspector_component_menu_reset_copy_paste_remove :: (t: *Test) {
    rig: Editor_Rig;

    editor_ui_start(*rig);
    defer editor_ui_stop(*rig);
    defer reset_inspector_state();
    inspector_select(*rig, "Lamp");

    world := *rig.game.world;
    lamp := find_entity(world, "Lamp");

    // Right-click the card's header: Reset puts the defaults back.
    set_field_number(rig.ed, component_target(lamp, component_id(Light)), editor_field(Light, "intensity"), 42);

    open_menu_of :: (rig: *Editor_Rig, card: string) {
        header := find_label(*rig.ui, card);

        send_mouse_move(*rig.ui, header.rect.x + 40, header.rect.y + 6);
        frame(*rig.ui);
        send_mouse_down(*rig.ui, .RIGHT);
        frame(*rig.ui);
        send_mouse_up(*rig.ui, .RIGHT);
        frame(*rig.ui);
        frame(*rig.ui);
    }

    open_menu_of(*rig, "Light card");
    expect(find_label(*rig.ui, "Reset to defaults") != null);
    click(*rig.ui, find_label(*rig.ui, "Reset to defaults"));
    chrome_settle(*rig);
    expect_equal(get(world, lamp, Light).intensity, 3.0);
    expect_equal(undo_label(rig.ed), "Reset Light");

    undo(rig.ed);
    expect_equal(get(world, lamp, Light).intensity, 42.0);

    // Copy, change, paste.
    open_menu_of(*rig, "Light card");
    click(*rig.ui, find_label(*rig.ui, "Copy values"));
    chrome_settle(*rig);
    expect(can_paste_component(component_info(Light)));

    set_field_number(rig.ed, component_target(lamp, component_id(Light)), editor_field(Light, "intensity"), 5);
    open_menu_of(*rig, "Light card");
    click(*rig.ui, find_label(*rig.ui, "Paste values"));
    chrome_settle(*rig);
    expect_equal(get(world, lamp, Light).intensity, 42.0);

    // Remove is undoable.
    open_menu_of(*rig, "Light card");
    click(*rig.ui, find_label(*rig.ui, "Remove component"));
    chrome_settle(*rig);
    expect(!has(world, lamp, Light));
    expect(undo(rig.ed));
    expect(has(world, lamp, Light));
    expect_equal(get(world, lamp, Light).intensity, 42.0);

    // Transform cannot be removed.
    open_menu_of(*rig, "Transform card");
    expect(find_label(*rig.ui, "Remove component") == null);
    reset_inspector_state();
} @test

editor_inspector_add_component_search :: (t: *Test) {
    rig: Editor_Rig;

    editor_ui_start(*rig);
    defer editor_ui_stop(*rig);
    inspector_select(*rig, "Sun");

    world := *rig.game.world;
    sun := find_entity(world, "Sun");

    expect(!has(world, sun, Rigid_Body));

    // The pointer rests on the button for a frame, as it does in life, then presses.
    add := inspector_add_button(*rig);

    send_mouse_move(*rig.ui, add.rect.x + 20, add.rect.y + 10);
    frame(*rig.ui);
    click(*rig.ui, add);
    chrome_settle(*rig);
    frame_all(*rig.ui);

    // Every addable component is listed under its category; the query narrows it.
    expect(find_label(*rig.ui, "Rigid Body") != null);
    expect(find_label(*rig.ui, "Audio Source") != null);
    expect(find_label(*rig.ui, "Physics") != null);

    send_text(*rig.ui, "rigid");
    frame_all(*rig.ui);
    expect(find_label(*rig.ui, "Rigid Body") != null);
    expect(find_label(*rig.ui, "Audio Source") == null);

    // Enter adds the highlighted one.
    send_key(*rig.ui, .ENTER);
    chrome_settle(*rig);
    expect(has(world, sun, Rigid_Body));
    expect_equal(undo_label(rig.ed), "Add Rigid_Body");

    expect(undo(rig.ed));
    expect(!has(world, sun, Rigid_Body));
    chrome_settle(*rig);

    // The arrow keys move the highlight: the list opens on its first item, so one Down is the second, Mesh Renderer.
    add = inspector_add_button(*rig);
    send_mouse_move(*rig.ui, add.rect.x + 20, add.rect.y + 10);
    frame(*rig.ui);
    click(*rig.ui, add);
    chrome_settle(*rig);
    send_key(*rig.ui, .ARROW_DOWN);
    frame_all(*rig.ui);
    send_key(*rig.ui, .ENTER);
    chrome_settle(*rig);
    expect(has(world, sun, Mesh_Renderer));
    expect(!has(world, sun, Sprite));
} @test

Zebra_Probe :: struct {
    value: s32;
}

Aardvark_Probe :: struct {
    value: s32;
}

// Components registered in any order are listed by name inside their category.
editor_inspector_add_list_is_sorted_by_name_within_a_category :: (t: *Test) {
    register_components(.[Zebra_Probe, Aardvark_Probe]);

    rig: Editor_Rig;

    editor_ui_start(*rig);
    defer editor_ui_stop(*rig);
    inspector_select(*rig, "Sun");

    add := inspector_add_button(*rig);

    send_mouse_move(*rig.ui, add.rect.x + 20, add.rect.y + 10);
    frame(*rig.ui);
    click(*rig.ui, add);
    chrome_settle(*rig);
    frame_all(*rig.ui);

    first := find_label(*rig.ui, "Aardvark Probe");
    second := find_label(*rig.ui, "Zebra Probe");

    expect(first != null && second != null);
    expect(first.rect.y < second.rect.y);

    send_key(*rig.ui, .ESCAPE);
    chrome_settle(*rig);
} @test

editor_inspector_scrubbing_a_vector_tag :: (t: *Test) {
    rig: Editor_Rig;

    editor_ui_start(*rig);
    defer editor_ui_stop(*rig);
    inspector_select(*rig, "Crate");

    world := *rig.game.world;
    crate := find_entity(world, "Crate");
    before := get(world, crate, Transform).scale;
    done := rig.ed.undo.done.count;

    // Dragging right on the X tag raises X, in a single undo step; Y and Z stay.
    inspector_drag(*rig, inspector_field_node(*rig, "scale.0"), 0.04, 60);
    after := get(world, crate, Transform).scale;

    expect(after.x > before.x + 0.1);
    expect_equal(after.y, before.y);
    expect_equal(after.z, before.z);
    expect_equal(rig.ed.undo.done.count, done + 1);

    undo(rig.ed);
    expect_equal(get(world, crate, Transform).scale.x, before.x);
} @test

editor_inspector_dropdown_edits_an_enum :: (t: *Test) {
    rig: Editor_Rig;

    editor_ui_start(*rig);
    defer editor_ui_stop(*rig);
    inspector_select(*rig, "Lamp");

    world := *rig.game.world;
    lamp := find_entity(world, "Lamp");

    expect(get(world, lamp, Light).kind == .POINT);

    click(*rig.ui, find(*rig.ui, .{ label = "kind", role = .COMBO_BOX, match_role = true }));
    frame_all(*rig.ui);
    click(*rig.ui, find_label(*rig.ui, "Spot"));
    chrome_settle(*rig);

    expect(get(world, lamp, Light).kind == .SPOT);
    expect(undo(rig.ed));
    expect(get(world, lamp, Light).kind == .POINT);
} @test

editor_inspector_colour_picker_edits_a_colour :: (t: *Test) {
    rig: Editor_Rig;

    editor_ui_start(*rig);
    defer editor_ui_stop(*rig);
    inspector_select(*rig, "Lamp");

    world := *rig.game.world;
    lamp := find_entity(world, "Lamp");
    before := get(world, lamp, Light).color;
    done := rig.ed.undo.done.count;

    click(*rig.ui, inspector_field_node(*rig, "color"));
    frame_all(*rig.ui);

    // The top left of the square is white; dragging there changes the colour (several writes, one step).
    square := find_label(*rig.ui, "Saturation and value");

    expect(square != null);
    inspector_drag(*rig, square, 0.5, 30);
    inspector_drag(*rig, square, 0.1, 10);

    after := get(world, lamp, Light).color;

    expect(after != before);
    expect_equal(after.a, before.a);

    close_all_popups(*rig.ui);
    chrome_settle(*rig);
    expect_equal(rig.ed.undo.done.count, done + 1);

    undo(rig.ed);
    expect(get(world, lamp, Light).color == before);
} @test

editor_inspector_asset_slot_takes_a_drop :: (t: *Test) {
    rig: Editor_Rig;

    editor_ui_start(*rig);
    defer editor_ui_stop(*rig);
    inspector_select(*rig, "Crate");

    world := *rig.game.world;
    crate := find_entity(world, "Crate");
    sphere := find(*rig.game.assets.meshes, "Sphere");

    if !is_valid(sphere) sphere = primitive_mesh(rig.game, .SPHERE);

    before := get(world, crate, Mesh_Renderer).mesh;

    expect(before != sphere);

    slot := inspector_field_node(*rig, "mesh");

    expect(slot.drop_target != null);
    expect_equal(slot.drop_target.accepts, "asset/mesh");

    payload := Drag_Payload.{ kind = "asset/mesh", id = ((cast(s64) sphere.generation) << 32) | cast(s64) sphere.index };

    slot.drop_target.on_drop.proc(slot.drop_target.on_drop.data, *payload, .{});
    chrome_settle(*rig);

    expect(get(world, crate, Mesh_Renderer).mesh == sphere);
    expect(undo(rig.ed));
    expect(get(world, crate, Mesh_Renderer).mesh == before);
} @test

editor_inspector_edits_every_selected_entity_in_one_step :: (t: *Test) {
    rig: Editor_Rig;

    editor_ui_start(*rig);
    defer editor_ui_stop(*rig);
    inspector_select(*rig, "Crate", "Ball");

    world := *rig.game.world;
    crate := find_entity(world, "Crate");
    ball := find_entity(world, "Ball");
    crate_before := get(world, crate, Transform).scale;
    ball_before := get(world, ball, Transform).scale;
    done := rig.ed.undo.done.count;

    inspector_drag(*rig, inspector_field_node(*rig, "scale.1"), 0.04, 60);

    crate_after := get(world, crate, Transform).scale;
    ball_after := get(world, ball, Transform).scale;

    expect(crate_after.y > crate_before.y + 0.1);
    expect(ball_after.y > ball_before.y + 0.1);
    expect_equal(crate_after.x, crate_before.x);
    expect_equal(rig.ed.undo.done.count, done + 2); // one command per entity ...

    // ... undone together.
    expect(undo(rig.ed));
    expect_equal(get(world, crate, Transform).scale.y, crate_before.y);
    expect_equal(get(world, ball, Transform).scale.y, ball_before.y);
    expect(redo(rig.ed));
    expect(get(world, ball, Transform).scale.y > ball_before.y + 0.1);
} @test

editor_inspector_wheel_reaches_the_last_component :: (t: *Test) {
    rig: Editor_Rig;

    editor_ui_start(*rig);
    defer editor_ui_stop(*rig);

    select_only(rig.ed, find_entity(*rig.game.world, "Floor"));
    chrome_settle(*rig);

    add := find_label(*rig.ui, "Add Component");
    page := add.parent;

    while page && !page.scrolls page = page.parent;

    expect(page != null);

    // The wheel passes over the fields, which take clicks and keys, until the last card shows.
    send_mouse_move(*rig.ui, page.rect.x + 100, page.rect.y + page.rect.h / 2);

    for 1..40 {
        send_scroll(*rig.ui, 0, 40);
        chrome_settle(*rig);
    }

    expect(add.rect.y + add.rect.h <= page.rect.y + page.rect.h);
} @test

// A slow frame hands over Enter and the press that followed it together. Enter picks and closes
// the list, so the press must find no list to pick from: the request it read is freed.
editor_inspector_add_component_picks_once_from_queued_input :: (t: *Test) {
    rig: Editor_Rig;

    editor_ui_start(*rig);
    defer editor_ui_stop(*rig);
    defer reset_inspector_state();
    inspector_select(*rig, "Floor");

    ui := *rig.ui;
    floor := find_entity(*rig.game.world, "Floor");

    click(ui, inspector_add_button(*rig));
    chrome_settle(*rig);

    row := inspector_field_node(*rig, "Audio Listener");

    send_key(ui, .ENTER);
    send_mouse_move(ui, row.rect.x + row.rect.w / 2, row.rect.y + row.rect.h / 2);
    send_mouse_down(ui);
    send_mouse_up(ui);
    chrome_settle(*rig);

    expect(!has(*rig.game.world, floor, Audio_Listener));
    expect(find_label(ui, "Audio Listener") == null);
} @test
