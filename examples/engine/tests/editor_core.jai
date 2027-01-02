// The editor's models, driven without a window: inspector edits through reflection and undo, the
// hierarchy operations, play snapshots, stepping, the console, picking, the timeline and the profiler.

#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Color";
#import "String";
#import "Extensions/Testing";
#import "Extensions/UI";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";
#import,dir "../editor";

editor_test_game :: () -> *Game {
    return create_game(.{ window = false, threads = 0 });
}

editor_test_editor :: (game: *Game) -> *Editor {
    return create_editor(game, null, null, .{ demo_scene = false });
}

// A script's exported parameters, as a game would write them.
Tinted :: struct {
    tint: Color;
    color_axis: Vec4; // a vector, whatever its name says
    glow: Vec3;
}

editor_colors_are_found_by_type :: (t: *Test) {
    expect_equal(editor_field(Tinted, "tint").kind, Field_Kind.COLOR);
    expect_equal(editor_field(Tinted, "color_axis").kind, Field_Kind.VECTOR4);
    expect_equal(editor_field(Tinted, "glow").kind, Field_Kind.VECTOR3);
    expect_equal(editor_field(Theme, "accent").kind, Field_Kind.COLOR);
    expect_equal(editor_field(Material, "emissive").kind, Field_Kind.COLOR);
} @Test

editor_field :: (type: Type, name: string) -> Field {
    fields := struct_fields(cast(*Type_Info_Struct) cast(*Type_Info) type,, temp);
    found := find_field(fields, name);
    assert(found != null, "no such field");
    return found.*;
}

editor_inspector_edit_and_undo :: (t: *Test) {
    game := editor_test_game();

    defer destroy_game(game);
    ed := editor_test_editor(game);

    defer close_editor(ed);

    e := spawn_with(*game.world, Name.{ intern("lamp") }, Transform.{}, Light.{ intensity = 3 });
    light := component_target(e, component_id(Light));
    transform := component_target(e, component_id(Transform));

    // A float with a range, through the same path the slider uses.
    intensity := editor_field(Light, "intensity");

    expect(intensity.kind == .FLOAT && intensity.has_range && intensity.high == 100);
    expect(set_field_number(ed, light, intensity, 7.5));
    expect_equal(get(*game.world, e, Light).intensity, 7.5);
    expect(can_undo(ed));
    expect_equal(undo_label(ed), "Light.intensity");

    // The same value again is not an edit.
    expect(!set_field_number(ed, light, intensity, 7.5));
    expect_equal(ed.undo.done.count, 1);

    expect(undo(ed));
    expect_equal(get(*game.world, e, Light).intensity, 3.0);
    expect(redo(ed));
    expect_equal(get(*game.world, e, Light).intensity, 7.5);
    undo(ed);

    // An enum, a bool, a colour, a nested vector and a quaternion in Euler degrees.
    kind := editor_field(Light, "kind");

    expect(kind.kind == .ENUM);
    set_field_enum(ed, light, kind, cast(s64) Light_Kind.SPOT);
    expect(get(*game.world, e, Light).kind == .SPOT);

    shadows := editor_field(Light, "cast_shadows");

    set_field_bool(ed, light, shadows, false);
    expect(!get(*game.world, e, Light).cast_shadows);

    color := editor_field(Light, "color");

    expect_equal(color.kind, Field_Kind.COLOR);
    red := Color.{ 1, 0, 0, 1 };

    set_field_bytes(ed, light, color, bytes_of(*red));
    expect(get(*game.world, e, Light).color == Color.{ 1, 0, 0, 1 });

    position := editor_field(Transform, "position");

    expect(position.kind == .VECTOR3);
    expect(!set_field_number(ed, transform, position, 1)); // a number does not fit a vector
    expect(get(*game.world, e, Transform).position != Vec3.{ 1, 0, 0 });
    set_field_vector(ed, transform, position, .{ 1, 2, 3, 0 });
    expect(get(*game.world, e, Transform).position == Vec3.{ 1, 2, 3 });
    expect(world_position(*game.world, e) == Vec3.{ 1, 2, 3 }); // the matrices follow at once

    rotation := editor_field(Transform, "rotation");

    expect(rotation.kind == .QUATERNION);
    set_field_vector(ed, transform, rotation, .{ 0, 90, 0, 0 });
    pitch_yaw_roll := quat_to_degrees(get(*game.world, e, Transform).rotation);

    expect(approx_equal(pitch_yaw_roll.y, 90, 0.01));

    text := editor_field(Name, "text");

    expect(text.kind == .STRING);
    set_field_string(ed, component_target(e, component_id(Name)), text, "renamed");
    expect_equal(name_of(*game.world, e), "renamed");

    // Everything comes back, in reverse.
    while can_undo(ed) undo(ed);

    expect_equal(name_of(*game.world, e), "lamp");
    expect(get(*game.world, e, Transform).position == Vec3.{});
    expect(get(*game.world, e, Light).color == Light.{}.color);
    expect(get(*game.world, e, Light).kind == .DIRECTIONAL);
    expect(get(*game.world, e, Light).cast_shadows);
    expect_equal(get(*game.world, e, Light).intensity, 3.0);
} @Test

