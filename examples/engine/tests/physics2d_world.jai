// Tests for the 2D physics world: stacking, energy, joints, events, sleeping and counters.

#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
P2 :: #import,dir "../modules/Physics2D";
#import,dir "../modules/Engine_Math";

// A static floor whose top surface is at y = 0, wide enough for any test here.
p2w_floor :: (w: *P2.World2D) -> P2.Body2D_Id {
    return P2.add_body(w, .{ kind = .STATIC, position = .{ 0, -0.5 } }, P2.box_shape(50, 0.5));
}

// Total mechanical energy of the dynamic bodies, with gravity of 10.
p2w_energy :: (w: *P2.World2D) -> float64 {
    e: float64;

    for i: 0..w.pos.count - 1 {
        if w.kind[i] != .DYNAMIC continue;

        m := cast(float64) w.mass[i];
        v := w.vel[i];
        inertia := ifx w.inv_inertia[i] > 0 then 1.0 / cast(float64) w.inv_inertia[i] else 0.0;

        e += 0.5 * m * (cast(float64) v.x * v.x + cast(float64) v.y * v.y);
        e += 0.5 * inertia * cast(float64) w.ang_vel[i] * w.ang_vel[i];
        e += m * 10 * cast(float64) w.pos[i].y;
    }

    return e;
}

physics2d_pyramid_stable_and_sleeps :: (t: *Test) {
    w := P2.create_world();

    defer P2.close_world(w);
    p2w_floor(w);

    rows := 8;
    ids: [..] P2.Body2D_Id;

    defer array_free(ids);

    for r: 0..rows - 1 {
        n := rows - r;
        for c: 0..n - 1 {
            x := (cast(float) c - cast(float) (n - 1) * 0.5) * 1.05;
            y := 0.5 + cast(float) r;
            array_add(*ids, P2.add_body(w, .{ position = .{ x, y } }, P2.box_shape(0.5, 0.5)));
        }
    }

    asleep_at := -1;

    for step: 0..599 {
        P2.step(w);
        if asleep_at < 0 && w.stats.awake_bodies == 0 asleep_at = step;
    }

    expect(asleep_at >= 0 && asleep_at < 300, "pyramid went to sleep");
    expect_equal(w.stats.awake_bodies, 0);

    // Nothing sank, slid or toppled: every box is within a few centimeters of where it started.
    k := 0;
    worst: float;

    for r: 0..rows - 1 {
        n := rows - r;
        for c: 0..n - 1 {
            x := (cast(float) c - cast(float) (n - 1) * 0.5) * 1.05;
            y := 0.5 + cast(float) r;
            p := P2.body_position(w, ids[k]);

            worst = max(worst, max(abs(p.x - x), abs(p.y - y)));
            expect(abs(P2.body_angle(w, ids[k])) < 0.02, "box stays level");
            k += 1;
        }
    }

    expect(worst < 0.08, "pyramid held its shape");
} @test

physics2d_energy_never_increases_in_closed_box :: (t: *Test) {
    w := P2.create_world();

    defer P2.close_world(w);

    // Four walls around a 10 x 10 box.
    P2.add_body(w, .{ kind = .STATIC, position = .{ 0, -0.5 } }, P2.box_shape(6, 0.5), .{ restitution = 0.8 });
    P2.add_body(w, .{ kind = .STATIC, position = .{ 0, 10.5 } }, P2.box_shape(6, 0.5), .{ restitution = 0.8 });
    P2.add_body(w, .{ kind = .STATIC, position = .{ -5.5, 5 } }, P2.box_shape(0.5, 6), .{ restitution = 0.8 });
    P2.add_body(w, .{ kind = .STATIC, position = .{ 5.5, 5 } }, P2.box_shape(0.5, 6), .{ restitution = 0.8 });

    rng := Prng.{ state = 12345 };

    for i: 0..11 {
        pos := Vec2.{ next_range(*rng, -4, 4), next_range(*rng, 1, 9) };
        vel := Vec2.{ next_range(*rng, -8, 8), next_range(*rng, -8, 8) };
        mat := P2.Material2D.{ restitution = 0.8, friction = 0.3 };
        shape := ifx i % 3 == 0 then P2.circle_shape(0.4) else ifx i % 3 == 1 then P2.box_shape(0.4, 0.3) else P2.capsule_shape(.{ -0.3, 0 }, .{ 0.3, 0 }, 0.2);

        P2.add_body(w, .{ position = pos, linear_velocity = vel }, shape, mat);
    }

    start := p2w_energy(w);
    peak := start;

    for 0..599 {
        P2.step(w);
        peak = max(peak, p2w_energy(w));
    }

    final := p2w_energy(w);

    expect(peak <= start * 1.02, "energy never rose by more than a fiftieth");
    expect(final < start, "energy was lost to inelastic contacts");

    for i: 0..w.pos.count - 1 {
        if w.kind[i] != .DYNAMIC continue;

        p := w.pos[i];
        expect(p.x > -5.1 && p.x < 5.1 && p.y > -0.1 && p.y < 10.1, "nothing escaped the box");
    }
} @test

