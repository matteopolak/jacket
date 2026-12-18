#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Physics";

// A flat floor whose top is at y = 0.
ground :: (world: *Physics_World) {
    add_body(world, .{ shape = create_shape_box(world, .{ 50, 0.5, 50 }), kind = .STATIC, position = .{ 0, -0.5, 0 } });
}

// Moves the character `steps` times with a constant velocity, gravity included.
walk :: (world: *Physics_World, c: *Character, velocity: Vec3, steps: int) {
    v := velocity;

    for 1..steps {
        v.y = velocity.y - 9.81 * (1.0 / 60) * 4;
        step(world, 1.0 / 60);
        move_character(world, c, .{ velocity.x, -4, velocity.z }, 1.0 / 60);
    }
}

physics_character_lands_on_the_ground :: (t: *Test) {
    world := create_world();

    defer close(world);
    ground(world);

    hero := create_character(world, .{ 0, 3, 0 }, 0.3, 1.8);

    expect(!hero.on_ground);

    for 1..120 move_character(world, *hero, .{ 0, -5, 0 }, 1.0 / 60);

    expect(hero.on_ground);
    expect(approx_equal(hero.ground_normal, .{ 0, 1, 0 }, 0.01));
    // Standing: the center is half the height above the floor, plus a skin of air.
    expect_near(hero.position.y, 0.9, 0.03);

    // And stays there.
    before := hero.position;

    for 1..60 move_character(world, *hero, .{ 0, -5, 0 }, 1.0 / 60);

    expect(hero.on_ground);
    expect(approx_equal(hero.position, before, 0.002));
} @test

physics_character_walks_up_a_small_step :: (t: *Test) {
    world := create_world();

    defer close(world);
    ground(world);

    // A ledge 0.2 high starting at x = 2.
    add_body(world, .{ shape = create_shape_box(world, .{ 5, 0.1, 5 }), kind = .STATIC, position = .{ 7, 0.1, 0 } });

    hero := create_character(world, .{ 0, 0.92, 0 }, 0.3, 1.8);
    for 1..30 move_character(world, *hero, .{ 0, -4, 0 }, 1.0 / 60);

    expect(hero.on_ground);
    start_y := hero.position.y;

    for 1..180 move_character(world, *hero, .{ 2, -4, 0 }, 1.0 / 60);

    expect(hero.position.x > 3.5, tprint("only got to x = %", hero.position.x));
    expect_near(hero.position.y - start_y, 0.2, 0.03);
    expect(hero.on_ground);
} @test

physics_character_is_stopped_by_a_tall_wall_and_a_steep_slope :: (t: *Test) {
    world := create_world();

    defer close(world);
    ground(world);

    // A wall 1 m tall at x = 3.
    add_body(world, .{ shape = create_shape_box(world, .{ 0.25, 0.5, 5 }), kind = .STATIC, position = .{ 3, 0.5, 0 } });

    hero := create_character(world, .{ 0, 0.92, 0 }, 0.3, 1.8);
    for 1..240 move_character(world, *hero, .{ 2, -4, 0 }, 1.0 / 60);

    expect(hero.position.x < 2.5, tprint("walked into the wall: x = %", hero.position.x));
    expect(hero.position.y < 1.0);

    // A 60-degree ramp (steeper than the 0.8 rad limit) starting at x = -3 and rising towards -x.
    world2 := create_world();

    defer close(world2);
    ground(world2);
    ramp := create_shape_box(world2, .{ 3, 0.1, 5 });

    add_body(world2, .{ shape = ramp, kind = .STATIC, position = .{ -6, 2.5, 0 }, rotation = quat_axis_angle(.{ 0, 0, 1 }, -PI / 3) });

    hero2 := create_character(world2, .{ 0, 0.92, 0 }, 0.3, 1.8);
    for 1..30 move_character(world2, *hero2, .{ 0, -4, 0 }, 1.0 / 60);
    for 1..240 move_character(world2, *hero2, .{ -2, -4, 0 }, 1.0 / 60);

    expect(hero2.position.y < 1.2, tprint("climbed the steep slope to y = %", hero2.position.y));

    // The same ramp at 25 degrees is walkable.
    world3 := create_world();

    defer close(world3);
    ground(world3);
    add_body(world3, .{ shape = create_shape_box(world3, .{ 6, 0.1, 5 }), kind = .STATIC, position = .{ -6, 0.9, 0 }, rotation = quat_axis_angle(.{ 0, 0, 1 }, -0.45) });
    hero3 := create_character(world3, .{ 0, 0.92, 0 }, 0.3, 1.8);
    for 1..30 move_character(world3, *hero3, .{ 0, -4, 0 }, 1.0 / 60);
    for 1..240 move_character(world3, *hero3, .{ -2, -4, 0 }, 1.0 / 60);

    expect(hero3.position.y > 1.3, tprint("did not climb the gentle slope: y = %", hero3.position.y));
    expect(hero3.on_ground);
} @test

physics_character_rides_a_kinematic_platform_and_pushes_boxes :: (t: *Test) {
    world := create_world();

    defer close(world);
    ground(world);

    platform := add_body(world, .{ shape = create_shape_box(world, .{ 2, 0.2, 2 }), kind = .KINEMATIC, position = .{ 10, 0.2, 0 },
        linear_velocity = .{ 1, 0, 0 } });
    hero := create_character(world, .{ 10, 0.62, 0 }, 0.3, 1.8);
    hero.position.y = 0.4 + 0.9 + 0.01;

    for 1..30 {
        step(world, 1.0 / 60);
        move_character(world, *hero, .{ 0, -4, 0 }, 1.0 / 60);
    }

    expect(hero.on_ground && hero.ground_body == platform);
    x0 := hero.position.x;

    for 1..60 {
        step(world, 1.0 / 60);
        move_character(world, *hero, .{ 0, -4, 0 }, 1.0 / 60);
    }

    expect(hero.position.x - x0 > 0.8, tprint("rode only % m", hero.position.x - x0));

    // Pushing a box.
    crate := add_body(world, .{ shape = create_shape_box(world, .{ 0.3, 0.3, 0.3 }), position = .{ -4, 0.3, 0 }, density = 0.2 });
    walker := create_character(world, .{ -6, 0.92, 0 }, 0.3, 1.8);

    for 1..120 {
        step(world, 1.0 / 60);
        move_character(world, *walker, .{ 2, -4, 0 }, 1.0 / 60);
    }

    expect(get_position(world, crate).x > -3.5, tprint("crate at x = %", get_position(world, crate).x));
} @test