editor_drag_is_one_undo_step :: (t: *Test) {
    game := editor_test_game();

    defer destroy_game(game);
    ed := editor_test_editor(game);

    defer close_editor(ed);

    e := spawn_with(*game.world, Light.{ intensity = 1 });
    light := component_target(e, component_id(Light));
    intensity := editor_field(Light, "intensity");

    begin_drag(ed);
    for 2..20 set_field_number(ed, light, intensity, cast(float64) it);

    end_drag(ed);

    expect_equal(ed.undo.done.count, 1);
    expect_equal(get(*game.world, e, Light).intensity, 20.0);
    undo(ed);
    expect_equal(get(*game.world, e, Light).intensity, 1.0);
} @Test

editor_settings_structs_edit_with_undo :: (t: *Test) {
    game := editor_test_game();

    defer destroy_game(game);
    ed := editor_test_editor(game);

    defer close_editor(ed);

    // Render settings are plain data the editor owns; the sliders come from their @Range notes.
    fields := struct_fields(type_info(Render_Settings),, temp);
    shadow_size := find_field(fields, "shadow_size");

    expect(shadow_size != null && shadow_size.kind == .INT && shadow_size.low == 256 && shadow_size.high == 4096);
    expect(find_field(fields, "sky_top").kind == .COLOR);
    expect(find_field(fields, "debug_view").kind == .ENUM);
    expect(find_field(fields, "shadows").kind == .BOOL);

    target := raw_target(*ed.render_settings, "Render settings");

    expect(set_field_number(ed, target, shadow_size.*, 1024));
    expect_equal(ed.render_settings.shadow_size, 1024);
    undo(ed);
    expect_equal(ed.render_settings.shadow_size, 2048);
} @Test

editor_add_and_remove_components :: (t: *Test) {
    game := editor_test_game();

    defer destroy_game(game);
    ed := editor_test_editor(game);

    defer close_editor(ed);

    e := spawn_with(*game.world, Transform.{});

    expect(add_component_cmd(ed, e, component_info(Light)));
    expect(has(*game.world, e, Light));
    expect(!add_component_cmd(ed, e, component_info(Light)));

    get(*game.world, e, Light).intensity = 9; // edited without the editor, then removed
    expect(remove_component_cmd(ed, e, component_info(Light)));
    expect(!has(*game.world, e, Light));

    undo(ed);
    expect(has(*game.world, e, Light));
    expect_equal(get(*game.world, e, Light).intensity, 9.0); // restored with its value
    undo(ed);
    expect(!has(*game.world, e, Light));
    redo(ed);
    expect(has(*game.world, e, Light));
    expect_equal(get(*game.world, e, Light).intensity, 3.0); // a fresh default
} @Test

