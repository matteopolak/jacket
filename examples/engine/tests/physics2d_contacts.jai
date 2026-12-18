// Tests for 2D contact behavior: bounce, friction, rolling, resting heights of every shape pair,
// events, fixed-step updates, settings annotations and debug drawing.

#import "Basic";
#import "Extensions/Linear";
#import "String";
#import "Extensions/Testing";
P2X :: #import,dir "../modules/Physics2D";

p2x_floor :: (w: *P2X.World2D) {
    P2X.add_body(w, .{ kind = .STATIC, position = .{ 0, -0.5 } }, P2X.box_shape(50, 0.5));
}

physics2d_bounce_follows_restitution :: (t: *Test) {
    for e: float.[0, 0.5, 0.8] {
        w := P2X.create_world();

        defer P2X.close_world(w);
        P2X.add_body(w, .{ kind = .STATIC, position = .{ 0, -0.5 } }, P2X.box_shape(50, 0.5), .{ restitution = e });
        ball := P2X.add_body(w, .{ position = .{ 0, 5.4 } }, P2X.circle_shape(0.4), .{ restitution = e });

        // Fall, bounce once, and measure the apex of the first rebound.
        bounced := false;
        apex: float;

        for 0..299 {
            P2X.step(w);
            v := P2X.body_velocity(w, ball).y;
            if v > 0.5 bounced = true;
            if bounced apex = max(apex, P2X.body_position(w, ball).y - 0.4);
            if bounced && v < 0 break;
        }

        // Rebound height is e squared of the drop height (5 m); the speed is capped by the 1 m/s
        // threshold for tiny bounces.
        expected := e * e * 5;

        expect(abs(apex - expected) < 0.35 + expected * 0.05, "rebound apex follows restitution");
    }
} @test

physics2d_friction_holds_or_slides_on_a_ramp :: (t: *Test) {
    angle := radians(20.0);
    n := Vec2.{ -sin(angle), cos(angle) };
    slope_dir := Vec2.{ cos(angle), sin(angle) };

    for mu: float.[0.8, 0.1] {
        w := P2X.create_world();

        defer P2X.close_world(w);
        P2X.add_body(w, .{ kind = .STATIC, angle = angle }, P2X.box_shape(20, 0.5), .{ friction = mu });
        start := n * 0.8;
        crate := P2X.add_body(w, .{ position = start, angle = angle }, P2X.box_shape(0.3, 0.3), .{ friction = mu });

        for 0..89 P2X.step(w);

        along := -dot(P2X.body_velocity(w, crate), slope_dir);

        if mu > 0.5 {
            expect(abs(along) < 0.1 && length(P2X.body_position(w, crate) - start) < 0.1, "high friction holds");
        } else {
            // a = g (sin - mu cos) = 2.5 m/s^2; 1.5 s of sliding gives about 3.7 m/s.
            expect(along > 2.5 && along < 4.6, "low friction slides down the ramp");
            expect(dot(P2X.body_velocity(w, crate), n) < 0.3 && dot(P2X.body_velocity(w, crate), n) > -0.3, "stays on the ramp");
        }
    }
} @test

physics2d_ball_rolls_without_slipping :: (t: *Test) {
    angle := radians(20.0);
    slope_dir := Vec2.{ cos(angle), sin(angle) };
    n := Vec2.{ -sin(angle), cos(angle) };
    w := P2X.create_world();

    defer P2X.close_world(w);
    P2X.add_body(w, .{ kind = .STATIC, angle = angle }, P2X.box_shape(30, 0.5), .{ friction = 1 });
    ball := P2X.add_body(w, .{ position = n * 1.0 }, P2X.circle_shape(0.5), .{ friction = 1 });

    for 0..59 P2X.step(w);

    // A solid disc rolling down: a = (2/3) g sin(angle) = 2.28 m/s^2, and v = w r.
    speed := -dot(P2X.body_velocity(w, ball), slope_dir);

    expect(abs(abs(speed) - 2.28) < 0.4, "a disc accelerates at 2/3 g sin(angle)");
    spin := P2X.body_angular_velocity(w, ball);

    expect(abs(abs(spin) * 0.5 - abs(speed)) < 0.3, "rolling without slipping: v = w r");
} @test

// Resting heights above y = 0: the shape's lowest point.
p2x_resting_shapes :: () -> [5] P2X.Shape2D {
    hexagon: [6] Vec2;

    for 0..5 {
        s, c := dsincos(cast(float) it * (TAU / 6));
        hexagon[it] = .{ c * 0.4, s * 0.4 };
    }

    return .[
        P2X.circle_shape(0.4),
        P2X.box_shape(0.4, 0.3),
        P2X.capsule_shape(.{ 0, -0.3 }, .{ 0, 0.3 }, 0.2),
        P2X.polygon_shape(hexagon),
        P2X.capsule_shape(.{ -0.5, 0 }, .{ 0.5, 0 }, 0.2),
    ];
}