physics2d_revolute_limit_holds :: (t: *Test) {
    w := P2.create_world();

    defer P2.close_world(w);
    anchor := P2.add_body(w, .{ kind = .STATIC }, P2.circle_shape(0.1));
    arm := P2.add_body(w, .{ position = .{ 1, 0 } }, P2.box_shape(1, 0.1));

    def := P2.revolute_joint_def(w, anchor, arm, .{ 0, 0 });
    def.enable_limit = true;
    def.lower = -0.6;
    def.upper = 0.3;
    joint := P2.add_joint(w, def);

    expect(P2.is_joint_valid(w, joint));

    // Gravity swings the arm down to the lower limit, and it must stop there.
    lowest := FLOAT_MAX;

    for 0..239 {
        P2.step(w);
        a := P2.joint_angle(w, joint);
        lowest = min(lowest, a);
    }

    a := P2.joint_angle(w, joint);

    expect(lowest > -0.6 - 0.03, "never swung past the lower limit");
    expect(abs(a - -0.6) < 0.03, "rests on the lower limit");

    // The pin stays pinned: the arm's end is one meter-ish from the anchor.
    p := P2.body_world_point(w, arm, .{ -1, 0 });

    expect(length(p) < 0.02, "pivot did not drift");

    // Flip gravity: it must stop at the upper limit.
    P2.set_gravity(w, .{ 0, 10 });
    highest := -FLOAT_MAX;

    for 0..239 {
        P2.step(w);
        highest = max(highest, P2.joint_angle(w, joint));
    }

    expect(highest < 0.3 + 0.03, "never swung past the upper limit");
    expect(abs(P2.joint_angle(w, joint) - 0.3) < 0.03, "rests on the upper limit");
} @test

physics2d_revolute_motor_reaches_speed :: (t: *Test) {
    w := P2.create_world();

    defer P2.close_world(w);
    w.settings.gravity = .{ 0, 0 };
    hub := P2.add_body(w, .{ kind = .STATIC }, P2.circle_shape(0.1));
    wheel := P2.add_body(w, .{ position = .{ 0, 0 } }, P2.circle_shape(0.5));
    def := P2.revolute_joint_def(w, hub, wheel, .{ 0, 0 });
    def.enable_motor = true;
    def.motor_speed = 3;
    def.max_motor = 100;
    P2.add_joint(w, def);

    for 0..59 P2.step(w);

    expect(abs(P2.body_angular_velocity(w, wheel) - 3) < 0.05, "motor reached its speed");

    // With too little torque the motor cannot reach the speed.
    P2.set_body_angular_velocity(w, wheel, 0);
    w2 := P2.create_world();

    defer P2.close_world(w2);
    w2.settings.gravity = .{ 0, 0 };
    hub2 := P2.add_body(w2, .{ kind = .STATIC }, P2.circle_shape(0.1));
    wheel2 := P2.add_body(w2, .{}, P2.circle_shape(0.5), .{ density = 10 });
    def2 := P2.revolute_joint_def(w2, hub2, wheel2, .{ 0, 0 });
    def2.enable_motor = true;
    def2.motor_speed = 3;
    def2.max_motor = 0.5;
    P2.add_joint(w2, def2);
    for 0..59 P2.step(w2);

    expect(P2.body_angular_velocity(w2, wheel2) < 1, "weak motor is torque limited");
} @test

