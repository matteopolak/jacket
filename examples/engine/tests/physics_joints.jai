#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import,dir "../modules/Physics";

physics_hinge_limit_holds_under_load :: (t: *Test) {
    world := create_world();

    defer close(world);

    anchor := add_body(world, .{ shape = create_shape_sphere(world, 0.1), kind = .STATIC, position = .{ 0, 5, 0 } });

    // A 2 m bar sticking out along +x, free to swing about the z axis through its end.
    bar := add_body(world, .{ shape = create_shape_box(world, .{ 1, 0.1, 0.1 }), position = .{ 1, 5, 0 }, density = 2 });
    desc := joint_hinge(anchor, bar, .{ 0, 5, 0 }, .{ 0, 0, 1 });
    desc.limit_enabled = true;
    desc.lower = -0.4;
    desc.upper = 0.4;
    hinge := add_joint(world, desc);

    // Gravity pulls the bar down (negative angle); it must stop at the lower limit.
    lowest := 0.0;

    for 1..400 {
        step(world, 1.0 / 60);
        lowest = min(lowest, get_joint_value(world, hinge));
    }

    angle := get_joint_value(world, hinge);

    expect(angle > -0.45 && angle < -0.35, tprint("angle %, wanted about -0.4", angle));
    expect(lowest > -0.47, tprint("overshot to %", lowest));

    // Push it the other way with a hard torque: it stops at the upper limit.
    for 1..300 {
        apply_torque(world, bar, .{ 0, 0, 400 });
        step(world, 1.0 / 60);
        expect(get_joint_value(world, hinge) < 0.47);
    }

    expect(get_joint_value(world, hinge) > 0.33);

    // The pivot has not come apart.
    p, q := get_joint_anchors(world, hinge);

    expect(approx_equal(p, q, 0.02), tprint("anchors % and % drifted apart", p, q));
} @test

physics_hinge_motor_spins_at_the_target_speed :: (t: *Test) {
    world := create_world(.{ gravity = .{ 0, 0, 0 } });

    defer close(world);

    anchor := add_body(world, .{ shape = create_shape_sphere(world, 0.1), kind = .STATIC });
    wheel := add_body(world, .{ shape = create_shape_box(world, .{ 1, 1, 0.1 }), position = .{ 0, 0, 0 }, angular_damping = 0 });
    desc := joint_hinge(anchor, wheel, .{ 0, 0, 0 }, .{ 0, 0, 1 });
    desc.motor_enabled = true;
    desc.motor_speed = 3;
    desc.max_motor_force = 1000;
    add_joint(world, desc);

    for 1..120 step(world, 1.0 / 60);

    w := get_angular_velocity(world, wheel);

    expect_near(w.z, 3, 0.1);
    expect(abs(w.x) < 0.01 && abs(w.y) < 0.01);
} @test

physics_slider_motor_reaches_target_speed_and_respects_limits :: (t: *Test) {
    world := create_world(.{ gravity = .{ 0, 0, 0 } });

    defer close(world);

    rail := add_body(world, .{ shape = create_shape_box(world, .{ 0.2, 0.2, 0.2 }), kind = .STATIC });
    cart := add_body(world, .{ shape = create_shape_box(world, .{ 0.5, 0.25, 0.25 }), position = .{ 0, 0, 0 }, linear_damping = 0 });

    desc := joint_slider(rail, cart, .{ 0, 0, 0 }, .{ 1, 0, 0 });
    desc.motor_enabled = true;
    desc.motor_speed = 2;
    desc.max_motor_force = 500;
    desc.limit_enabled = true;
    desc.lower = -1;
    desc.upper = 3;
    slider := add_joint(world, desc);

    for 1..45 step(world, 1.0 / 60);

    v := get_linear_velocity(world, cart);

    expect_near(v.x, 2, 0.1);
    expect(abs(v.y) < 0.01 && abs(v.z) < 0.01);
    expect(abs(get_position(world, cart).y) < 0.01 && abs(get_position(world, cart).z) < 0.01);

    // It reaches the upper limit at 3 and stays.
    for 1..180 step(world, 1.0 / 60);

    x := get_joint_value(world, slider);

    expect(x > 2.9 && x < 3.06, tprint("slider at %", x));

    // Reverse the motor: it comes back to the lower limit.
    set_joint_motor(world, slider, true, -2, 500);
    for 1..400 step(world, 1.0 / 60);

    x = get_joint_value(world, slider);
    expect(x < -0.94 && x > -1.06, tprint("slider at %", x));
} @test

