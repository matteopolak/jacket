#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";
Game_Engine :: #import,dir "../modules/Engine";

headless_game :: () -> *Game {
    return create_game(.{ window = false, threads = 0 });
}

fixed_steps_follow_time :: (t: *Test) {
    game := headless_game();

    defer destroy_game(game);
    fixed := 0;

    game.user_data = *fixed;
    add_system(game, "count", .FIXED_UPDATE, (g: *Game) {
        (cast(*int) g.user_data).* += 1;
    });
    for 1..30 tick(game, 1.0 / 30);

    assert(fixed == 60 && game.time.tick == 60);
    game.state = .PAUSED;
    tick(game, 1.0 / 30);
    assert(fixed == 60);
    step_once(game);
    tick(game, 1.0 / 30);
    assert(fixed == 61);
} @test

hierarchy_composes :: (t: *Test) {
    game := headless_game();

    defer destroy_game(game);
    w := *game.world;
    root := spawn_with(w, Transform.{ position = Vec3.{ 10, 0, 0 }, rotation = quat_axis_angle(Vec3.{ 0, 1, 0 }, PI / 2) }, Name.{ intern("root") });
    child := spawn_with(w, Transform.{ position = Vec3.{ 0, 0, -1 } });
    grandchild := spawn_with(w, Transform.{ position = Vec3.{ 0, 2, 0 } });

    assert(set_parent(w, grandchild, child));
    assert(set_parent(w, child, root));
    tick(game, 1.0 / 60);
    assert(approx_equal(world_position(w, child), Vec3.{ 9, 0, 0 }, 0.0001));
    assert(approx_equal(world_position(w, grandchild), Vec3.{ 9, 2, 0 }, 0.0001));
    assert(find_entity(w, "root") == root);
    assert(children_of(w, root).count == 1);
    despawn_tree(w, root);
    assert(entity_count(w) == 0);
} @test

steady_state_frames_do_not_allocate :: (t: *Test) {
    game := headless_game();

    defer destroy_game(game);
    push_allocator(as_allocator(*game.memory.heap));

    for i: 0..999 {
        e := spawn_with(*game.world, Transform.{ position = Vec3.{ cast(float) i, 0, 0 } }, Spin.{ speed = 2 });
        if i % 2 == 0 add(*game.world, e, Name.{ intern("spinner") });
    }

    for 1..5 tick(game, 1.0 / 60);

    tick(game, 1.0 / 60);
    frame := last_frame(*game.profiler);

    assert(frame.counters[Counter.ENTITIES_UPDATED] >= 2000);
    assert(frame.counters[Counter.ALLOCATIONS] == 0);
} @test

input_actions :: (t: *Test) {
    input: Game_Engine.Input_State; // the engine's, not the UI's that the editor tests import

    defer free(*input);
    bind(*input, "fire", .MOUSE_LEFT, .F);
    mouse_button(*input, .MOUSE_LEFT, true);
    assert(action_pressed(*input, "fire") && action_down(*input, "fire"));
    end_frame(*input);
    assert(!action_pressed(*input, "fire") && action_down(*input, "fire"));
    key_event(*input, .D, true);
    assert(wasd(*input) == Vec2.{ 1, 0 });
} @test

procedural_meshes_are_sane :: (t: *Test) {
    assets: Assets;

    defer free(*assets);

    for mesh: Mesh.[make_box(), make_sphere(), make_capsule(), make_cylinder(), make_torus(), make_plane()] {
        h := add_mesh(*assets, mesh);
        m := get(*assets.meshes, h);

        assert(m.indices.count % 3 == 0 && m.vertices.count > 0);
        for m.indices assert(it < cast(u32) m.vertices.count);
        for m.vertices assert(approx_equal(length(it.normal), 1, 0.001) && approx_equal(length(truncate(it.tangent)), 1, 0.001));
    }
} @test

// Terrain and bump maps come from seeded noise: a seed rebuilds them exactly, another seed differs.
noise_terrain_repeats_for_a_seed :: (t: *Test) {
    mesh, heights := make_terrain(16, 16, 4, 3);
    same_mesh, same := make_terrain(16, 16, 4, 3);
    other_mesh, other := make_terrain(16, 16, 4, 4);

    defer {
        release_asset(*mesh);
        release_asset(*same_mesh);
        release_asset(*other_mesh);
        array_free(heights);
        array_free(same);
        array_free(other);
    }

    assert(heights.count == 17 * 17);

    lowest := heights[0];
    highest := heights[0];
    differs := false;

    for heights {
        assert(it >= 0 && it <= 4);
        assert(it == same[it_index]);
        lowest = min(lowest, it);
        highest = max(highest, it);
        if it != other[it_index] differs = true;
    }

    assert(highest - lowest > 0.5 && differs);

    bump := make_bump_normals(32, 1, 5);

    defer release_asset(*bump);

    for y: 0..31 for x : 0..31 assert(bump.pixels[(y * 32 + x) * 4 + 2] > 127); // every normal faces out
} @test

// The INSTRUCTIONS counter grows with the work a frame does; without a hardware counter the
// profiler says why and counts 0.
frames_count_their_instructions :: (t: *Test) {
    game := headless_game();

    defer destroy_game(game);

    tick(game, 1.0 / 60);

    if game.profiler.instructions_error.count {
        assert(last_frame(*game.profiler).counters[Counter.INSTRUCTIONS] == 0);
        skip(t, game.profiler.instructions_error);
    }

    tick(game, 1.0 / 60);
    idle := last_frame(*game.profiler).counters[Counter.INSTRUCTIONS];

    for i: 0..1999 spawn_with(*game.world, Transform.{ position = Vec3.{ cast(float) i, 0, 0 } }, Spin.{ speed = 2 });

    tick(game, 1.0 / 60);
    tick(game, 1.0 / 60);
    busy := last_frame(*game.profiler).counters[Counter.INSTRUCTIONS];

    assert(idle > 0);
    assert(busy > idle + 2000 * 10, "a frame with 2000 spinning entities counted % against % idle", busy, idle);
} @test

game_frames_slow_down_out_of_focus :: (t: *Test) {
    options: Game_Options;

    // In front with vsync the display paces frames; behind other apps, or minimised, ten a second.
    expect_equal(frame_budget(options, focused = true, visible = true), 0.0);
    expect_equal(frame_budget(options, focused = false, visible = true), 1.0 / 10);
    expect_equal(frame_budget(options, focused = true, visible = false), 1.0 / 10);

    options.max_fps = 30;
    expect_equal(frame_budget(options, true, true), 1.0 / 30);
    options.background_fps = 60;
    expect_equal(frame_budget(options, false, true), 1.0 / 30);

    // With no background rate a hidden window still never spins.
    options = .{ background_fps = 0 };
    expect_equal(frame_budget(options, false, true), 0.0);
    expect(frame_budget(options, true, false) > 0);
} @test
