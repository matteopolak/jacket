#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";

graph_game :: (threads: s64 = 0) -> *Game {
    game := create_game(.{ window = false, threads = threads });
    enable_animation(game);
    return game;
}

// A one-second clip that holds joint 0 at x = `x`.
graph_const_clip :: (x: float, joint: s32 = 0) -> Animation_Clip {
    clip: Animation_Clip;
    add_translation_channel(*clip, joint, .[0, 1], .[Vec3.{ x, 0, 0 }, Vec3.{ x, 0, 0 }]);
    return clip;
}

// An arm animator with a graph; the graph is built by `build`.
graph_arm :: (game: *Game, graph: Animation_Graph) -> Entity {
    lib := animation_library(game);
    skeleton := add_skeleton(lib, make_demo_arm(), "arm");
    return spawn_with(*game.world, Transform.{}, Animator.{ skeleton = skeleton, graph = add_graph(lib, graph) });
}

x_of_root :: (game: *Game, e: Entity) -> float {
    return current_pose(game, e)[0].position.x;
}

blend_tree_1d_weights :: (t: *Test) {
    graph: Animation_Graph;

    defer release_asset(*graph);
    add_param(*graph, "speed", .FLOAT);
    tree := add_blend_1d(*graph, "speed");
    for x: float.[4, 0, 2] add_blend_child(*graph, tree, add_clip_motion(*graph, .{}), x);

    motion := *graph.motions[tree];

    assert(motion.children[0].threshold == 0 && motion.children[1].threshold == 2 && motion.children[2].threshold == 4);

    lo, hi, w := blend_weights_1d(motion, 1);

    assert(lo == 0 && hi == 1 && w == 0.5);
    lo, hi, w = blend_weights_1d(motion, 3);
    assert(lo == 1 && hi == 2 && w == 0.5);
    lo, hi, w = blend_weights_1d(motion, -5);
    assert(lo == 0 && hi == 0);
    lo, hi, w = blend_weights_1d(motion, 99);
    assert(lo == 2 && hi == 2);
    lo, hi, w = blend_weights_1d(motion, 2);
    assert((lo == 0 && hi == 1 && w == 1) || (lo == 1 && hi == 2 && w == 0));
} @test

blend_tree_1d_drives_the_pose :: (t: *Test) {
    game := graph_game();

    defer destroy_game(game);
    lib := animation_library(game);

    graph: Animation_Graph;

    add_param(*graph, "speed", .FLOAT);
    tree := add_blend_1d(*graph, "speed");

    add_blend_child(*graph, tree, add_clip_motion(*graph, add_clip(lib, graph_const_clip(0))), 0);
    add_blend_child(*graph, tree, add_clip_motion(*graph, add_clip(lib, graph_const_clip(10))), 1);
    add_blend_child(*graph, tree, add_clip_motion(*graph, add_clip(lib, graph_const_clip(30))), 3);
    add_state(*graph, "move", tree);
    e := graph_arm(game, graph);

    tick(game, 0.1);
    assert(x_of_root(game, e) == 0);

    set_float(game, e, "speed", 0.25);
    tick(game, 0.1);
    assert(approx_equal(x_of_root(game, e), 2.5, 0.0001));

    set_float(game, e, "speed", 2);
    tick(game, 0.1);
    assert(approx_equal(x_of_root(game, e), 20, 0.0001));

    set_float(game, e, "speed", 10);
    tick(game, 0.1);
    assert(approx_equal(x_of_root(game, e), 30, 0.0001));
} @test

blend_tree_2d_weights_sum_to_one :: (t: *Test) {
    graph: Animation_Graph;

    defer release_asset(*graph);
    add_param(*graph, "x", .FLOAT);
    add_param(*graph, "y", .FLOAT);
    tree := add_blend_2d(*graph, "x", "y");

    for p: Vec2.[Vec2.{ 0, 0 }, Vec2.{ 1, 0 }, Vec2.{ 0, 1 }, Vec2.{ -1, 0 }, Vec2.{ 0, -1 }, Vec2.{ 2, 2 }] {
        add_blend_child(*graph, tree, add_clip_motion(*graph, .{}), position = p);
    }

    indices: [4] s32;
    weights: [4] float;
    motion := *graph.motions[tree];

    n := blend_weights_2d(motion, Vec2.{ 1, 0 }, indices, weights);

    assert(n == 1 && indices[0] == 1 && weights[0] == 1);

    for point: Vec2.[Vec2.{ 0.3, 0.2 }, Vec2.{ -0.7, 0.1 }, Vec2.{ 0.5, -0.5 }, Vec2.{ 1.5, 1.5 }] {
        n = blend_weights_2d(motion, point, indices, weights);
        assert(n == 4);
        total := 0.0;

        for 0..n - 1 {
            assert(weights[it] > 0);
            total += weights[it];
        }

        assert(approx_equal(total, 1, 0.0001));
    }
} @test