physics2d_prismatic_motor_and_limit :: (t: *Test) {
    w := P2.create_world();

    defer P2.close_world(w);
    w.settings.gravity = .{ 0, 0 };
    rail := P2.add_body(w, .{ kind = .STATIC }, P2.box_shape(0.1, 0.1));
    cart := P2.add_body(w, .{}, P2.box_shape(0.4, 0.2));
    def := P2.prismatic_joint_def(w, rail, cart, .{ 0, 0 }, .{ 1, 0 });
    def.enable_motor = true;
    def.motor_speed = 2;
    def.max_motor = 1000;
    def.enable_limit = true;
    def.lower = -1;
    def.upper = 1.5;
    joint := P2.add_joint(w, def);

    for 0..29 P2.step(w);

    expect(abs(P2.body_velocity(w, cart).x - 2) < 0.1, "motor drove the cart at its speed");
    expect(abs(P2.joint_translation(w, joint) - 1.0) < 0.1, "moved speed * time");

    for 0..119 P2.step(w);

    expect(abs(P2.joint_translation(w, joint) - 1.5) < 0.03, "stopped at the upper limit");
    expect(abs(P2.body_position(w, cart).y) < 0.01, "stayed on the rail");
    expect(abs(P2.body_angle(w, cart)) < 0.01, "did not rotate");

    // Reverse the motor: the lower limit stops it.
    P2.joint_def(w, joint).motor_speed = -2;
    P2.wake_joint_bodies(w, joint);
    for 0..239 P2.step(w);

    expect(abs(P2.joint_translation(w, joint) - -1.0) < 0.03, "stopped at the lower limit");
} @test

physics2d_distance_weld_and_mouse_joints :: (t: *Test) {
    // A rigid rod keeps its length while swinging.
    {
        w := P2.create_world();

        defer P2.close_world(w);
        pin := P2.add_body(w, .{ kind = .STATIC, position = .{ 0, 5 } }, P2.circle_shape(0.1));
        bob := P2.add_body(w, .{ position = .{ 2, 5 } }, P2.circle_shape(0.2));
        j := P2.add_joint(w, P2.distance_joint_def(w, pin, bob, .{ 0, 5 }, .{ 2, 5 }));
        worst: float;
        lowest := FLOAT_MAX;

        for 0..179 {
            P2.step(w);
            worst = max(worst, abs(P2.joint_length(w, j) - 2));
            lowest = min(lowest, P2.body_position(w, bob).y);
        }

        expect(worst < 0.02, "rod length held");
        expect(lowest < 3.2, "bob swung down");
    }

    // A rope only limits the distance: it can be shorter.
    {
        w := P2.create_world();

        defer P2.close_world(w);
        pin := P2.add_body(w, .{ kind = .STATIC, position = .{ 0, 5 } }, P2.circle_shape(0.1));
        bob := P2.add_body(w, .{ position = .{ 0, 4 } }, P2.circle_shape(0.2));
        def := P2.distance_joint_def(w, pin, bob, .{ 0, 5 }, .{ 0, 4 });
        def.min_length = 0.2;
        def.max_length = 1;
        j := P2.add_joint(w, def);

        P2.set_body_velocity(w, bob, .{ 0, -5 });
        for 0..59 P2.step(w);

        expect(P2.joint_length(w, j) < 1.03, "rope stopped the fall at its length");
        expect(P2.joint_length(w, j) > 0.9, "rope hangs at full length");
    }

    // A spring oscillates around its rest length.
    {
        w := P2.create_world();

        defer P2.close_world(w);
        w.settings.gravity = .{ 0, 0 };
        pin := P2.add_body(w, .{ kind = .STATIC }, P2.circle_shape(0.1));
        bob := P2.add_body(w, .{ position = .{ 3, 0 } }, P2.circle_shape(0.2));
        def := P2.distance_joint_def(w, pin, bob, .{ 0, 0 }, .{ 3, 0 });
        def.length = 2;
        def.min_length = 0;
        def.max_length = 100;
        def.enable_spring = true;
        def.hertz = 1;
        def.damping_ratio = 0.2;
        P2.add_joint(w, def);
        crossings := 0;
        was_above := true;

        for 0..179 {
            P2.step(w);
            above := P2.body_position(w, bob).x > 2;
            if above != was_above crossings += 1;
            was_above = above;
        }

        expect(crossings >= 2, "spring oscillated around its rest length");
    }

    // A weld holds two bodies in the pose they were created in.
    {
        w := P2.create_world();

        defer P2.close_world(w);
        base := P2.add_body(w, .{ position = .{ 0, 5 } }, P2.box_shape(0.5, 0.5));
        arm := P2.add_body(w, .{ position = .{ 1.5, 5 } }, P2.box_shape(1, 0.1));

        P2.add_joint(w, P2.weld_joint_def(w, base, arm, .{ 0.5, 5 }));
        p2w_floor(w);
        for 0..239 P2.step(w);

        rel := P2.body_position(w, arm) - P2.body_position(w, base);

        expect(abs(length(rel) - 1.5) < 0.05, "weld kept the distance");
        expect(abs(P2.body_angle(w, arm) - P2.body_angle(w, base)) < 0.05, "weld kept the angle");
    }

    // A mouse joint pulls a body to its target.
    {
        w := P2.create_world();

        defer P2.close_world(w);
        w.settings.gravity = .{ 0, 0 };
        box := P2.add_body(w, .{ position = .{ 0, 0 } }, P2.box_shape(0.5, 0.5));
        def := P2.mouse_joint_def(w, box, .{ 0, 0 });
        j := P2.add_joint(w, def);

        P2.set_mouse_target(w, j, .{ 3, 2 });
        for 0..179 P2.step(w);

        p := P2.body_position(w, box);

        expect(length(p - Vec2.{ 3, 2 }) < 0.1, "dragged to the target");
    }
} @test