physics2d_every_shape_rests_on_ground_and_chain :: (t: *Test) {
    // Half heights of the shapes above, resting upright: circle, box, standing capsule, a hexagon
    // whose corner points sideways (flat on the bottom), a lying capsule.
    heights := float.[0.4, 0.3, 0.5, 0.4 * 0.8660254, 0.2];
    shapes := p2x_resting_shapes();

    for surface: 0..1 {
        w := P2X.create_world();

        defer P2X.close_world(w);

        if surface == 0 {
            p2x_floor(w);
        } else {
            pts := Vec2.[.{ -40, 0 }, .{ 40, 0 }];
            P2X.add_body(w, .{ kind = .STATIC }, P2X.chain_shape(pts));
        }

        ids: [5] P2X.Body2D_Id;

        for i: 0..4 {
            ids[i] = P2X.add_body(w, .{ position = .{ cast(float) i * 3 - 6, 1.5 } }, shapes[i]);
        }

        for 0..299 P2X.step(w);

        for i: 0..4 {
            p := P2X.body_center(w, ids[i]);
            expect(abs(p.y - heights[i]) < 0.02, "rests at its own half height");
            expect(abs(p.x - (cast(float) i * 3 - 6)) < 0.05, "did not slide sideways");
            expect(!P2X.is_body_awake(w, ids[i]), "and fell asleep");
        }
    }
} @test

physics2d_heavy_on_light_stack_holds :: (t: *Test) {
    w := P2X.create_world();

    defer P2X.close_world(w);
    p2x_floor(w);
    light := P2X.add_body(w, .{ position = .{ 0, 0.5 } }, P2X.box_shape(0.5, 0.5), .{ density = 1 });
    heavy := P2X.add_body(w, .{ position = .{ 0, 1.5 } }, P2X.box_shape(0.5, 0.5), .{ density = 20 });
    heavier := P2X.add_body(w, .{ position = .{ 0, 2.5 } }, P2X.box_shape(0.5, 0.5), .{ density = 100 });

    for 0..299 P2X.step(w);

    expect(abs(P2X.body_position(w, light).y - 0.5) < 0.05, "light box is not crushed");
    expect(abs(P2X.body_position(w, heavy).y - 1.5) < 0.08);
    expect(abs(P2X.body_position(w, heavier).y - 2.5) < 0.1);
} @test

physics2d_touch_events_pair_up :: (t: *Test) {
    w := P2X.create_world();

    defer P2X.close_world(w);
    P2X.add_body(w, .{ kind = .STATIC, position = .{ 0, -0.5 } }, P2X.box_shape(50, 0.5), .{ restitution = 0.7 });
    ball := P2X.add_body(w, .{ position = .{ 0, 3 } }, P2X.circle_shape(0.4), .{ restitution = 0.7 });

    begins := 0;
    ends := 0;

    for 0..239 {
        P2X.step(w);

        for e: w.events {
            if e.kind == .BEGIN_TOUCH {
                begins += 1;
                expect(e.b == ball || e.a == ball);
                expect(abs(abs(e.normal.y) - 1) < 0.01, "contact normal is vertical");
            }

            if e.kind == .END_TOUCH ends += 1;
        }
    }

    expect(begins >= 3, "bounced several times");
    expect(ends == begins || ends == begins - 1, "every touch ends before the next begins");
} @test

physics2d_update_runs_fixed_steps :: (t: *Test) {
    w := P2X.create_world();

    defer P2X.close_world(w);
    expect_equal(P2X.update(w, 0.0501), 3);
    expect_equal(w.stats.steps, 3);

    // 60 frames of 1/60 s are 60 fixed steps, whatever the frame time was.
    total := 0;
    for 0..59 total += P2X.update(w, 1.0 / 60);

    expect(total >= 59 && total <= 61);

    // A stalled frame is capped.
    expect_equal(P2X.update(w, 10), w.settings.max_steps_per_update);
    expect(w.accumulator == 0);
} @test

physics2d_settings_are_annotated_for_sliders :: (t: *Test) {
    info := cast(*Type_Info_Struct) type_info(P2X.Settings2D);
    annotated := 0;

    for *m: info.members {
        ranged := false;

        for note: m.notes {
            if begins_with(note, "range(") ranged = true;
        }

        number := m.type.type == .FLOAT || m.type.type == .INTEGER;
        if number {
            expect(ranged, tprint("setting `%` has a @range", m.name));
            annotated += 1;
        }
    }

    expect(annotated >= 14, "the settings are annotated");

    s: P2X.Settings2D;

    expect(s.sub_steps >= 1 && s.contact_hertz > 0 && s.linear_slop > 0);
} @test

