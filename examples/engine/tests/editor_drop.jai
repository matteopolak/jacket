// Inspector fields taking drops: an entity from the hierarchy onto an entity or a component
// reference, an asset from the asset browser onto a handle, a colour onto a colour, text onto a
// string. Every drag is made with the pointer through the UI, and every drop is one undo step. A
// drop a field refuses is shown as refused while hovering and changes nothing.

// A script-like component with one field of each kind the inspector takes drops on.
Drop_Probe :: struct {
    target: Entity;
    body: Component_Handle(Rigid_Body);
    skin: Texture_Handle;
    model: Mesh_Handle;
    tint: Color = .{ 1, 0, 0, 1 };
    glow: Color = .{ 0, 0, 1, 1 };
    note: string;
    title: string;
}

// Starts the editor with a probe on the Sun, selected and shown.
drop_start :: (rig: *Editor_Rig) -> Entity {
    editor_ui_start(rig);

    sun := find_entity(*rig.game.world, "Sun");

    add(*rig.game.world, sun, Drop_Probe.{});
    inspector_select(rig, "Sun");

    drop_fold(rig);

    return sun;
}

// Folds the other cards so the probe's fields are all on screen.
drop_fold :: (rig: *Editor_Rig) {
    set_component_folded(rig.ed, component_id(Transform), true);
    set_component_folded(rig.ed, component_id(Light), true);
    chrome_settle(rig);
}

// Presses on `from`, moves onto `to` (a step to start the drag, a step over it) and leaves the
// button down: the drag is under way and hovering `to`.
drop_hold :: (rig: *Editor_Rig, from: *Node, to: *Node) {
    ui := *rig.ui;

    assert(from != null && to != null);

    send_mouse_move(ui, from.rect.x + 12, from.rect.y + from.rect.h / 2);
    frame(ui);
    send_mouse_down(ui);
    frame(ui);
    send_mouse_move(ui, to.rect.x + to.rect.w / 2, to.rect.y + to.rect.h / 2 - 4);
    frame(ui);
    send_mouse_move(ui, to.rect.x + to.rect.w / 2, to.rect.y + to.rect.h / 2);
    frame(ui);
}

// Holds a hierarchy row over an inspector field. The row is found first: showing the hierarchy
// builds the panes again.
drop_row_hold :: (rig: *Editor_Rig, row: string, field: string) {
    from := drop_row(rig, row);
    to := inspector_field_node(rig, field);

    drop_hold(rig, from, to);
}

// Drags a hierarchy row onto an inspector field and drops.
drop_row_drag :: (rig: *Editor_Rig, row: string, field: string) {
    drop_row_hold(rig, row, field);
    drop_release(rig);
    drop_reselect(rig, "Sun");
}

// Selects the entities again with their cards folded: pressing on a hierarchy row selects it, as
// it does when the drag is only a click.
drop_reselect :: (rig: *Editor_Rig, names: ..string) {
    inspector_select(rig, ..names);
    drop_fold(rig);
}

// Lets go of the button and lets the editor settle.
drop_release :: (rig: *Editor_Rig) {
    send_mouse_up(*rig.ui);
    chrome_settle(rig);
}

// Drags `from` onto `to` and drops.
drop_drag :: (rig: *Editor_Rig, from: *Node, to: *Node) {
    drop_hold(rig, from, to);
    drop_release(rig);
}

// The hierarchy row of an entity.
drop_row :: (rig: *Editor_Rig, name: string) -> *Node {
    return chrome_row(rig, name);
}

// Shows the asset browser on one kind of asset and returns the tile named `name`.
drop_asset :: (rig: *Editor_Rig, type: *Asset_Type, name: string) -> *Node {
    dock_select(rig.ed.dock, "assets");
    browser_navigate_scene(rig.ed, cast(s32) type.index);
    chrome_settle(rig);

    return find_label(*rig.ui, name);
}

editor_drop_an_entity_from_the_hierarchy_sets_an_entity_field :: (t: *Test) {
    rig: Editor_Rig;

    sun := drop_start(*rig);

    defer editor_ui_stop(*rig);
    defer reset_inspector_state();

    world := *rig.game.world;
    crate := find_entity(world, "Crate");

    expect(!is_valid(get(world, sun, Drop_Probe).target));

    row := drop_row(*rig, "Crate");
    slot := inspector_field_node(*rig, "target");

    drop_hold(*rig, row, slot);
    expect(drop_target_under_pointer(*rig.ui) == slot);
    expect(drop_refused_under_pointer(*rig.ui) == null);
    drop_release(*rig);
    drop_reselect(*rig, "Sun");

    expect(get(world, sun, Drop_Probe).target == crate);
    expect_equal(undo_label(rig.ed), "Drop_Probe.target");
    expect(undo(rig.ed));
    expect(!is_valid(get(world, sun, Drop_Probe).target));
} @test