editor_hierarchy_reparent_duplicate_delete :: (t: *Test) {
    game := editor_test_game();

    defer destroy_game(game);
    ed := editor_test_editor(game);

    defer close_editor(ed);

    world := *game.world;
    a := spawn_with(world, Name.{ intern("a") }, Transform.{ position = .{ 10, 0, 0 } });
    b := spawn_with(world, Name.{ intern("b") }, Transform.{ position = .{ 0, 5, 0 } });
    c := spawn_with(world, Name.{ intern("c") }, Transform.{ position = .{ 0, 0, 1 } });

    update_world_matrices(world);

    // Reparenting keeps the world position and moves the local one.
    expect(reparent(ed, b, a));
    expect_equal(parent_of(world, b), a);
    expect(approx_equal(world_position(world, b), .{ 0, 5, 0 }, 0.0001));
    expect(approx_equal(get(world, b, Transform).position, .{ -10, 5, 0 }, 0.0001));
    expect(!reparent(ed, a, b)); // a cycle is refused
    expect(!reparent(ed, b, a)); // already there

    expect(reparent(ed, c, b));
    undo(ed);
    expect_equal(parent_of(world, c), NO_ENTITY);
    undo(ed);
    expect_equal(parent_of(world, b), NO_ENTITY);
    expect(approx_equal(get(world, b, Transform).position, .{ 0, 5, 0 }, 0.0001));
    redo(ed);
    redo(ed);
    expect_equal(parent_of(world, c), b);

    // Duplicate the whole subtree under a.
    select_only(ed, a);
    before := entity_count(world);

    expect_equal(duplicate_selection(ed), 1);
    expect_equal(entity_count(world), before + 3);
    copy := selected_entity(ed);

    expect(copy != a);
    expect_equal(name_of(world, copy), "a (1)");
    expect_equal(children_of(world, copy).count, 1);
    expect_equal(is_valid(parent_of(world, copy)), false);

    undo(ed);
    expect_equal(entity_count(world), before);
    redo(ed);
    expect_equal(entity_count(world), before + 3);

    // Delete the original subtree; undo brings it back whole, with new handles that the history follows.
    select_only(ed, a);
    expect_equal(delete_selection(ed), 1);
    expect(!alive(world, a) && !alive(world, b) && !alive(world, c));
    expect_equal(entity_count(world), 3);
    expect_equal(selected_entity(ed), NO_ENTITY);

    undo(ed);
    expect_equal(entity_count(world), before + 3);
    restored := find_entity(world, "a");

    expect(is_valid(restored));
    expect_equal(children_of(world, restored).count, 1);
    grandchildren := children_of(world, children_of(world, restored)[0]);

    expect_equal(grandchildren.count, 1);
    expect_equal(name_of(world, grandchildren[0]), "c");

    // The edits older than the delete still work on the restored entities.
    while can_undo(ed) undo(ed);

    expect_equal(entity_count(world), 3);
    expect(approx_equal(get(world, find_entity(world, "b"), Transform).position, .{ 0, 5, 0 }, 0.0001));
    expect_equal(parent_of(world, find_entity(world, "c")), NO_ENTITY);
} @Test

editor_create_rename_and_selection :: (t: *Test) {
    game := editor_test_game();

    defer destroy_game(game);
    ed := editor_test_editor(game);

    defer close_editor(ed);

    box := create_entity(ed, .BOX, .{ 1, 2, 3 });

    expect_equal(selected_entity(ed), box);
    expect(has(*game.world, box, Mesh_Renderer));
    expect(world_position(*game.world, box) == Vec3.{ 1, 2, 3 });

    second := create_entity(ed, .BOX);

    expect_equal(name_of(*game.world, second), "Box (1)");

    expect(rename_entity(ed, box, "Crate"));
    expect_equal(name_of(*game.world, box), "Crate");
    undo(ed);
    expect_equal(name_of(*game.world, box), "Box");

    // Selection: add, toggle, clear; a deleted entity leaves it.
    select_only(ed, box);
    select_add(ed, second);
    expect_equal(ed.selection.count, 2);
    expect_equal(selected_entity(ed), second);
    toggle_select(ed, second);
    expect_equal(ed.selection.count, 1);
    expect_equal(selected_entity(ed), box);
    delete_entity(ed, box);
    expect_equal(ed.selection.count, 0);

    undo(ed); // the delete
    undo(ed); // the rename's undo... was already taken: this takes back the second create
    expect(entity_count(*game.world) <= 1);
} @Test

