#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import,dir "../modules/Physics";

// Golden hash of `build_scene` after `GOLDEN_STEPS` fixed steps, computed natively. Running the tests with
// `-- -interp` checks that the interpreter produces the same bits.
GOLDEN_STEPS :: 240;
GOLDEN_HASH: u64 : 0x4979990aa2be9ca3;

// A pile of every kind of body, plus a pendulum chain: enough to touch the whole pipeline.
build_scene :: (world: *Physics_World) {
    ground := create_shape_box(world, .{ 20, 0.5, 20 });

    add_body(world, .{ shape = ground, kind = .STATIC, position = .{ 0, -0.5, 0 } });

    box := create_shape_box(world, .{ 0.5, 0.5, 0.5 });
    ball := create_shape_sphere(world, 0.4);
    capsule := create_shape_capsule(world, 0.3, 0.5);
    hull := create_shape_hull(world, Vec3.[.{ -0.5, -0.5, -0.5 }, .{ 0.5, -0.5, -0.5 }, .{ 0, -0.5, 0.6 },
                                              .{ 0, 0.6, 0 }]);
    compound := create_shape_compound(world, Compound_Desc.[
        .{ shape = box, position = .{ -0.5, 0, 0 }, rotation = .{ 0, 0, 0, 1 } },
        .{ shape = ball, position = .{ 0.6, 0, 0 }, rotation = .{ 0, 0, 0, 1 } },
    ]);

    shapes := Shape_Id.[box, ball, capsule, hull, compound];
    seed: u32 = 12345;

    for i: 0..39 {
        seed = seed * 1664525 + 1013904223;
        x := (cast(float) ((seed >> 8) & 255) / 255 - 0.5) * 3;

        seed = seed * 1664525 + 1013904223;
        z := (cast(float) ((seed >> 8) & 255) / 255 - 0.5) * 3;

        add_body(world, .{ shape = shapes[i % 5], position = .{ x, 1 + i * 0.9, z }, friction = 0.6,
                           restitution = ifx i % 7 == 0 then 0.3 else 0.0 });
    }

    // Two separated stacks, so there is more than one island for the parallel path.
    for s: 0..2 for i : 0..3 {
        add_body(world, .{ shape = box, position = .{ 8 + s * 4.0, 0.5 + i * 1.0, 8 } });
    }

    // A pendulum chain.
    prev := add_body(world, .{ shape = ball, kind = .STATIC, position = .{ -8, 6, -8 } });

    for i: 0..3 {
        b := add_body(world, .{ shape = box, position = .{ -8 + 0.6 + i * 1.2, 6, -8 } });
        add_joint(world, joint_ball(prev, b, .{ -8 + i * 1.2, 6, -8 }));
        prev = b;
    }
}

// Steps a freshly built scene and records the hash after every step.
record_hashes :: (steps: int, parallel_for: type_of(Physics_Settings.parallel_for) = null) -> [..] u64 {
    world := create_world(.{ parallel_for = parallel_for });

    defer close(world);
    build_scene(world);

    hashes: [..] u64;

    for 1..steps {
        step(world, world.settings.fixed_dt);
        array_add(*hashes, state_hash(world));
    }

    return hashes;
}

physics_two_worlds_produce_the_same_hash_every_step :: (t: *Test) {
    a := record_hashes(200);
    b := record_hashes(200);

    defer {
        array_free(a);
        array_free(b);
    }

    for 0..a.count - 1 expect(a[it] == b[it], tprint("hashes differ at step %", it));

    expect(a[0] != a[a.count - 1]);
} @test

// A `parallel_for` that runs its work backwards: if islands touch only their own data, the result is
// identical to the serial order.
reverse_for :: (count: int, data: *void, work: (index: int, data: *void)) {
    i := count - 1;
    while i >= 0 {
        work(i, data);
        i -= 1;
    }
}

physics_parallel_island_solve_matches_serial :: (t: *Test) {
    serial := record_hashes(150);
    backwards := record_hashes(150, reverse_for);

    defer {
        array_free(serial);
        array_free(backwards);
    }

    for 0..serial.count - 1 expect(serial[it] == backwards[it], tprint("hashes differ at step %", it));
} @test