physics2d_debug_draw_and_islands :: (t: *Test) {
    w := P2X.create_world();

    defer P2X.close_world(w);
    p2x_floor(w);
    a := P2X.add_body(w, .{ position = .{ 0, 0.5 } }, P2X.box_shape(0.5, 0.5));

    P2X.add_body(w, .{ position = .{ 0.1, 1.4 } }, P2X.circle_shape(0.4));
    P2X.add_body(w, .{ position = .{ 10, 1 } }, P2X.capsule_shape(.{ 0, -0.3 }, .{ 0, 0.3 }, 0.2));
    P2X.add_body(w, .{ position = .{ -10, 2 } }, P2X.circle_shape(0.2));
    P2X.step(w);

    lines: [..] P2X.Debug_Line2D;

    defer array_free(lines);
    P2X.debug_draw(w, *lines, .SHAPES);
    shapes_only := lines.count;

    expect(shapes_only > 40, "outlines of all the shapes");

    lines.count = 0;
    P2X.debug_draw(w, *lines, .SHAPES | .CONTACTS | .AABBS | .TREE | .CENTERS);
    expect(lines.count > shapes_only + 20, "the extra layers add lines");
    for l: lines expect(l.color.a == 1 && !is_nan(l.a.x));

    // Islands: the box and the circle on it are one island, the others are alone.
    expect_equal(P2X.island_count(w), 3);
    found: [..] P2X.Body2D_Id;

    defer array_free(found);

    for i: 0..P2X.island_count(w) - 1 {
        found.count = 0;
        P2X.island_bodies(w, i, *found);
        if found[0] == a expect_equal(found.count, 2);
    }

    // A body that may not sleep stays awake forever.
    wide := P2X.add_body(w, .{ position = .{ 20, 0.5 } }, P2X.box_shape(0.5, 0.5), .{});
    insomniac := P2X.add_body(w, .{ position = .{ 22, 0.5 }, allow_sleep = false }, P2X.box_shape(0.5, 0.5));

    for 0..179 P2X.step(w);

    expect(!P2X.is_body_awake(w, wide) && P2X.is_body_awake(w, insomniac));
} @test

physics2d_destroying_support_wakes_what_rests_on_it :: (t: *Test) {
    w := P2X.create_world();

    defer P2X.close_world(w);
    p2x_floor(w);
    support := P2X.add_body(w, .{ position = .{ 0, 0.5 } }, P2X.box_shape(1, 0.5));
    top := P2X.add_body(w, .{ position = .{ 0, 1.5 } }, P2X.box_shape(0.5, 0.5));

    for 0..119 P2X.step(w);

    expect(!P2X.is_body_awake(w, top));

    P2X.destroy_body(w, support);
    expect(P2X.is_body_awake(w, top), "the box on top woke up");
    for 0..59 P2X.step(w);

    expect(abs(P2X.body_position(w, top).y - 0.5) < 0.03, "and fell to the floor");
} @test

physics2d_mixed_pile_stays_finite_and_contained :: (t: *Test) {
    w := P2X.create_world();

    defer P2X.close_world(w);

    // A bowl made of a chain, with a spinning kinematic paddle in the middle.
    bowl := Vec2.[.{ -8, 6 }, .{ -7, 1 }, .{ -5, 0 }, .{ 5, 0 }, .{ 7, 1 }, .{ 8, 6 }];

    P2X.add_body(w, .{ kind = .STATIC }, P2X.chain_shape(bowl));
    paddle := P2X.add_body(w, .{ kind = .KINEMATIC, position = .{ 0, 3 }, angular_velocity = 2 }, P2X.box_shape(1.5, 0.1));

    seed: u32 = 1234;
    count := 0;

    for i: 0..59 {
        // A cheap deterministic pseudo-random sequence.
        seed = seed * 1664525 + 1013904223;
        x := cast(float) (seed >> 8 & 0xffff) / 65535 * 10 - 5;

        seed = seed * 1664525 + 1013904223;
        y := 2 + cast(float) (seed >> 8 & 0xffff) / 65535 * 8;
        shape: P2X.Shape2D;

        if i % 4 == 0 {
            shape = P2X.circle_shape(0.3);
        } else if i % 4 == 1 {
            shape = P2X.box_shape(0.3, 0.2);
        } else if i % 4 == 2 {
            shape = P2X.capsule_shape(.{ -0.25, 0 }, .{ 0.25, 0 }, 0.15);
        } else {
            shape = P2X.polygon_shape(Vec2.[.{ -0.3, -0.2 }, .{ 0.3, -0.2 }, .{ 0.1, 0.3 }, .{ -0.2, 0.2 }]);
        }

        P2X.add_body(w, .{ position = .{ x, y }, angle = cast(float) i }, shape, .{ restitution = 0.2 });
        count += 1;
    }

    for step: 0..399 {
        P2X.step(w);

        if step % 50 == 0 {
            for i: 0..w.pos.count - 1 {
                p := w.pos[i];
                v := w.vel[i];
                expect(!is_nan(p.x) && !is_nan(p.y) && !is_nan(v.x) && !is_nan(v.y), "no NaNs");
            }
        }
    }

    for i: 0..w.pos.count - 1 {
        if w.kind[i] != .DYNAMIC continue;

        p := w.pos[i];
        expect(p.y > -0.5 && p.y < 12 && abs(p.x) < 8.5, "everything stayed in the bowl");
    }

    expect(w.stats.contacts > count, "the pile is in contact");
    expect(P2X.is_valid(w, paddle));
} @test