blend_tree_2d_drives_the_pose :: (t: *Test) {
    game := graph_game();

    defer destroy_game(game);
    lib := animation_library(game);

    graph: Animation_Graph;

    add_param(*graph, "x", .FLOAT);
    add_param(*graph, "y", .FLOAT);
    tree := add_blend_2d(*graph, "x", "y");

    add_blend_child(*graph, tree, add_clip_motion(*graph, add_clip(lib, graph_const_clip(0))), position = Vec2.{ 0, 0 });
    add_blend_child(*graph, tree, add_clip_motion(*graph, add_clip(lib, graph_const_clip(8))), position = Vec2.{ 1, 0 });
    add_state(*graph, "move", tree);
    e := graph_arm(game, graph);

    set_float(game, e, "x", 0.5);
    tick(game, 0.1);
    assert(approx_equal(x_of_root(game, e), 4, 0.0001));
    set_float(game, e, "x", 1);
    tick(game, 0.1);
    assert(approx_equal(x_of_root(game, e), 8, 0.0001));
} @test

state_machine_condition_and_crossfade :: (t: *Test) {
    game := graph_game();

    defer destroy_game(game);
    lib := animation_library(game);

    graph: Animation_Graph;

    add_param(*graph, "speed", .FLOAT);
    idle := add_state(*graph, "idle", add_clip_motion(*graph, add_clip(lib, graph_const_clip(0))));
    run := add_state(*graph, "run", add_clip_motion(*graph, add_clip(lib, graph_const_clip(10))));
    go := add_transition(*graph, idle, run, duration = 0.5);

    add_condition(*graph, go, "speed", .GREATER, 0.5);
    stop := add_transition(*graph, run, idle, duration = 0.5);

    add_condition(*graph, stop, "speed", .LESS, 0.5);
    e := graph_arm(game, graph);

    tick(game, 0.1);
    assert(current_state(game, e) == "idle" && !is_transitioning(game, e));

    // The condition becomes true: the machine switches and starts fading.
    set_float(game, e, "speed", 1);
    tick(game, 0.1);
    assert(current_state(game, e) == "run" && is_transitioning(game, e));
    assert(transition_progress(game, e) == 0 && x_of_root(game, e) == 0);

    for 1..5 {
        tick(game, 0.1);
        expected := cast(float) it * 0.2;

        if it < 5 {
            assert(is_transitioning(game, e));
            assert(approx_equal(transition_progress(game, e), expected, 0.001));
            assert(approx_equal(x_of_root(game, e), expected * 10, 0.01));
        }
    }

    assert(!is_transitioning(game, e) && transition_progress(game, e) == 1);
    assert(approx_equal(x_of_root(game, e), 10, 0.0001));

    // And back again.
    set_float(game, e, "speed", 0);
    tick(game, 0.1);
    assert(current_state(game, e) == "idle" && is_transitioning(game, e));
} @test

state_machine_exit_time :: (t: *Test) {
    game := graph_game();

    defer destroy_game(game);
    lib := animation_library(game);

    graph: Animation_Graph;
    intro := add_state(*graph, "intro", add_clip_motion(*graph, add_clip(lib, graph_const_clip(1))), looping = false);
    main := add_state(*graph, "main", add_clip_motion(*graph, add_clip(lib, graph_const_clip(2))));

    add_transition(*graph, intro, main, duration = 0, exit_time = 1);
    e := graph_arm(game, graph);

    for 1..3 {
        tick(game, 0.25);
        assert(current_state(game, e) == "intro");
    }

    tick(game, 0.25);
    assert(current_state(game, e) == "main" && !is_transitioning(game, e));
    tick(game, 0.25);
    assert(x_of_root(game, e) == 2);
} @test