editor_play_restores_the_scene :: (t: *Test) {
    game := editor_test_game();

    defer destroy_game(game);
    ed := editor_test_editor(game);

    defer close_editor(ed);

    world := *game.world;
    a := spawn_with(world, Name.{ intern("spinner") }, Transform.{ position = .{ 1, 0, 0 } }, Spin.{ speed = 2 });
    b := spawn_with(world, Name.{ intern("child") }, Transform.{ position = .{ 0, 1, 0 } });

    set_parent(world, b, a);
    gone := spawn_with(world, Name.{ intern("doomed") }, Transform.{});

    spawn_with(world, Name.{ intern("last") }, Transform.{});
    despawn(world, gone); // a hole in the entity indices
    edit := create_entity(ed, .SPHERE);

    select_only(ed, a);

    before := scene_to_string(world, *game.assets);

    defer Basic.free(before.data);
    time_before := game.time;
    history_before := ed.undo.done.count;

    editor_play(ed);
    expect(is_playing(ed));
    for 1..30 editor_frame(ed, 1.0 / 60);

    expect(game.time.tick >= 25);

    // The simulation spun the entity, and edits and spawns during play change the scene.
    after_play := scene_to_string(world, *game.assets);

    defer Basic.free(after_play.data);
    expect(after_play != before);

    spawn_with(world, Name.{ intern("spawned in play") }, Transform.{});
    create_entity(ed, .BOX);
    delete_entity(ed, b);
    editor_pause(ed);
    expect_equal(game.state, Play_State.PAUSED);

    editor_stop(ed);
    expect(!is_playing(ed));

    restored := scene_to_string(world, *game.assets);

    defer Basic.free(restored.data);
    expect_equal(restored, before);
    expect_equal(game.time.tick, time_before.tick);
    expect_equal(game.time.time, time_before.time);
    expect_equal(ed.undo.done.count, history_before);
    expect(alive(world, a) && alive(world, b) && alive(world, edit));
    for ed.selection expect(alive(world, it)); // what play selected is gone, nothing dangles

    expect_equal(get(world, b, Parent).entity, a);

    // The history still works after the restore.
    undo(ed);
    expect(!alive(world, edit));

    // Frames in the edit view do not simulate.
    tick_before := game.time.tick;

    for 1..10 editor_frame(ed, 1.0 / 60);

    expect_equal(game.time.tick, tick_before);
} @Test

editor_step_advances_one_fixed_tick :: (t: *Test) {
    game := editor_test_game();

    defer destroy_game(game);
    ed := editor_test_editor(game);

    defer close_editor(ed);

    add_system(game, "count", .FIXED_UPDATE, (g: *Game) {
        g.user_data = cast(*void) (cast(s64) g.user_data + 1);
    });
    spawn_with(*game.world, Transform.{}, Spin.{});

    editor_frame(ed, 0.5); // the edit view: nothing runs
    expect_equal(cast(s64) game.user_data, 0);

    editor_step(ed);
    expect_equal(game.state, Play_State.PAUSED);
    start := game.time.tick;

    editor_frame(ed, 0.5);
    expect_equal(game.time.tick, start + 1);
    expect_equal(cast(s64) game.user_data, 1);

    // Paused frames do nothing until the next step.
    for 1..5 editor_frame(ed, 0.5);

    expect_equal(game.time.tick, start + 1);

    editor_step(ed);
    editor_frame(ed, 0.5);
    expect_equal(game.time.tick, start + 2);
    expect_equal(cast(s64) game.user_data, 2);

    // Play resumes from the pause, and the clock moves by frames again.
    editor_play(ed);
    editor_frame(ed, 5 * game.time.fixed_dt + 0.001);
    expect(game.time.tick >= start + 6);

    editor_stop(ed);
    expect_equal(game.time.tick, 0);
} @Test