physics2d_bullet_stops_at_thin_wall :: (t: *Test) {
    for continuous: 0..1 {
        w := P2.create_world();

        defer P2.close_world(w);
        w.settings.gravity = .{ 0, 0 };
        w.settings.enable_continuous = continuous == 1;
        P2.add_body(w, .{ kind = .STATIC, position = .{ 10, 0 } }, P2.box_shape(0.05, 5));
        bullet := P2.add_body(w, .{ position = .{ 0, 0 }, linear_velocity = .{ 300, 0 }, bullet = true }, P2.circle_shape(0.1));

        for 0..9 P2.step(w);

        x := P2.body_position(w, bullet).x;

        if continuous == 1 {
            expect(x < 10, "bullet stayed on this side of the wall");
            expect(w.stats.ccd_tests >= 0);
            expect(P2.body_velocity(w, bullet).x < 1, "bullet was stopped by the wall");
        } else {
            expect(x > 10, "without continuous collision the bullet tunnels");
        }
    }

    // Counters show continuous collision did work.
    w := P2.create_world();

    defer P2.close_world(w);
    w.settings.gravity = .{ 0, 0 };
    P2.add_body(w, .{ kind = .STATIC, position = .{ 10, 0 } }, P2.box_shape(0.05, 5));
    P2.add_body(w, .{ position = .{ 8, 0 }, linear_velocity = .{ 300, 0 }, bullet = true }, P2.circle_shape(0.1));
    tests := 0;

    for 0..4 {
        P2.step(w);
        tests += w.stats.ccd_tests;
    }

    expect(tests > 0, "continuous queries ran");
} @test

physics2d_layers_sensors_and_events :: (t: *Test) {
    w := P2.create_world();

    defer P2.close_world(w);
    p2w_floor(w);

    // Layers: a ball on layer 2 falls through a floor that only collides with layer 1.
    ghost_floor := P2.add_body(w, .{ kind = .STATIC, position = .{ 100, -0.5 } }, P2.box_shape(5, 0.5), .{ layer = 1, mask = 1 });
    ghost := P2.add_body(w, .{ position = .{ 100, 3 } }, P2.circle_shape(0.5), .{ layer = 2, mask = 2 });
    solid := P2.add_body(w, .{ position = .{ 0, 3 } }, P2.circle_shape(0.5));

    // A sensor zone around y = 1.
    zone := P2.add_body(w, .{ kind = .STATIC, position = .{ 0, 1.2 } }, P2.box_shape(2, 0.3), .{ sensor = true });

    begins := 0;
    ends := 0;
    sensor_begins := 0;
    sensor_ends := 0;

    for 0..179 {
        P2.step(w);

        for e: w.events {
            if e.kind == .BEGIN_TOUCH begins += 1;
            if e.kind == .END_TOUCH ends += 1;

            if e.kind == .SENSOR_BEGIN {
                sensor_begins += 1;
                expect(e.a == zone && e.b == solid, "sensor event names the zone first");
            }

            if e.kind == .SENSOR_END sensor_ends += 1;
        }
    }

    expect(P2.body_position(w, ghost).y < -5, "ball on another layer fell through");
    expect(P2.body_position(w, solid).y > 0.4, "ball landed on the floor");
    expect_equal(sensor_begins, 1);
    expect(sensor_ends == 1 || sensor_ends == 0);
    expect(begins >= 1, "landing reported a begin-touch event");
    expect(P2.body_position(w, solid).y < 0.6, "the sensor did not hold the ball up");
    expect(ends <= begins);
    expect(P2.is_valid(w, ghost_floor));
} @test