physics_distance_joint_keeps_its_length :: (t: *Test) {
    world := create_world();

    defer close(world);

    pivot := add_body(world, .{ shape = create_shape_sphere(world, 0.1), kind = .STATIC, position = .{ 0, 6, 0 } });
    bob := add_body(world, .{ shape = create_shape_sphere(world, 0.3), position = .{ 3, 6, 0 } });

    // A rigid rod: minimum equals maximum.
    rod := add_joint(world, joint_distance(pivot, bob, .{ 0, 6, 0 }, .{ 3, 6, 0 }, 3, 3));
    worst := 0.0;

    for 1..300 {
        step(world, 1.0 / 60);
        worst = max(worst, abs(get_joint_value(world, rod) - 3));
    }

    expect(worst < 0.06, tprint("rod length off by %", worst));

    // It swung: the bob is no longer at its start.
    expect(get_position(world, bob).y < 5.9 || get_position(world, bob).x < 2.9);
} @test

physics_rope_joint_stays_between_its_limits :: (t: *Test) {
    world := create_world();

    defer close(world);

    pivot := add_body(world, .{ shape = create_shape_sphere(world, 0.1), kind = .STATIC, position = .{ 0, 10, 0 } });
    weight := add_body(world, .{ shape = create_shape_sphere(world, 0.3), position = .{ 0, 9, 0 }, density = 4 });

    // A rope: 0.5 to 2 meters. The weight falls and the rope catches it.
    rope := add_joint(world, joint_distance(pivot, weight, .{ 0, 10, 0 }, .{ 0, 9, 0 }, 0.5, 2));
    worst := 0.0;

    for 1..300 {
        step(world, 1.0 / 60);
        worst = max(worst, get_joint_value(world, rope));
    }

    expect(worst < 2.1, tprint("rope stretched to %", worst));
    expect(get_joint_value(world, rope) > 1.9, tprint("rope hangs at %", get_joint_value(world, rope)));

    // Slack: it is free to move closer than the maximum.
    other := add_body(world, .{ shape = create_shape_sphere(world, 0.3), position = .{ 5, 5, 0 }, gravity_scale = 0 });
    far := add_body(world, .{ shape = create_shape_sphere(world, 0.3), position = .{ 5, 6, 0 }, gravity_scale = 0 });
    slack := add_joint(world, joint_distance(other, far, .{ 5, 5, 0 }, .{ 5, 6, 0 }, 0.5, 2));

    apply_impulse(world, far, .{ 0, -1, 0 });
    for 1..10 step(world, 1.0 / 60);

    expect(get_joint_value(world, slack) < 0.95);
} @test