editor_console_captures_logs :: (t: *Test) {
    game := editor_test_game();

    defer destroy_game(game);
    ed := editor_test_editor(game);

    defer close_editor(ed);

    console_clear(ed);
    log("hello %", "world");
    log("careful", level = .WARNING);
    log("broken", level = .ERROR);

    expect_equal(log_entries.count, 3);
    expect_equal(console_lines(ed).count, 3);

    console_poll(ed);
    before := ed.console_rev;

    log("another");
    console_poll(ed);
    expect(ed.console_rev > before);

    ed.console.show_info = false;
    lines := console_lines(ed);

    expect_equal(lines.count, 2);
    expect_equal(log_entries[lines[0]].level, Log_Level.WARNING);

    ed.console.show_info = true;
    set_contents(*ed.console_filter, "WORLD");
    lines = console_lines(ed);
    expect_equal(lines.count, 1);
    expect_equal(log_entries[lines[0]].text, "hello world");

    console_clear(ed);
    expect_equal(log_entries.count, 0);
} @Test

editor_picking_selects_the_right_entity :: (t: *Test) {
    game := editor_test_game();

    defer destroy_game(game);
    ed := editor_test_editor(game);

    defer close_editor(ed);

    // Three boxes in a row and a sphere behind the middle one.
    left := create_entity(ed, .BOX, .{ -3, 0, 0 });
    middle := create_entity(ed, .BOX, .{ 0, 0, 0 });
    right := create_entity(ed, .BOX, .{ 3, 0, 0 });
    behind := create_entity(ed, .SPHERE, .{ 0, 0, -4 });

    clear_selection(ed);

    ed.camera = .{ position = .{ 0, 0, 10 }, yaw = 0, pitch = 0, fov = 60 };
    ed.viewport.width = 400;
    ed.viewport.height = 300;

    // The centre of the view looks at the middle box, which hides the sphere.
    ray := camera_pixel_ray(ed.camera, 400, 300, 200, 150);

    expect(approx_equal(ray.direction, .{ 0, 0, -1 }, 0.01));
    hit, distance := pick_entity(game, ray);

    expect_equal(hit, middle);
    expect(approx_equal(distance, 9.5, 0.01));

    // Aim at each box through the pixel its centre projects to.
    for target: Entity.[left, right, behind] {
        pixel, visible := world_to_pixel(ed.camera, 400, 300, world_position(*game.world, target));

        expect(visible);
        picked := click_select(ed, pixel.x, pixel.y, false);

        if target == behind {
            expect_equal(picked, middle); // hidden behind the middle box
        } else {
            expect_equal(picked, target);
            expect_equal(selected_entity(ed), target);
        }
    }

    // Clicking nothing clears; additive clicks build a selection.
    click_select(ed, 5, 5, false);
    expect_equal(ed.selection.count, 0);
    pixel_left, _ := world_to_pixel(ed.camera, 400, 300, .{ -3, 0, 0 });
    pixel_right, _ := world_to_pixel(ed.camera, 400, 300, .{ 3, 0, 0 });

    click_select(ed, pixel_left.x, pixel_left.y, true);
    click_select(ed, pixel_right.x, pixel_right.y, true);
    expect_equal(ed.selection.count, 2);
    expect(is_selected(ed, left) && is_selected(ed, right));

    // A scaled and rotated box is picked by its own shape: a point beside the thin edge misses.
    set_local_transform(ed, middle, .{ position = .{ 0, 0, 0 }, rotation = quat_axis_angle(.{ 0, 0, 1 }, PI / 4), scale = .{ 4, 0.2, 1 } });
    ray = camera_pixel_ray(ed.camera, 400, 300, 200, 150);
    expect_equal(pick_entity(game, ray), middle);
    corner, _ := world_to_pixel(ed.camera, 400, 300, .{ 1.2, 1.2, 0 }); // far end of the diagonal bar

    expect_equal(pick_entity(game, camera_pixel_ray(ed.camera, 400, 300, corner.x, corner.y)), middle);
    off, _ := world_to_pixel(ed.camera, 400, 300, .{ 1.2, -1.2, 0 }); // the opposite diagonal is empty

    expect_equal(pick_entity(game, camera_pixel_ray(ed.camera, 400, 300, off.x, off.y)), NO_ENTITY);
} @Test

