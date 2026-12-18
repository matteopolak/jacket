#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Physics";

// A world with a wide static floor whose top is at y = 0.
floor_world :: (settings := Physics_Settings.{}) -> *Physics_World {
    world := create_world(settings);
    floor_shape := create_shape_box(world, .{ 50, 0.5, 50 });
    add_body(world, .{ shape = floor_shape, kind = .STATIC, position = .{ 0, -0.5, 0 }, friction = 0.6 });
    return world;
}

physics_stack_of_ten_boxes_stands :: (t: *Test) {
    world := floor_world();

    defer close(world);

    box := create_shape_box(world, .{ 0.5, 0.5, 0.5 });
    ids: [..] Body_Id;

    defer array_free(ids);

    for i: 0..9 array_add(*ids, add_body(world, .{ shape = box, position = .{ 0, 0.5 + i * 1.0, 0 }, friction = 0.6 }));

    top := ids[9];
    start := get_position(world, top);

    for 1..600 step(world, 1.0 / 60);

    drift := get_position(world, top) - start;

    expect(abs(drift.x) < 0.05 && abs(drift.z) < 0.05, tprint("lateral drift % too large", drift));
    expect(abs(drift.y) < 0.1, tprint("settled % from its start", drift.y));

    // Every box is still above the one below it.
    for i: 1..9 expect(get_position(world, ids[i]).y > get_position(world, ids[i - 1]).y + 0.8);

    for 1..300 step(world, 1.0 / 60);

    asleep := 0;
    for id: ids if is_asleep(world, id) asleep += 1;

    expect(asleep == 10, tprint("% of 10 boxes asleep", asleep));
    expect_equal(world.stats.bodies_awake, 0);
} @test

physics_stack_has_no_allocations_when_steady :: (t: *Test) {
    settings := Physics_Settings.{ sleeping_enabled = false };
    world := floor_world(settings);

    defer close(world);

    box := create_shape_box(world, .{ 0.5, 0.5, 0.5 });
    for i: 0..5 add_body(world, .{ shape = box, position = .{ 0, 0.5 + i * 1.0, 0 } });

    for 1..30 step(world, 1.0 / 60);

    for 1..120 {
        step(world, 1.0 / 60);
        expect_equal(world.stats.allocations_this_step, 0);
    }

    expect(world.stats.contacts > 0);
    expect(world.stats.pairs_overlapping > 0);
} @test

physics_ball_without_bounce_loses_energy :: (t: *Test) {
    world := floor_world();

    defer close(world);

    ball := add_body(world, .{ shape = create_shape_sphere(world, 0.5), position = .{ 0, 4, 0 }, restitution = 0,
        linear_damping = 0, angular_damping = 0 });
    mass := get_mass(world, ball);

    energy :: (world: *Physics_World, id: Body_Id, mass: float) -> float {
        v := get_linear_velocity(world, id);
        return 0.5 * mass * dot(v, v) + mass * 9.81 * get_position(world, id).y;
    }

    e0 := energy(world, ball, mass);
    worst := 0.0;

    for 1..400 {
        step(world, 1.0 / 60);
        worst = max(worst, energy(world, ball, mass) - e0);
    }

    expect(worst < 0.02 * e0, tprint("energy rose by %", worst));
    expect(abs(get_position(world, ball).y - 0.5) < 0.02);
    expect(energy(world, ball, mass) < 0.3 * e0);
} @test

physics_bouncing_ball_never_gains_energy :: (t: *Test) {
    world := floor_world();

    defer close(world);

    ball := add_body(world, .{ shape = create_shape_sphere(world, 0.25), position = .{ 0, 3, 0 }, restitution = 0.8,
        linear_damping = 0, angular_damping = 0 });
    mass := get_mass(world, ball);

    e0 := 0.5 * 0 + mass * 9.81 * 3.0;
    worst := 0.0;
    bounces := 0;

    for 1..900 {
        step(world, 1.0 / 60);
        v := get_linear_velocity(world, ball);
        e := 0.5 * mass * dot(v, v) + mass * 9.81 * get_position(world, ball).y;

        worst = max(worst, e - e0);
        for ev: get_events(world) if ev.kind == .BEGIN bounces += 1;
    }

    expect(worst < 0.05 * e0, tprint("energy rose by % of %", worst, e0));
    expect(bounces >= 3, tprint("only % bounces", bounces));
} @test

physics_closed_box_of_spheres_never_gains_energy :: (t: *Test) {
    settings := Physics_Settings.{ gravity = .{ 0, 0, 0 }, sleeping_enabled = false };
    world := create_world(settings);

    defer close(world);

    // Six walls of a 4-meter room.
    wall := create_shape_box(world, .{ 2.5, 0.5, 2.5 });
    q90 := quat_axis_angle(.{ 0, 0, 1 }, PI / 2);
    q90x := quat_axis_angle(.{ 1, 0, 0 }, PI / 2);

    add_body(world, .{ shape = wall, kind = .STATIC, position = .{ 0, -2.5, 0 }, restitution = 1 });
    add_body(world, .{ shape = wall, kind = .STATIC, position = .{ 0, 2.5, 0 }, restitution = 1 });
    add_body(world, .{ shape = wall, kind = .STATIC, position = .{ -2.5, 0, 0 }, rotation = q90, restitution = 1 });
    add_body(world, .{ shape = wall, kind = .STATIC, position = .{ 2.5, 0, 0 }, rotation = q90, restitution = 1 });
    add_body(world, .{ shape = wall, kind = .STATIC, position = .{ 0, 0, -2.5 }, rotation = q90x, restitution = 1 });
    add_body(world, .{ shape = wall, kind = .STATIC, position = .{ 0, 0, 2.5 }, rotation = q90x, restitution = 1 });

    ball := create_shape_sphere(world, 0.3);
    rng := Prng.{ state = 99 };
    spheres: [..] Body_Id;

    defer array_free(spheres);

    for 0..11 {
        p := Vec3.{ next_range(*rng, -1.5, 1.5), next_range(*rng, -1.5, 1.5), next_range(*rng, -1.5, 1.5) };
        v := Vec3.{ next_range(*rng, -3, 3), next_range(*rng, -3, 3), next_range(*rng, -3, 3) };
        array_add(*spheres, add_body(world, .{ shape = ball, position = p, linear_velocity = v, restitution = 1,
            friction = 0, linear_damping = 0, angular_damping = 0 }));
    }

    kinetic :: (world: *Physics_World, ids: [] Body_Id) -> float {
        e := 0.0;

        for id: ids {
            v := get_linear_velocity(world, id);
            e += 0.5 * get_mass(world, id) * dot(v, v);
        }

        return e;
    }

    e0 := kinetic(world, spheres);
    worst := 0.0;

    for 1..600 {
        step(world, 1.0 / 60);
        worst = max(worst, kinetic(world, spheres) - e0);
    }

    expect(worst < 0.1 * e0, tprint("kinetic energy rose by % over %", worst, e0));

    // Nothing escaped the room.
    for id: spheres {
        p := get_position(world, id);
        expect(abs(p.x) < 2.6 && abs(p.y) < 2.6 && abs(p.z) < 2.6, tprint("escaped to %", p));
    }
} @test