physics_ball_and_fixed_joints_keep_anchors_together :: (t: *Test) {
    world := create_world();

    defer close(world);

    ceiling := add_body(world, .{ shape = create_shape_sphere(world, 0.1), kind = .STATIC, position = .{ 0, 8, 0 } });
    link := create_shape_box(world, .{ 0.4, 0.1, 0.1 });

    // A chain of five links on ball joints, swinging from a sideways start.
    ids: [..] Body_Id;
    joints: [..] Joint_Id;

    defer {
        array_free(ids);
        array_free(joints);
    }

    prev := ceiling;

    for i: 0..4 {
        b := add_body(world, .{ shape = link, position = .{ 0.4 + i * 0.8, 8, 0 } });
        array_add(*ids, b);
        array_add(*joints, add_joint(world, joint_ball(prev, b, .{ i * 0.8, 8, 0 })));
        prev = b;
    }

    worst := 0.0;

    for 1..300 {
        step(world, 1.0 / 60);

        for j: joints {
            p, q := get_joint_anchors(world, j);
            worst = max(worst, dot(p - q, p - q));
        }
    }

    expect(sqrt(worst) < 0.05, tprint("a joint came apart by %", sqrt(worst)));
    expect(get_position(world, ids[4]).y < 7.0);

    // Fixed joints: a welded pair keeps its relative pose while being thrown around.
    a := add_body(world, .{ shape = create_shape_box(world, .{ 0.5, 0.5, 0.5 }), position = .{ 10, 3, 0 } });
    b := add_body(world, .{ shape = create_shape_box(world, .{ 0.5, 0.5, 0.5 }), position = .{ 11, 3, 0 } });
    weld := add_joint(world, joint_fixed(a, b, .{ 10.5, 3, 0 }));

    apply_impulse_at(world, b, .{ 0, 8, 3 }, get_position(world, b) + Vec3.{ 0, 0.5, 0 });
    start_offset := get_position(world, b) - get_position(world, a);
    start_distance := sqrt(dot(start_offset, start_offset));
    worst_rot := 0.0;

    for 1..240 {
        step(world, 1.0 / 60);
        ra := get_rotation(world, a);
        rb := get_rotation(world, b);
        rel := conjugate(ra) * rb;

        worst_rot = max(worst_rot, abs(rel.x) + abs(rel.y) + abs(rel.z));
    }

    offset := get_position(world, b) - get_position(world, a);

    expect_near(sqrt(dot(offset, offset)), start_distance, 0.05);
    expect(worst_rot < 0.08, tprint("fixed joint twisted by %", worst_rot));
    _ = weld;
} @test

physics_removing_a_body_removes_its_joints :: (t: *Test) {
    world := create_world();

    defer close(world);
    a := add_body(world, .{ shape = create_shape_sphere(world, 0.5), position = .{ 0, 5, 0 } });
    b := add_body(world, .{ shape = create_shape_sphere(world, 0.5), position = .{ 1, 5, 0 } });
    c := add_body(world, .{ shape = create_shape_sphere(world, 0.5), position = .{ 2, 5, 0 } });
    j1 := add_joint(world, joint_ball(a, b, .{ 0.5, 5, 0 }));
    j2 := add_joint(world, joint_ball(b, c, .{ 1.5, 5, 0 }));

    expect_equal(joint_count(world), 2);

    remove_body(world, b);
    expect_equal(joint_count(world), 0);
    expect(!is_valid(world, b));
    expect(is_valid(world, a) && is_valid(world, c));
    expect_near(get_joint_value(world, j1), 0, 0.0001);
    _ = j2;

    // A stale handle never names a new body that reuses the slot.
    d := add_body(world, .{ shape = create_shape_sphere(world, 0.5) });

    expect(d.index == b.index && d.generation != b.generation);
    expect(!is_valid(world, b) && is_valid(world, d));
} @test

physics_a_sleeping_body_falls_when_its_joint_goes :: (t: *Test) {
    for remove_anchor: bool.[true, false] {
        world := create_world();

        defer close(world);
        ball := create_shape_sphere(world, 0.5);
        anchor := add_body(world, .{ shape = ball, kind = .STATIC, position = .{ 0, 5, 0 } });
        hanging := add_body(world, .{ shape = ball, position = .{ 0, 3, 0 } });
        joint := add_joint(world, joint_ball(anchor, hanging, .{ 0, 5, 0 }));

        for 1..300 step(world, 1.0 / 60);

        expect(is_asleep(world, hanging), "the hanging ball did not fall asleep");

        if remove_anchor remove_body(world, anchor);
        else remove_joint(world, joint);

        for 1..60 step(world, 1.0 / 60);

        expect(get_position(world, hanging).y < 0, tprint("the ball floats at y = %", get_position(world, hanging).y));
    }
} @test