editor_timeline_curves_scrub_and_play :: (t: *Test) {
    game := editor_test_game();

    defer destroy_game(game);
    ed := editor_test_editor(game);

    defer close_editor(ed);

    e := spawn_with(*game.world, Transform.{}, Light.{ intensity = 1 });

    select_only(ed, e);
    timeline_set_entity(ed, e);

    expect_equal(timeline_add_track(ed, "Nonsense.value"), -1);
    paths := animatable_paths(*game.world, e);
    found := false;

    for paths if it == "Light.intensity" found = true;

    expect(found);

    track := timeline_add_track(ed, "Light.intensity");

    expect_equal(track, 0);
    expect_equal(timeline_add_track(ed, "Light.intensity"), -1); // no duplicates
    move := timeline_add_track(ed, "Transform.position.y");

    timeline_add_key(ed, track, 0, 0);
    timeline_add_key(ed, track, 2, 10);
    timeline_add_key(ed, move, 0, 0);
    timeline_add_key(ed, move, 2, -4);
    expect_equal(ed.timeline.clip.duration, 2.0);

    expect_equal(timeline_value(ed, track, 1), 5.0);
    expect_equal(timeline_value(ed, track, -1), 0.0);
    expect_equal(timeline_value(ed, track, 9), 10.0);

    // Scrubbing writes the values into the entity.
    expect_equal(timeline_scrub(ed, 1), 2);
    expect_equal(get(*game.world, e, Light).intensity, 5.0);
    expect_equal(get(*game.world, e, Transform).position.y, -2.0);

    // A key at the playhead takes the property's current value.
    ed.timeline.time = 1;
    index := timeline_key_here(ed, track);

    expect_equal(ed.timeline.clip.tracks[track].curve.keys.count, 3);
    expect_equal(ed.timeline.clip.tracks[track].curve.keys[index].value, 5.0);

    // Playing advances the playhead with the frame and loops.
    ed.timeline.playing = true;
    ed.timeline.time = 0;
    timeline_tick(ed, 0.5);
    expect_equal(ed.timeline.time, 0.5);
    expect_equal(get(*game.world, e, Light).intensity, 2.5);
    timeline_tick(ed, 2.0);
    expect_equal(ed.timeline.time, 0.5); // 2.5 wrapped at 2

    // Leaving puts the scene back as it was.
    timeline_restore(ed);
    expect_equal(get(*game.world, e, Light).intensity, 1.0);
    expect_equal(get(*game.world, e, Transform).position.y, 0.0);

    // Removing keys and tracks.
    timeline_remove_key(ed, track, 1);
    expect_equal(ed.timeline.clip.tracks[track].curve.keys.count, 2);
    timeline_remove_track(ed, move);
    expect_equal(ed.timeline.clip.tracks.count, 1);
} @Test

editor_profiler_reads_counters :: (t: *Test) {
    game := editor_test_game();

    defer destroy_game(game);
    ed := editor_test_editor(game);

    defer close_editor(ed);

    add_system(game, "draws", .RENDER, (g: *Game) {
        count(.DRAWS, 7);
        count(.TRIANGLES, 100);
    });

    spawn_with(*game.world, Transform.{}, Spin.{});
    for 1..5 editor_frame(ed, 1.0 / 60);

    draws := profiler_series(ed, .DRAWS);

    expect_equal(draws.count, 5);
    for draws expect_equal(it, 7.0);

    expect_equal(profiler_series(ed, .TRIANGLES)[4], 100.0);

    frame_ms := profiler_series(ed, .FRAME_MS);

    expect_equal(frame_ms.count, 5);
    for frame_ms expect(it >= 0);

    found_draws := false;

    for line: profiler_counter_lines(ed) {
        if begins_with(line, "draws: 7") found_draws = true;
    }

    expect(found_draws);

    zones := profiler_zone_lines(ed);

    expect(zones.count > 0);
    expect(contains(zones[0], "frame"));

    mean, low, high := counter_stats(*game.profiler, .DRAWS, 60);

    expect_equal(mean, 7.0);
    expect(low == 7 && high == 7);
} @Test