state_machine_triggers_and_bools :: (t: *Test) {
    game := graph_game();

    defer destroy_game(game);
    lib := animation_library(game);

    graph: Animation_Graph;

    add_param(*graph, "jump", .TRIGGER);
    add_param(*graph, "grounded", .BOOL, 1);
    ground := add_state(*graph, "ground", add_clip_motion(*graph, add_clip(lib, graph_const_clip(0))));
    air := add_state(*graph, "air", add_clip_motion(*graph, add_clip(lib, graph_const_clip(5))));
    up := add_transition(*graph, ground, air, duration = 0);

    add_condition(*graph, up, "jump", .TRIGGER);
    down := add_transition(*graph, air, ground, duration = 0);

    add_condition(*graph, down, "grounded", .IS_TRUE);
    e := graph_arm(game, graph);

    tick(game, 0.1);
    assert(current_state(game, e) == "ground");

    assert(fire_trigger(game, e, "jump"));
    set_bool(game, e, "grounded", false);
    tick(game, 0.1);
    assert(current_state(game, e) == "air");
    assert(!get_bool(game, e, "jump")); // consumed by the transition

    tick(game, 0.1);
    assert(current_state(game, e) == "air"); // a spent trigger does not fire again

    set_bool(game, e, "grounded", true);
    tick(game, 0.1);
    assert(current_state(game, e) == "ground");
    assert(!set_bool(game, e, "nope", true));
} @test

play_state_forces_a_crossfade :: (t: *Test) {
    game := graph_game();

    defer destroy_game(game);
    lib := animation_library(game);

    graph: Animation_Graph;

    add_state(*graph, "a", add_clip_motion(*graph, add_clip(lib, graph_const_clip(0))));
    add_state(*graph, "b", add_clip_motion(*graph, add_clip(lib, graph_const_clip(4))));
    e := graph_arm(game, graph);

    tick(game, 0.1);
    assert(play_state(game, e, "b", 0.4));
    assert(!play_state(game, e, "missing"));
    tick(game, 0.2);
    assert(is_transitioning(game, e) && approx_equal(x_of_root(game, e), 2, 0.01));
    tick(game, 0.2);
    assert(!is_transitioning(game, e) && approx_equal(x_of_root(game, e), 4, 0.0001));
} @test

additive_and_override_layers :: (t: *Test) {
    game := graph_game();

    defer destroy_game(game);
    lib := animation_library(game);

    skeleton := make_demo_humanoid();
    mask_skeleton := make_demo_humanoid();

    defer release_asset(*mask_skeleton);

    graph: Animation_Graph;

    add_state(*graph, "base", add_clip_motion(*graph, add_clip(lib, graph_const_clip(1, DEMO_HIPS))));

    // Additive: moves the hips by +5 x over the bind pose, weighted.
    additive_layer := add_layer(*graph, "add", .ADDITIVE, 0.5);

    add_state(*graph, "shift", add_clip_motion(*graph, add_clip(lib, graph_const_clip(5, DEMO_HIPS))), layer = additive_layer);

    // Override: sets the right arm to a constant offset, limited to that arm by a mask.
    override_clip: Animation_Clip;

    add_translation_channel(*override_clip, DEMO_R_ARM, .[0, 1], .[Vec3.{ 9, 0, 0 }, Vec3.{ 9, 0, 0 }]);
    add_translation_channel(*override_clip, DEMO_L_ARM, .[0, 1], .[Vec3.{ 9, 0, 0 }, Vec3.{ 9, 0, 0 }]);
    override_layer := add_layer(*graph, "arm", .OVERRIDE, 1, *mask_skeleton, "r_arm");

    add_state(*graph, "pose", add_clip_motion(*graph, add_clip(lib, override_clip)), layer = override_layer);

    handle := add_skeleton(lib, skeleton);
    e := spawn_with(*game.world, Transform.{}, Animator.{ skeleton = handle, graph = add_graph(lib, graph) });

    tick(game, 0.1);

    pose := current_pose(game, e);
    bind := get(*lib.assets.skeletons, handle).bind;

    // Base put hips at x = 1 (bind x is 0); the additive layer adds (5 - 0) * 0.5.
    assert(approx_equal(pose[DEMO_HIPS].position.x, 1 + 2.5, 0.0001));
    assert(pose[DEMO_R_ARM].position.x == 9);
    assert(pose[DEMO_L_ARM].position == bind[DEMO_L_ARM].position); // outside the mask

    // The weight can change at run time; zero turns the layer off.
    assert(set_layer_weight(game, e, additive_layer, 0));
    tick(game, 0.1);
    assert(approx_equal(current_pose(game, e)[DEMO_HIPS].position.x, 1, 0.0001));
} @test