physics2d_sleeping_body_wakes_on_hit :: (t: *Test) {
    w := P2.create_world();

    defer P2.close_world(w);
    p2w_floor(w);
    sleeper := P2.add_body(w, .{ position = .{ 0, 0.5 } }, P2.box_shape(0.5, 0.5));

    for 0..119 P2.step(w);

    expect(!P2.is_body_awake(w, sleeper), "resting box fell asleep");

    // A ball dropped on it wakes it.
    ball := P2.add_body(w, .{ position = .{ 0.1, 4 } }, P2.circle_shape(0.3));
    woke := false;

    for 0..59 {
        P2.step(w);
        if P2.is_body_awake(w, sleeper) woke = true;
    }

    expect(woke, "the ball woke the box");
    for 0..299 P2.step(w);

    expect(!P2.is_body_awake(w, sleeper), "box slept again");
    expect(!P2.is_body_awake(w, ball), "ball slept too");

    // Applying an impulse wakes it as well.
    P2.apply_impulse_to_center(w, sleeper, .{ 0, 1 });
    expect(P2.is_body_awake(w, sleeper));
} @test

physics2d_handles_are_generational :: (t: *Test) {
    w := P2.create_world();

    defer P2.close_world(w);
    a := P2.add_body(w, .{ position = .{ 1, 2 } }, P2.circle_shape(1));
    b := P2.add_body(w, .{ position = .{ 3, 4 } }, P2.circle_shape(1));

    expect(P2.is_valid(w, a) && P2.is_valid(w, b));

    P2.destroy_body(w, a);
    expect(!P2.is_valid(w, a), "stale handle is invalid");
    expect(P2.is_valid(w, b), "other handle survives the swap");
    expect(P2.body_position(w, b) == Vec2.{ 3, 4 });

    // The slot is reused with a new generation.
    c := P2.add_body(w, .{ position = .{ 5, 6 } }, P2.circle_shape(1));

    expect(c.index == a.index && c.generation != a.generation);
    expect(!P2.is_valid(w, a));
    expect(P2.body_position(w, a) == Vec2.{});
    expect_equal(P2.body_count(w), 2);

    // Handles are invalid for the zero id, and a bad shape gives it back.
    expect(!P2.is_valid(w, .{}));
    bad := P2.add_body(w, .{}, P2.polygon_shape(.[.{ 0, 0 }, .{ 1, 1 }]));

    expect(!P2.is_valid(w, bad));
} @test

physics2d_steady_state_allocates_nothing :: (t: *Test) {
    w := P2.create_world();

    defer P2.close_world(w);
    P2.reserve_capacity(w, 64, 256);
    P2.add_body(w, .{ kind = .STATIC, position = .{ 0, -0.5 } }, P2.box_shape(6, 0.5), .{ restitution = 0.9 });
    P2.add_body(w, .{ kind = .STATIC, position = .{ -5.5, 5 } }, P2.box_shape(0.5, 6), .{ restitution = 0.9 });
    P2.add_body(w, .{ kind = .STATIC, position = .{ 5.5, 5 } }, P2.box_shape(0.5, 6), .{ restitution = 0.9 });
    rng := Prng.{ state = 99 };

    for 0..14 {
        P2.add_body(w, .{ position = .{ next_range(*rng, -4, 4), next_range(*rng, 1, 9) }, linear_velocity = .{ next_range(*rng, -6, 6), 0 } }, P2.circle_shape(0.3), .{ restitution = 0.9 });
    }

    // Disable sleep so the balls stay in play.
    w.settings.enable_sleep = false;
    before := w.counter.calls;

    for 0..299 P2.step(w);

    expect_equal(w.counter.calls, before);

    total: s64;
    steps: s64;

    for 0..199 {
        P2.step(w);
        total += w.stats.allocations;
        steps += 1;
        expect(w.stats.manifolds > 0 || w.stats.contacts >= 0);
    }

    expect_equal(total, 0);
    expect(steps == 200);
    expect(w.stats.bodies == 18 && w.stats.contacts > 0, "the counters describe the world");
} @test

// Runs the work items in reverse order, to prove the results do not depend on order.
p2w_reverse_for :: (count: int, data: *void, work: (index: int, data: *void)) {
    i := count - 1;
    while i >= 0 {
        work(i, data);
        i -= 1;
    }
}