editor_drop_a_component_reference_takes_only_entities_with_the_component :: (t: *Test) {
    rig: Editor_Rig;

    sun := drop_start(*rig);

    defer editor_ui_stop(*rig);
    defer reset_inspector_state();

    world := *rig.game.world;
    crate := find_entity(world, "Crate");
    steps := rig.ed.undo.done.count;

    fields := struct_fields(type_info(Drop_Probe),, temp);

    expect(find_field(fields, "body").kind == .COMPONENT);
    expect_equal(find_field(fields, "body").component, component_id(Rigid_Body));

    // The lamp has no rigid body: refused while hovering, and nothing changes on release.
    drop_row_hold(*rig, "Lamp", "body");
    expect(drop_target_under_pointer(*rig.ui) == null);
    expect(drop_refused_under_pointer(*rig.ui) == inspector_field_node(*rig, "body"));
    drop_release(*rig);
    drop_reselect(*rig, "Sun");

    expect(!is_valid(get(world, sun, Drop_Probe).body.entity));
    expect_equal(rig.ed.undo.done.count, steps);

    // The crate has one: accepted, set to that entity's component, and undone in one step.
    drop_row_drag(*rig, "Crate", "body");

    probe := get(world, sun, Drop_Probe);

    expect(probe.body.entity == crate);
    expect(resolve(world, probe.body) == get(world, crate, Rigid_Body));
    expect_equal(rig.ed.undo.done.count, steps + 1);

    undo(rig.ed);
    expect(!is_valid(get(world, sun, Drop_Probe).body.entity));
} @test

editor_drop_an_asset_from_the_browser_sets_a_handle_and_wrong_kinds_are_refused :: (t: *Test) {
    rig: Editor_Rig;

    sun := drop_start(*rig);

    defer editor_ui_stop(*rig);
    defer reset_inspector_state();

    world := *rig.game.world;
    texture := add_texture(*rig.game.assets, make_checker(8, 2), "checker");
    mesh := add_mesh(*rig.game.assets, make_box(), "dropbox");
    steps := rig.ed.undo.done.count;

    // A mesh does not fit a texture slot.
    tile := drop_asset(*rig, asset_type(Mesh), "dropbox");

    expect(tile != null);

    drop_hold(*rig, tile, inspector_field_node(*rig, "skin"));
    expect(drop_target_under_pointer(*rig.ui) == null);
    expect(drop_refused_under_pointer(*rig.ui) == inspector_field_node(*rig, "skin"));
    drop_release(*rig);

    expect(!is_valid(get(world, sun, Drop_Probe).skin));
    expect_equal(rig.ed.undo.done.count, steps);

    // It fits the mesh slot.
    tile = drop_asset(*rig, asset_type(Mesh), "dropbox");
    drop_hold(*rig, tile, inspector_field_node(*rig, "model"));
    expect(drop_target_under_pointer(*rig.ui) == inspector_field_node(*rig, "model"));
    drop_release(*rig);

    expect(get(world, sun, Drop_Probe).model == mesh);
    expect_equal(rig.ed.undo.done.count, steps + 1);

    // A texture fits the texture slot; an entity from the hierarchy fits neither asset slot.
    tile = drop_asset(*rig, asset_type(Texture), "checker");
    expect(tile != null);
    drop_drag(*rig, tile, inspector_field_node(*rig, "skin"));
    expect(get(world, sun, Drop_Probe).skin == texture);
    expect_equal(rig.ed.undo.done.count, steps + 2);

    drop_row_hold(*rig, "Crate", "model");
    expect(drop_refused_under_pointer(*rig.ui) == inspector_field_node(*rig, "model"));
    drop_release(*rig);
    drop_reselect(*rig, "Sun");
    expect(get(world, sun, Drop_Probe).model == mesh);
    expect_equal(rig.ed.undo.done.count, steps + 2);

    undo(rig.ed);
    undo(rig.ed);
    expect(!is_valid(get(world, sun, Drop_Probe).skin));
    expect(!is_valid(get(world, sun, Drop_Probe).model));
} @test