root_motion_moves_the_entity :: (t: *Test) {
    game := graph_game();

    defer destroy_game(game);
    lib := animation_library(game);

    skeleton := add_skeleton(lib, make_demo_humanoid());
    walk := add_clip(lib, make_demo_walk_clip(duration = 1, stride = 1.2));
    graph := add_graph(lib, make_single_clip_graph(walk));

    moving := spawn_with(*game.world, Transform.{ position = Vec3.{ 0, 0, 0 } }, Animator.{ skeleton = skeleton, graph = graph, root_motion = true });
    still := spawn_with(*game.world, Transform.{}, Animator.{ skeleton = skeleton, graph = graph });
    turned := spawn_with(*game.world, Transform.{ rotation = quat_axis_angle(Vec3.{ 0, 1, 0 }, PI / 2) }, Animator.{ skeleton = skeleton, graph = graph, root_motion = true });

    for 1..5 tick(game, 0.1);

    assert(approx_equal(transform(game, moving).position.z, -0.6, 0.001));
    assert(transform(game, moving).position.x == 0);
    assert(transform(game, still).position == Vec3.{ 0, 0, 0 });

    // The motion left the pose: the root joint stays at its bind position.
    assert(current_pose(game, moving)[DEMO_ROOT].position == Vec3.{ 0, 0, 0 });
    assert(current_pose(game, still)[DEMO_ROOT].position.z != 0);

    // The delta is in the entity's frame: turned a quarter, -z becomes -x.
    assert(approx_equal(transform(game, turned).position.x, -0.6, 0.001));
    assert(approx_equal(transform(game, turned).position.z, 0, 0.001));

    // Across the loop point the motion keeps going (no jump back).
    for 1..10 tick(game, 0.1);

    assert(approx_equal(transform(game, moving).position.z, -1.8, 0.001));
} @test

root_motion_through_a_crossfade :: (t: *Test) {
    game := graph_game();

    defer destroy_game(game);
    lib := animation_library(game);

    skeleton := add_skeleton(lib, make_demo_humanoid());
    walk := add_clip(lib, make_demo_walk_clip(duration = 1, stride = 1));
    run := add_clip(lib, make_demo_walk_clip(duration = 1, stride = 3));

    graph: Animation_Graph;

    add_state(*graph, "walk", add_clip_motion(*graph, walk));
    add_state(*graph, "run", add_clip_motion(*graph, run));
    e := spawn_with(*game.world, Transform.{}, Animator.{ skeleton = skeleton, graph = add_graph(lib, graph), root_motion = true });

    tick(game, 0.1); // walk: 0.1
    play_state(game, e, "run", 1);
    for 1..5 tick(game, 0.1);

    // Walking covers 1 per second and running 3, mixed by the fade: the sum is between pure walk
    // (0.5) and pure run (1.5) added to the first 0.1.
    z := -transform(game, e).position.z;

    assert(z > 0.1 + 0.5 && z < 0.1 + 1.5);
} @test

parallel_update_equals_serial :: (t: *Test) {
    palettes: [3][..] Mat4;

    defer for *palettes array_free(it.*);

    for mode: 0..2 {
        game := graph_game(ifx mode == 0 then 0 else 3);

        defer destroy_game(game);
        lib := animation_library(game);
        lib.parallel = mode != 1;

        skeleton := add_skeleton(lib, make_demo_humanoid());
        walk := add_clip(lib, make_demo_walk_clip());
        idle := add_clip(lib, make_demo_idle_clip());

        graph: Animation_Graph;

        add_param(*graph, "speed", .FLOAT);
        tree := add_blend_1d(*graph, "speed");

        add_blend_child(*graph, tree, add_clip_motion(*graph, idle), 0);
        add_blend_child(*graph, tree, add_clip_motion(*graph, walk), 1);
        add_state(*graph, "move", tree);
        handle := add_graph(lib, graph);

        entities: [..] Entity;

        defer array_free(entities);

        for i: 0..39 {
            e := spawn_with(*game.world, Transform.{ position = Vec3.{ cast(float) i, 0, 0 } }, Animator.{ skeleton = skeleton, graph = handle, speed = 0.5 + cast(float) (i % 5) * 0.25, root_motion = i % 2 == 0 });
            array_add(*entities, e);
        }

        for frame: 1..20 {
            for entities set_float(game, it, "speed", cast(float) ((it_index + frame) % 7) / 6);
            tick(game, 1.0 / 30);
        }

        for e: entities {
            for skin_palette(game, e) array_add(*palettes[mode], it);
            p := transform(game, e).position;
            array_add(*palettes[mode], translation(Mat4, p));
        }

        if mode == 2 assert(game.jobs.stats.batches > game.jobs.stats.inline_jobs);
    }

    assert(palettes[0].count == 40 * 18);
    assert(palettes[0].count == palettes[1].count && palettes[0].count == palettes[2].count);

    for palettes[0] {
        assert(memcmp(*it, *palettes[1][it_index], size_of(Mat4)) == 0);
        assert(memcmp(*it, *palettes[2][it_index], size_of(Mat4)) == 0);
    }
} @test