p2w_scene :: (w: *P2.World2D) {
    p2w_floor(w);
    rng := Prng.{ state = 777 };

    for 0..24 {
        // Spread them out so several islands form.
        x := cast(float) (it % 5) * 4 - 8 + next_range(*rng, -0.3, 0.3);
        row := it / 5; // five to a row
        y := 0.6 + cast(float) row * 1.1;
        shape := ifx it % 2 == 0 then P2.box_shape(0.5, 0.5) else P2.circle_shape(0.5);

        P2.add_body(w, .{ position = .{ x, y + 3 }, angle = next_range(*rng, -1, 1) }, shape);
    }
}

physics2d_parallel_for_matches_serial :: (t: *Test) {
    serial := P2.create_world();

    defer P2.close_world(serial);
    parallel := P2.create_world();

    defer P2.close_world(parallel);
    parallel.settings.parallel_for = p2w_reverse_for;
    p2w_scene(serial);
    p2w_scene(parallel);

    islands := 0;

    for 0..179 {
        P2.step(serial);
        P2.step(parallel);
        islands = max(islands, cast(int) serial.stats.islands);
        expect_equal(P2.state_hash(serial), P2.state_hash(parallel));
    }

    expect(islands > 1, "the scene had several islands");
} @test

physics2d_kinematic_platform_carries_box :: (t: *Test) {
    w := P2.create_world();

    defer P2.close_world(w);
    platform := P2.add_body(w, .{ kind = .KINEMATIC, position = .{ 0, -0.25 }, linear_velocity = .{ 1, 0 } }, P2.box_shape(3, 0.25), .{ friction = 1 });
    box := P2.add_body(w, .{ position = .{ 0, 0.5 } }, P2.box_shape(0.5, 0.5), .{ friction = 1 });

    for 0..119 P2.step(w);

    expect(abs(P2.body_position(w, platform).x - 2) < 0.01, "platform moved 1 m/s for 2 s");
    expect(abs(P2.body_position(w, box).x - 2) < 0.25, "box rode the platform");
    expect(P2.is_body_awake(w, box), "a moving platform keeps the box awake");
} @test

physics2d_one_way_platform_body :: (t: *Test) {
    w := P2.create_world();

    defer P2.close_world(w);
    P2.add_body(w, .{ kind = .STATIC, position = .{ 0, 2 } }, P2.box_shape(2, 0.1), .{ one_way = true });

    // Thrown up from below it passes through, then it lands on top.
    ball := P2.add_body(w, .{ position = .{ 0, 0 }, linear_velocity = .{ 0, 12 } }, P2.circle_shape(0.25));
    peak := -FLOAT_MAX;

    for 0..239 {
        P2.step(w);
        peak = max(peak, P2.body_position(w, ball).y);
    }

    expect(peak > 3, "the ball passed up through the platform");
    expect(abs(P2.body_position(w, ball).y - 2.35) < 0.05, "and came to rest on top of it");
} @test

physics2d_body_slot_retires_before_its_generation_wraps :: (t: *Test) {
    w := P2.create_world();

    defer P2.close_world(w);
    w.generation_limit = 2;
    shape := P2.circle_shape(0.5);

    first := P2.add_body(w, .{}, shape);

    P2.destroy_body(w, first);

    // The second use of the slot reaches the limit, so releasing it retires the slot.
    second := P2.add_body(w, .{}, shape);

    expect(second.index == first.index && second.generation == 2);
    P2.destroy_body(w, second);

    third := P2.add_body(w, .{}, shape);

    expect(third.index != second.index, "a retired slot is not reused");
    expect(!P2.is_valid(w, first) && !P2.is_valid(w, second), "stale handles stay stale");
    expect(P2.is_valid(w, third));
} @test

physics2d_joint_slot_retires_before_its_generation_wraps :: (t: *Test) {
    w := P2.create_world();

    defer P2.close_world(w);
    w.generation_limit = 2;
    a := P2.add_body(w, .{ kind = .STATIC }, P2.circle_shape(0.1));
    b := P2.add_body(w, .{ position = .{ 2, 0 } }, P2.circle_shape(0.2));
    def := P2.distance_joint_def(w, a, b, .{ 0, 0 }, .{ 2, 0 });

    first := P2.add_joint(w, def);

    P2.destroy_joint(w, first);

    second := P2.add_joint(w, def);

    expect(second.index == first.index && second.generation == 2);
    P2.destroy_joint(w, second);

    third := P2.add_joint(w, def);

    expect(third.index != second.index, "a retired slot is not reused");
    expect(!P2.is_joint_valid(w, first) && !P2.is_joint_valid(w, second), "stale handles stay stale");
    expect(P2.is_joint_valid(w, third));
} @test
