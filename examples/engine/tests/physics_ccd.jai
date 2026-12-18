#import "Basic";
#import "Extensions/Testing";
#import,dir "../modules/Physics";

// Fires a small fast ball at a thin wall at x = 5 and returns the ball's final x, and how many
// sweeps the solver made.
shoot_at_wall :: (ccd: bool, restitution: float) -> float, s32 {
    world := create_world(.{ gravity = .{ 0, 0, 0 } });

    defer close(world);

    wall := create_shape_box(world, .{ 0.05, 5, 5 });

    add_body(world, .{ shape = wall, kind = .STATIC, position = .{ 5, 0, 0 }, restitution = restitution });

    ball := add_body(world, .{ shape = create_shape_sphere(world, 0.05), position = .{ 0.3, 0, 0 }, linear_velocity = .{ 300, 0, 0 },
        ccd = ccd, restitution = restitution, linear_damping = 0 });

    sweeps: s32;

    for 1..30 {
        step(world, 1.0 / 60);
        sweeps += world.stats.ccd_sweeps;
    }

    return get_position(world, ball).x, sweeps;
}

physics_bullet_does_not_tunnel_with_ccd :: (t: *Test) {
    x, sweeps := shoot_at_wall(true, 0);
    expect(x < 5.0, tprint("ball ended at x = %", x));
    expect(sweeps > 0);
} @test

physics_bullet_tunnels_without_ccd :: (t: *Test) {
    // The same shot with continuous collision off passes through, so the test above means something.
    x, sweeps := shoot_at_wall(false, 0);
    expect(x > 5.2, tprint("ball ended at x = %", x));
    expect_equal(sweeps, 0);
} @test

physics_bullet_bounces_off_the_wall_with_ccd :: (t: *Test) {
    x, _ := shoot_at_wall(true, 1);
    expect(x < 5.0, tprint("ball ended at x = %", x));
} @test

physics_global_ccd_switch_turns_sweeps_off :: (t: *Test) {
    world := create_world(.{ gravity = .{ 0, 0, 0 }, ccd_enabled = false });

    defer close(world);
    add_body(world, .{ shape = create_shape_box(world, .{ 0.05, 5, 5 }), kind = .STATIC, position = .{ 5, 0, 0 } });
    ball := add_body(world, .{ shape = create_shape_sphere(world, 0.05), position = .{ 0.3, 0, 0 }, linear_velocity = .{ 300, 0, 0 }, ccd = true });

    for 1..30 step(world, 1.0 / 60);

    expect(get_position(world, ball).x > 5.2);
} @test

physics_fast_box_does_not_tunnel_through_a_floor :: (t: *Test) {
    world := create_world();

    defer close(world);
    add_body(world, .{ shape = create_shape_box(world, .{ 20, 0.1, 20 }), kind = .STATIC, position = .{ 0, -0.1, 0 } });
    box := add_body(world, .{ shape = create_shape_box(world, .{ 0.1, 0.1, 0.1 }), position = .{ 0, 5, 0 },
        linear_velocity = .{ 0, -400, 0 }, ccd = true });

    for 1..60 step(world, 1.0 / 60);

    expect(get_position(world, box).y > -0.05, tprint("box fell to y = %", get_position(world, box).y));
} @test
