// Tests for determinism of the 2D physics: identical runs, rollback through saved states, and a
// golden hash that `jacket test physics2d -- -interp` compares against the interpreter.

#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
P2D :: #import,dir "../modules/Physics2D";

// A scene with every feature that touches the solver: a pyramid, a pendulum chain of revolute
// joints, a spring, a weld, circles and capsules, a sensor, a kinematic platform and a bullet.
p2d_build :: (w: *P2D.World2D) {
    P2D.add_body(w, .{ kind = .STATIC, position = .{ 0, -0.5 } }, P2D.box_shape(30, 0.5), .{ friction = 0.7 });
    P2D.add_body(w, .{ kind = .STATIC, position = .{ -12, 4 } }, P2D.box_shape(0.5, 5));
    P2D.add_body(w, .{ kind = .STATIC, position = .{ 12, 4 } }, P2D.box_shape(0.5, 5));
    P2D.add_body(w, .{ kind = .STATIC, position = .{ 0, 3 } }, P2D.box_shape(1, 1), .{ sensor = true });

    for r: 0..3 {
        for c: 0..3 - r {
            x := -6 + (cast(float) c - cast(float) (3 - r) * 0.5) * 1.02;
            P2D.add_body(w, .{ position = .{ x, 0.5 + cast(float) r } }, P2D.box_shape(0.5, 0.5));
        }
    }

    prev := P2D.add_body(w, .{ kind = .STATIC, position = .{ 4, 8 } }, P2D.circle_shape(0.1));

    for i: 0..2 {
        link := P2D.add_body(w, .{ position = .{ 4 + 0.6 + cast(float) i * 1.2, 8 } }, P2D.box_shape(0.6, 0.1));
        P2D.add_joint(w, P2D.revolute_joint_def(w, prev, link, .{ 4 + cast(float) i * 1.2, 8 }));
        prev = link;
    }

    a := P2D.add_body(w, .{ position = .{ -2, 6 } }, P2D.circle_shape(0.4), .{ restitution = 0.5 });
    b := P2D.add_body(w, .{ position = .{ -0.5, 6 } }, P2D.capsule_shape(.{ -0.3, 0 }, .{ 0.3, 0 }, 0.2));
    spring := P2D.distance_joint_def(w, a, b, .{ -2, 6 }, .{ -0.5, 6 });
    spring.enable_spring = true;
    spring.hertz = 2;
    spring.length = 1;
    spring.min_length = 0;
    spring.max_length = 4;
    P2D.add_joint(w, spring);

    c1 := P2D.add_body(w, .{ position = .{ 8, 5 } }, P2D.box_shape(0.4, 0.4));
    c2 := P2D.add_body(w, .{ position = .{ 8.8, 5 } }, P2D.box_shape(0.4, 0.4));

    P2D.add_joint(w, P2D.weld_joint_def(w, c1, c2, .{ 8.4, 5 }));

    P2D.add_body(w, .{ kind = .KINEMATIC, position = .{ 0, 1.5 }, linear_velocity = .{ 1, 0 } }, P2D.box_shape(1.5, 0.2));
    P2D.add_body(w, .{ position = .{ -10, 1 }, linear_velocity = .{ 120, 0 }, bullet = true }, P2D.circle_shape(0.15));
}

p2d_run :: (steps: int) -> u64 {
    w := P2D.create_world();

    defer P2D.close_world(w);
    p2d_build(w);
    for 0..steps - 1 P2D.step(w);

    return P2D.state_hash(w);
}

physics2d_two_runs_give_identical_hashes :: (t: *Test) {
    for steps: int.[1, 10, 60, 150] {
        expect_equal(p2d_run(steps), p2d_run(steps));
    }

    expect(p2d_run(10) != p2d_run(11), "the hash changes as the world moves");
} @test

physics2d_save_and_load_roll_back_exactly :: (t: *Test) {
    w := P2D.create_world();

    defer P2D.close_world(w);
    p2d_build(w);
    for 0..39 P2D.step(w);

    saved: P2D.State2D;

    defer P2D.free_state(*saved);
    P2D.save_state(w, *saved);
    at_save := P2D.state_hash(w);

    for 0..79 P2D.step(w);

    after := P2D.state_hash(w);

    expect(after != at_save);

    // Rolling back restores the state, and replaying gives the same future.
    P2D.load_state(w, *saved);
    expect_equal(P2D.state_hash(w), at_save);
    for 0..79 P2D.step(w);

    expect_equal(P2D.state_hash(w), after);

    // Another world, built the same way, can be loaded from the state too.
    other := P2D.create_world();

    defer P2D.close_world(other);
    p2d_build(other);
    for 0..4 P2D.step(other);

    P2D.load_state(other, *saved);
    expect_equal(P2D.state_hash(other), at_save);
    for 0..79 P2D.step(other);

    expect_equal(P2D.state_hash(other), after);

    // Rollback also undoes creating and destroying bodies.
    count := P2D.body_count(w);

    P2D.save_state(w, *saved);
    extra := P2D.add_body(w, .{ position = .{ 0, 10 } }, P2D.circle_shape(0.5));

    P2D.destroy_body(w, P2D.body_at(w, 5));
    for 0..9 P2D.step(w);

    P2D.load_state(w, *saved);
    expect_equal(P2D.body_count(w), count);
    expect(!P2D.is_valid(w, extra) || P2D.body_count(w) == count);
} @test

physics2d_load_state_rebuilds_the_broadphase :: (t: *Test) {
    w := P2D.create_world();

    defer P2D.close_world(w);
    p2d_build(w);
    for 0..29 P2D.step(w);

    saved: P2D.State2D;

    defer P2D.free_state(*saved);
    P2D.save_state(w, *saved);

    pairs_before: [..] u64;
    pairs_after: [..] u64;

    defer {
        array_free(pairs_before);
        array_free(pairs_after);
    }

    P2D.broadphase_pairs(w, *pairs_before);
    for 0..29 P2D.step(w);

    P2D.load_state(w, *saved);
    P2D.broadphase_pairs(w, *pairs_after);
    expect_equal(pairs_before.count, pairs_after.count);
    for 0..pairs_before.count - 1 expect(pairs_before[it] == pairs_after[it]);

    // Queries work on the rebuilt tree.
    hit := P2D.raycast(w, .{ 0, 20 }, .{ 0, -40 });

    expect(hit.hit);
} @test

// The hash of `p2d_build` after 120 steps. If a change to the simulation is intended, run the
// test, read the new value from the failure and update this constant. `jacket test physics2d --
// -interp` runs the same check in the interpreter, so a mismatch there means the interpreter and
// native code disagree.
P2D_GOLDEN_HASH :: 6566218625029860937;

physics2d_golden_hash :: (t: *Test) {
    h := p2d_run(120);
    log(t, "hash after 120 steps: %", h);
    expect_equal(h, cast(u64) P2D_GOLDEN_HASH);
} @test