editor_drop_a_colour_copies_onto_another_colour_field :: (t: *Test) {
    rig: Editor_Rig;

    sun := drop_start(*rig);

    defer editor_ui_stop(*rig);
    defer reset_inspector_state();

    world := *rig.game.world;
    steps := rig.ed.undo.done.count;

    // Red onto the glow field.
    drop_drag(*rig, inspector_field_node(*rig, "tint"), inspector_field_node(*rig, "glow"));

    probe := get(world, sun, Drop_Probe);

    expect(probe.glow == Color.{ 1, 0, 0, 1 });
    expect(probe.tint == Color.{ 1, 0, 0, 1 });
    expect_equal(rig.ed.undo.done.count, steps + 1);

    undo(rig.ed);
    expect(get(world, sun, Drop_Probe).glow == Color.{ 0, 0, 1, 1 });

    // The swatch drags what it shows now, not what it showed when it was made.
    c := Color.{ 0.25, 0.5, 0.75, 0.5 };

    set_field_bytes(rig.ed, component_target(sun, component_id(Drop_Probe)), find_field(struct_fields(type_info(Drop_Probe),, temp), "tint").*, bytes_of(*c));
    chrome_settle(*rig);
    drop_drag(*rig, inspector_field_node(*rig, "tint"), inspector_field_node(*rig, "glow"));
    expect(get(world, sun, Drop_Probe).glow == c);

    // A colour dropped on a colour it already is changes nothing (no empty undo step).
    steps = rig.ed.undo.done.count;
    drop_drag(*rig, inspector_field_node(*rig, "tint"), inspector_field_node(*rig, "glow"));
    expect_equal(rig.ed.undo.done.count, steps);

    // Not on a field of another kind: the text field refuses a colour.
    drop_hold(*rig, inspector_field_node(*rig, "tint"), inspector_field_node(*rig, "note"));
    expect(drop_refused_under_pointer(*rig.ui) == inspector_field_node(*rig, "note"));
    drop_release(*rig);
    expect_equal(get(world, sun, Drop_Probe).note, "");
} @test

editor_drop_text_sets_a_string_field :: (t: *Test) {
    rig: Editor_Rig;

    sun := drop_start(*rig);

    defer editor_ui_stop(*rig);
    defer reset_inspector_state();

    world := *rig.game.world;
    target := component_target(sun, component_id(Drop_Probe));
    fields := struct_fields(type_info(Drop_Probe),, temp);
    title := "Hello, world";

    set_field_bytes(rig.ed, target, find_field(fields, "title").*, bytes_of(*title));
    chrome_settle(*rig);

    steps := rig.ed.undo.done.count;

    // The label of the title field carries its text to the note field.
    drop_drag(*rig, inspector_field_node(*rig, "title label"), inspector_field_node(*rig, "note"));

    expect_equal(get(world, sun, Drop_Probe).note, "Hello, world");
    expect_equal(get(world, sun, Drop_Probe).title, "Hello, world");
    expect_equal(rig.ed.undo.done.count, steps + 1);

    undo(rig.ed);
    expect_equal(get(world, sun, Drop_Probe).note, "");

    // Text is not taken by the colour field.
    drop_hold(*rig, inspector_field_node(*rig, "title label"), inspector_field_node(*rig, "tint"));
    expect(drop_refused_under_pointer(*rig.ui) == inspector_field_node(*rig, "tint"));
    drop_release(*rig);
    expect(get(world, sun, Drop_Probe).tint == Color.{ 1, 0, 0, 1 });
} @test

editor_drop_reaches_every_selected_entity_in_one_step :: (t: *Test) {
    rig: Editor_Rig;

    sun := drop_start(*rig);

    defer editor_ui_stop(*rig);
    defer reset_inspector_state();

    world := *rig.game.world;
    lamp := find_entity(world, "Lamp");

    add(world, lamp, Drop_Probe.{});
    drop_reselect(*rig, "Sun", "Lamp");

    texture := add_texture(*rig.game.assets, make_checker(8, 2), "checker");
    tile := drop_asset(*rig, asset_type(Texture), "checker");

    drop_drag(*rig, tile, inspector_field_node(*rig, "skin"));

    expect(get(world, sun, Drop_Probe).skin == texture);
    expect(get(world, lamp, Drop_Probe).skin == texture);

    // One undo takes it back from both.
    undo(rig.ed);
    expect(!is_valid(get(world, sun, Drop_Probe).skin));
    expect(!is_valid(get(world, lamp, Drop_Probe).skin));
} @test

editor_drop_colours_and_component_references_are_described_by_type :: (t: *Test) {
    for c: Color.[.{ 0, 0, 0, 0 }, .{ 1, 1, 1, 1 }, .{ 0.5, 0.25, 0.125, 0.75 }, .{ 4, 8, 15.5, 1 }] {
        back := payload_color(color_payload(c));

        expect(back == c);
    }

    // Channels outside what the payload holds are clamped, not wrapped.
    big := payload_color(color_payload(.{ 100, -3, 0, 1 }));

    expect(big.r > 15.9 && big.r < 16 && big.g == 0);

    expect(component_ref_target(type_info(Entity)) == null);
    expect(component_ref_target(type_info(Component_Handle(Light))) == type_info(Light));
    expect(component_ref_target(type_info(Component_Handle(Rigid_Body))) == type_info(Rigid_Body));
} @test