physics_save_and_load_state_rolls_back_exactly :: (t: *Test) {
    world := create_world();

    defer close(world);
    build_scene(world);

    for 1..60 step(world, world.settings.fixed_dt);

    saved: [..] u8;

    defer array_free(saved);
    save_state(world, *saved);
    hash_at_save := state_hash(world);

    first: [..] u64;

    defer array_free(first);

    for 1..100 {
        step(world, world.settings.fixed_dt);
        array_add(*first, state_hash(world));
    }

    // Disturb the world, then roll back.
    apply_impulse(world, body_at(world, 5), .{ 3, 20, 0 });
    for 1..20 step(world, world.settings.fixed_dt);

    expect(load_state(world, saved));
    expect(state_hash(world) == hash_at_save, "the hash after loading differs from the saved one");

    for 0..99 {
        step(world, world.settings.fixed_dt);
        expect(state_hash(world) == first[it], tprint("replay differs at step %", it));
    }

    // A fresh world can load the same bytes if it was built the same way.
    other := create_world();

    defer close(other);
    build_scene(other);
    expect(load_state(other, saved));
    expect(state_hash(other) == hash_at_save);
} @test

physics_golden_hash_matches_native_and_interpreter :: (t: *Test) {
    world := create_world();

    defer close(world);
    build_scene(world);

    for 1..GOLDEN_STEPS step(world, world.settings.fixed_dt);

    hash := state_hash(world);

    expect(hash == GOLDEN_HASH, tprint("golden hash is now 0x%", FormatInt.{ value = hash, base = 16 }));
} @test

physics_sleeping_islands_sleep_and_wake_on_touch :: (t: *Test) {
    world := create_world();

    defer close(world);

    floor := add_body(world, .{ shape = create_shape_box(world, .{ 10, 0.5, 10 }), kind = .STATIC, position = .{ 0, -0.5, 0 } });
    box := create_shape_box(world, .{ 0.5, 0.5, 0.5 });
    resting := add_body(world, .{ shape = box, position = .{ 0, 0.5, 0 } });

    for 1..180 step(world, world.settings.fixed_dt);

    expect(is_asleep(world, resting), "a resting box did not fall asleep");
    expect_equal(world.stats.bodies_awake, 0);

    // A sleeping world does almost no work.
    step(world, world.settings.fixed_dt);
    expect_equal(world.stats.contacts, 0);

    // Something falls on it: both wake.
    dropped := add_body(world, .{ shape = box, position = .{ 0.1, 4, 0 } });
    woke := false;

    for 1..120 {
        step(world, world.settings.fixed_dt);
        if !is_asleep(world, resting) woke = true;
    }

    expect(woke, "the sleeping box was not woken by the falling one");
    _ = floor;
    _ = dropped;
} @test

physics_contact_and_trigger_events :: (t: *Test) {
    world := create_world();

    defer close(world);

    add_body(world, .{ shape = create_shape_box(world, .{ 10, 0.5, 10 }), kind = .STATIC, position = .{ 0, -0.5, 0 } });
    ball := add_body(world, .{ shape = create_shape_sphere(world, 0.5), position = .{ 0, 3, 0 } });
    zone := add_body(world, .{ shape = create_shape_box(world, .{ 2, 0.2, 2 }), kind = .STATIC, position = .{ 0, 1.5, 0 },
                               sensor = true });

    begins, enters, exits: int;
    stayed := 0;

    for 1..240 {
        step(world, world.settings.fixed_dt);

        for e: get_events(world) {
            if e.kind == {
                case .BEGIN; begins += 1;
                case .STAY; stayed += 1;
                case .END;
                case .TRIGGER_ENTER;
                    enters += 1;
                    expect(e.a == zone || e.b == zone);
                case .TRIGGER_EXIT; exits += 1;
            }
        }
    }

    expect(begins >= 1, "no BEGIN event for the ball landing");
    expect_equal(enters, 1);
    expect_equal(exits, 1);

    // The sensor did not push the ball: it reached the floor.
    expect(get_position(world, ball).y < 0.7);
    _ = stayed;
} @test