editor_assets_list_and_assign :: (t: *Test) {
    game := editor_test_game();

    defer destroy_game(game);
    ed := editor_test_editor(game);

    defer close_editor(ed);

    box := create_entity(ed, .BOX);
    sphere_mesh := primitive_mesh(game, .SPHERE);
    green := add_material(*game.assets, .{ base_color = .{ 0, 1, 0, 1 } }, "Green");

    meshes := asset_entries(game, asset_type(Mesh));

    expect_equal(meshes.count, 2);
    expect_equal(meshes[0].name, "Box");

    materials := asset_entries(game, asset_type(Material));

    expect_equal(materials.count, 2);

    expect(assign_asset(ed, meshes[1]));
    expect(get(*game.world, box, Mesh_Renderer).mesh == sphere_mesh);
    expect(assign_asset(ed, materials[1]));
    expect(get(*game.world, box, Mesh_Renderer).material == green);
    undo(ed);
    expect(get(*game.world, box, Mesh_Renderer).material == default_material(game));
    expect_equal(asset_total(game), 4);
} @Test

// A script's reference to another entity.
Follows :: struct {
    target: Entity;
}

// References are held as handles, in components and in the history's bytes: an undo that brings an entity back has to
// bring back the handle they hold.
editor_undo_delete_restores_the_handles_references_hold :: (t: *Test) {
    game := editor_test_game();

    defer destroy_game(game);
    register_components(.[Follows]);
    ed := editor_test_editor(game);

    defer close_editor(ed);

    world := *game.world;
    first := spawn_with(world, Name.{ intern("first") }, Transform.{});
    second := spawn_with(world, Name.{ intern("second") }, Transform.{});
    follower := spawn_with(world, Name.{ intern("follower") }, Transform.{}, Follows.{ target = first });
    target := component_target(follower, component_id(Follows));
    field := editor_field(Follows, "target");

    expect(set_field_bytes(ed, target, field, .{ size_of(Entity), cast(*u8) *second }));
    expect(delete_entity(ed, first));
    expect(delete_entity(ed, second));

    // Both deletes, then the edit that stopped following `first`.
    expect(undo(ed));
    expect(undo(ed));
    expect(alive(world, second));
    expect(get(world, follower, Follows).target == second);
    expect(undo(ed));
    expect(alive(world, first));
    expect(get(world, follower, Follows).target == first);
    expect_equal(name_of(world, get(world, follower, Follows).target), "first");

    expect(redo(ed));
    expect(redo(ed));
    expect(redo(ed));
    expect(!alive(world, first) && !alive(world, second));
} @Test

// Fields with and without a range, for the label tooltips.
Tipped :: struct {
    ambient: float = 1; @Range(0,4)
    plain: int;
    spread: float = 0.5; @Range(0,2.5)
    sky_color: Color;
}

editor_field_tooltips_say_only_what_is_new :: (t: *Test) {
    // The name repeats the label, so only the range follows it.
    expect_equal(field_tip(editor_field(Tipped, "ambient")), "Ambient\nRange: 0 to 4");
    expect_equal(field_tip(editor_field(Tipped, "plain")), "Plain");
    expect_equal(field_tip(editor_field(Tipped, "sky_color")), "Sky Color");

    // Numbers are written without trailing zeros.
    expect_equal(field_tip(editor_field(Tipped, "spread")), "Spread\nRange: 0 to 2.5");

    // A nested member shows the path that leads to it.
    nested := Field.{ name = "stats.health", label = "health" };

    expect_equal(field_tip(nested), "Health\nstats.health");
} @Test