steady_state_animation_does_not_allocate :: (t: *Test) {
    game := graph_game();

    defer destroy_game(game);
    push_allocator(as_allocator(*game.memory.heap));
    lib := animation_library(game);

    skeleton := add_skeleton(lib, make_demo_humanoid());
    walk := add_clip(lib, make_demo_walk_clip());
    idle := add_clip(lib, make_demo_idle_clip());

    graph: Animation_Graph;

    add_param(*graph, "speed", .FLOAT);
    idle_state := add_state(*graph, "idle", add_clip_motion(*graph, idle));
    walk_state := add_state(*graph, "walk", add_clip_motion(*graph, walk));
    go := add_transition(*graph, idle_state, walk_state, duration = 0.3);

    add_condition(*graph, go, "speed", .GREATER, 0.5);
    back := add_transition(*graph, walk_state, idle_state, duration = 0.3);

    add_condition(*graph, back, "speed", .LESS, 0.5);
    handle := add_graph(lib, graph);

    entities: [..] Entity;

    defer array_free(entities);

    for 0..19 {
        e := spawn_with(*game.world, Transform.{}, Animator.{ skeleton = skeleton, graph = handle, root_motion = true });
        array_add(*entities, e);
        add_two_bone_ik(game, e, "l_arm", "l_forearm", "l_hand");
    }

    // Warm up, then flip states every few frames: transitions and IK must not allocate either.
    for 1..5 tick(game, 1.0 / 60);

    allocations := 0;

    for frame: 1..60 {
        for entities {
            set_float(game, it, "speed", ifx (frame / 10) % 2 == 0 then 0.0 else 1.0);
            set_ik_target(game, it, 0, Vec3.{ 0.3, 1.2, -0.2 });
        }

        tick(game, 1.0 / 60);
        allocations += last_frame(*game.profiler).counters[Counter.ALLOCATIONS];
    }

    assert(allocations == 0);
    frame := last_frame(*game.profiler);

    assert(frame.counters[Counter.ANIMATION_BONES] == 20 * 17);
    assert(lib.stats.instances_updated == 20 && lib.stats.ik_solves == 20);
    assert(lib.stats.palette_matrices == 20 * 17);
} @test

blend_tree_time_is_synchronized :: (t: *Test) {
    game := graph_game();

    defer destroy_game(game);
    lib := animation_library(game);

    // A 1 second clip and a 3 second clip, both ramping joint 0 from x = 0 to 10 over their length.
    ramp :: (duration: float) -> Animation_Clip {
        clip: Animation_Clip;
        add_translation_channel(*clip, 0, .[0, duration], .[Vec3.{ 0, 0, 0 }, Vec3.{ 10, 0, 0 }]);
        return clip;
    }

    graph: Animation_Graph;

    add_param(*graph, "mix", .FLOAT, 0.5);
    tree := add_blend_1d(*graph, "mix");

    add_blend_child(*graph, tree, add_clip_motion(*graph, add_clip(lib, ramp(1))), 0);
    add_blend_child(*graph, tree, add_clip_motion(*graph, add_clip(lib, ramp(3))), 1);
    add_state(*graph, "ramp", tree, looping = false);
    e := graph_arm(game, graph);

    // The blend lasts 2 seconds (the average): half way through, both ramps are half way.
    tick(game, 1);
    assert(approx_equal(x_of_root(game, e), 5, 0.001));
    tick(game, 1);
    assert(approx_equal(x_of_root(game, e), 10, 0.001));
} @test

compressed_clips_play_like_the_original :: (t: *Test) {
    game := graph_game();

    defer destroy_game(game);
    lib := animation_library(game);

    skeleton := add_skeleton(lib, make_demo_humanoid());
    original := make_demo_walk_clip();
    packed, report := compress_clip(*original);

    assert(report.bytes_after < report.bytes_before);

    plain := spawn_with(*game.world, Transform.{}, Animator.{ skeleton = skeleton, graph = add_graph(lib, make_single_clip_graph(add_clip(lib, original))), root_motion = true });
    small := spawn_with(*game.world, Transform.{}, Animator.{ skeleton = skeleton, graph = add_graph(lib, make_single_clip_graph(add_clip(lib, packed))), root_motion = true });

    for 1..17 tick(game, 0.07);

    a := skin_palette(game, plain);
    b := skin_palette(game, small);

    for 0..a.count - 1 {
        for k: 0..15 assert(abs(a[it].e[k] - b[it].e[k]) < 0.01);
    }

    assert(approx_equal(transform(game, plain).position, transform(game, small).position, 0.01));
} @test