physics_compound_body_has_summed_mass_and_collides_with_each_part :: (t: *Test) {
    world := create_world();

    defer close(world);

    box := create_shape_box(world, .{ 0.5, 0.5, 0.5 });
    ball := create_shape_sphere(world, 0.5);
    compound := create_shape_compound(world, Compound_Desc.[
        .{ shape = box, position = .{ -1, 0, 0 }, rotation = .{ 0, 0, 0, 1 } },
        .{ shape = ball, position = .{ 1, 0, 0 }, rotation = .{ 0, 0, 0, 1 } },
    ]);

    single := add_body(world, .{ shape = box, position = .{ 0, 10, 0 } });
    both := add_body(world, .{ shape = compound, position = .{ 0, 20, 0 } });

    expect(get_mass(world, both) > get_mass(world, single) * 1.4);

    // Rays hit both parts.
    hit := raycast(world, .{ origin = .{ -5, 20, 0 }, direction = .{ 1, 0, 0 } }, 10);

    expect(hit.hit);
    expect_near(hit.distance, 3.5, 0.01);
    hit = raycast(world, .{ origin = .{ 5, 20, 0 }, direction = .{ -1, 0, 0 } }, 10);
    expect(hit.hit);
    expect_near(hit.distance, 3.5, 0.01);
} @test

physics_debug_draw_emits_lines :: (t: *Test) {
    world := create_world();

    defer close(world);
    build_scene(world);
    for 1..30 step(world, world.settings.fixed_dt);

    lines: [..] Physics_Line;

    defer array_free(lines);
    debug_draw(world, *lines, .SHAPES | .CONTACTS | .JOINTS | .AABBS);
    expect(lines.count > 100, tprint("only % lines", lines.count));

    for lines {
        expect(it.a.x == it.a.x && it.b.x == it.b.x && it.color.a == it.color.a, "a debug line has a NaN");
    }
} @test

physics_sleeping_bodies_wake_when_their_support_goes :: (t: *Test) {
    world := create_world();

    defer close(world);

    floor := add_body(world, .{ shape = create_shape_box(world, .{ 10, 0.5, 10 }), kind = .STATIC, position = .{ 0, -0.5, 0 } });
    box := create_shape_box(world, .{ 0.5, 0.5, 0.5 });
    lower := add_body(world, .{ shape = box, position = .{ 0, 0.5, 0 } });
    upper := add_body(world, .{ shape = box, position = .{ 0, 1.5, 0 } });

    for 1..300 step(world, world.settings.fixed_dt);

    expect(is_asleep(world, lower) && is_asleep(world, upper), "the stack did not fall asleep");

    remove_body(world, floor);
    for 1..60 step(world, world.settings.fixed_dt);

    expect(get_position(world, lower).y < -2, tprint("the lower box floats at y = %", get_position(world, lower).y));
    expect(get_position(world, upper).y < -1, tprint("the upper box floats at y = %", get_position(world, upper).y));
} @test

// A sensor holds nothing up, so removing it leaves what is inside asleep.
physics_removing_a_sensor_wakes_nothing :: (t: *Test) {
    world := create_world();

    defer close(world);

    box := create_shape_box(world, .{ 0.5, 0.5, 0.5 });

    add_body(world, .{ shape = create_shape_box(world, .{ 10, 0.5, 10 }), kind = .STATIC, position = .{ 0, -0.5, 0 } });
    zone := add_body(world, .{ shape = box, kind = .STATIC, position = .{ 0, 0.5, 0 }, sensor = true });
    resting := add_body(world, .{ shape = box, position = .{ 0, 0.5, 0 } });

    for 1..300 step(world, world.settings.fixed_dt);

    expect(is_asleep(world, resting));

    remove_body(world, zone);
    step(world, world.settings.fixed_dt);
    expect(is_asleep(world, resting));
} @test