editor_numbers_are_written_without_padding :: (t: *Test) {
    expect_equal(format_number(0, false), "0");
    expect_equal(format_number(4, false), "4");
    expect_equal(format_number(2.5, false), "2.5");
    expect_equal(format_number(0.125, false), "0.125");
    expect_equal(format_number(-3, true), "-3");
} @Test

// Scrubbing only previews: what is saved or copied during a preview has the values from before it.
editor_saving_after_a_scrub_keeps_the_values_from_before_it :: (t: *Test) {
    game := editor_test_game();

    defer destroy_game(game);
    ed := editor_test_editor(game);

    defer close_editor(ed);

    world := *game.world;
    e := spawn_with(world, Name.{ intern("lamp") }, Transform.{}, Light.{ intensity = 3 });

    timeline_set_entity(ed, e);
    track := timeline_add_track(ed, "Light.intensity");

    timeline_add_key(ed, track, 0, 1);
    timeline_add_key(ed, track, 2, 9);
    timeline_scrub(ed, 2);

    scene := owned_scratch_path(t, "scrubbed.scene.json");
    prefab := owned_scratch_path(t, "scrubbed.prefab");
    state := owned_scratch_path(t, "scrubbed.reload.json");

    defer {
        file_delete(scene);
        file_delete(prefab);
        file_delete(state);
    }

    expect(editor_save_scene(ed, scene));
    expect_saved_intensity(scene, "\"intensity\": 3");

    select_only(ed, e);
    expect(save_selection_as_prefab(ed, prefab));
    expect_saved_intensity(prefab, "\"intensity\": 3");

    expect(save_reload_state(ed, state));
    expect_saved_intensity(state, "\\\"intensity\\\": 3");

    // The preview stays on screen.
    expect(get(world, e, Light).intensity == 9);

    copy := duplicate_entity(ed, e);

    expect(get(world, copy, Light).intensity == 3);
    expect(get(world, e, Light).intensity == 9);

    // A deleted entity comes back without the preview.
    expect(delete_entity(ed, e));
    expect(undo(ed));
    restored := find_entity(world, "lamp");

    expect(get(world, restored, Light).intensity == 3);
} @Test

expect_saved_intensity :: (path: string, wanted: string) {
    text, read := read_entire_file(path);
    defer Basic.free(text.data);

    assert(read && contains(text, wanted), "% does not have %: %", path, wanted, text);
}

editor_adding_a_track_during_a_preview_keeps_the_values_from_before_it :: (t: *Test) {
    game := editor_test_game();

    defer destroy_game(game);
    ed := editor_test_editor(game);

    defer close_editor(ed);

    world := *game.world;
    e := spawn_with(world, Transform.{}, Light.{ intensity = 3 });

    timeline_set_entity(ed, e);
    track := timeline_add_track(ed, "Light.intensity");

    timeline_add_key(ed, track, 0, 9);
    timeline_scrub(ed, 0);

    height := timeline_add_track(ed, "Transform.position.y");

    timeline_add_key(ed, height, 0, 4);
    timeline_scrub(ed, 0);
    timeline_restore(ed);

    expect(get(world, e, Light).intensity == 3);
    expect(get(world, e, Transform).position.y == 0);
} @Test

Editor_Trail :: struct {
    points: [..] s32;
}

editor_undo_restores_a_removed_components_arrays :: (t: *Test) {
    game := editor_test_game();

    defer destroy_game(game);
    ed := editor_test_editor(game);

    defer close_editor(ed);

    e := spawn(*game.world);

    add(*game.world, e, Editor_Trail.{});
    array_add(*get(*game.world, e, Editor_Trail).points, 4, 5);

    // The removed values are kept by the undo step, and come back every time it is undone.
    expect(remove_component_cmd(ed, e, component_info(Editor_Trail)));

    for 1..2 {
        undo(ed);
        points := get(*game.world, e, Editor_Trail).points;

        expect_equal(points.count, 2);
        expect_equal(points[0] + points[1], 9);
        redo(ed);
        expect(!has(*game.world, e, Editor_Trail));
    }
} @Test
