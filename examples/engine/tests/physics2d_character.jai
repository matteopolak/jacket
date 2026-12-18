// Tests for the 2D platformer character controller.

#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
P2C :: #import,dir "../modules/Physics2D";

// A capsule character 0.6 tall between its cap centers, radius 0.3.
p2c_hero :: (position: Vec2) -> P2C.Character2D {
    return .{ shape = P2C.capsule_shape(.{ 0, -0.3 }, .{ 0, 0.3 }, 0.3), position = position };
}

// How far the character's lower cap center is from a line through the origin with unit normal `n`.
p2c_height_over_line :: (ch: P2C.Character2D, n: Vec2) -> float {
    return dot(ch.position + Vec2.{ 0, -0.3 }, n);
}

physics2d_character_lands_and_stands :: (t: *Test) {
    w := P2C.create_world();

    defer P2C.close_world(w);
    P2C.add_body(w, .{ kind = .STATIC, position = .{ 0, -0.5 } }, P2C.box_shape(20, 0.5));
    hero := p2c_hero(.{ 0, 3 });

    landed_at := -1;

    for step: 0..119 {
        P2C.move_character(w, *hero, .{ 0, -0.15 }, 1.0 / 60);
        if landed_at < 0 && hero.on_ground landed_at = step;
        if landed_at >= 0 expect(hero.on_ground, "stays grounded once landed");
    }

    expect(landed_at > 5, "falls for a while first");
    expect(abs(hero.position.y - (0.6 + hero.skin)) < 0.015, "rests on the surface, a skin above it");
    expect(abs(hero.ground_normal.y - 1) < 0.001);
    expect(hero.air_time == 0 && hero.ground_time > 1);
    expect(!hero.hit_wall && !hero.hit_ceiling);
} @test

physics2d_character_walks_slopes :: (t: *Test) {
    angle := radians(20.0);
    w := P2C.create_world();

    defer P2C.close_world(w);
    top := 20 * tan(angle);
    pts := Vec2.[.{ -30, 0 }, .{ 0, 0 }, .{ 20, top }];

    P2C.add_body(w, .{ kind = .STATIC }, P2C.chain_shape(pts));
    hero := p2c_hero(.{ -3, 0.7 });
    n := Vec2.{ -sin(angle), cos(angle) };

    for 0..199 {
        P2C.move_character(w, *hero, .{ 0.05, -0.1 }, 1.0 / 60);
        expect(hero.on_ground, "never loses the ground while walking on it");
    }

    expect(abs(hero.position.x - 7) < 0.2, "horizontal speed is kept up the slope");
    expect(abs(hero.ground_normal.x - n.x) < 0.01 && abs(hero.ground_normal.y - n.y) < 0.01, "ground normal is the slope's");
    d := p2c_height_over_line(hero, n);

    expect(abs(d - (0.3 + hero.skin)) < 0.03, "stays on the slope surface");

    // Walk back down: it sticks to the slope instead of hopping off.
    for 0..199 {
        P2C.move_character(w, *hero, .{ -0.05, -0.1 }, 1.0 / 60);
        expect(hero.on_ground, "sticks to the ground going downhill");
    }

    expect(abs(hero.position.x - -3) < 0.3);
} @test

physics2d_character_blocked_by_steep_slope_and_walls :: (t: *Test) {
    angle := radians(60.0);
    w := P2C.create_world();

    defer P2C.close_world(w);
    pts := Vec2.[.{ -30, 0 }, .{ 0, 0 }, .{ 10, 10 * tan(angle) }];

    P2C.add_body(w, .{ kind = .STATIC }, P2C.chain_shape(pts));
    hero := p2c_hero(.{ -3, 0.7 });

    for 0..199 P2C.move_character(w, *hero, .{ 0.05, -0.1 }, 1.0 / 60);

    expect(hero.position.x < 0.5, "a 60 degree slope is too steep to climb");
    expect(hero.hit_wall, "it reports pushing into a wall");
    expect(hero.on_ground, "while standing on the flat part");
    expect(hero.position.y < 1, "and did not climb");

    // A vertical wall: moving diagonally slides along it.
    w2 := P2C.create_world();

    defer P2C.close_world(w2);
    P2C.add_body(w2, .{ kind = .STATIC, position = .{ 5, 0 } }, P2C.box_shape(0.5, 50));
    flier := p2c_hero(.{ 0, 0 });
    for 0..59 P2C.move_character(w2, *flier, .{ 0.2, 0.1 });

    expect(flier.position.x < 4.5 - 0.3 + 0.001 && flier.position.x > 4.1, "stopped at the wall");
    expect(abs(flier.position.y - 6) < 0.05, "kept its vertical motion, sliding along the wall");
    expect(flier.hit_wall);

    // A ceiling stops upward motion.
    w3 := P2C.create_world();

    defer P2C.close_world(w3);
    P2C.add_body(w3, .{ kind = .STATIC, position = .{ 0, 3.5 } }, P2C.box_shape(10, 0.5));
    jumper := p2c_hero(.{ 0, 1 });
    for 0..29 P2C.move_character(w3, *jumper, .{ 0, 0.2 });

    expect(jumper.hit_ceiling && jumper.position.y < 3 - 0.6 + 0.001);
} @test

physics2d_character_one_way_platform :: (t: *Test) {
    w := P2C.create_world();

    defer P2C.close_world(w);
    platform := P2C.add_body(w, .{ kind = .STATIC, position = .{ 0, 3 } }, P2C.box_shape(2, 0.1), .{ one_way = true });
    hero := p2c_hero(.{ 0, 1 });

    // Jumping up from below passes through the platform.
    for 0..14 P2C.move_character(w, *hero, .{ 0, 0.3 });

    expect(hero.position.y > 4, "went up through the platform");

    // Coming down lands on top of it.
    for 0..59 P2C.move_character(w, *hero, .{ 0, -0.2 }, 1.0 / 60);

    expect(hero.on_ground && hero.ground_body == platform, "standing on the platform");
    expect(abs(hero.position.y - (3.1 + 0.6 + hero.skin)) < 0.02, "at the platform's top surface");

    // Walking sideways off the end drops it.
    for 0..59 P2C.move_character(w, *hero, .{ 0.1, -0.2 }, 1.0 / 60);

    expect(!hero.on_ground || hero.position.y < 3, "walked off and fell");
    expect(hero.position.x > 2);
} @test

physics2d_character_coyote_time_and_moving_ground :: (t: *Test) {
    w := P2C.create_world();

    defer P2C.close_world(w);
    P2C.add_body(w, .{ kind = .STATIC, position = .{ 0, -0.5 } }, P2C.box_shape(5, 0.5));
    hero := p2c_hero(.{ 0, 0.7 });
    for 0..9 P2C.move_character(w, *hero, .{ 0.1, -0.1 }, 1.0 / 60);

    expect(hero.on_ground && hero.air_time == 0);

    // Past the ledge the character is airborne and the air time grows by `dt` each frame.
    first_air := -1;

    for step: 0..49 {
        P2C.move_character(w, *hero, .{ 0.1, -0.1 }, 1.0 / 60);
        if first_air < 0 && !hero.on_ground first_air = step;
    }

    expect(first_air >= 0 && !hero.on_ground, "walked off the ledge");
    expect(abs(hero.air_time - cast(float) (50 - first_air) / 60) < 0.001, "air time counts the frames since leaving the ground");

    // Riding a kinematic platform reports it as the ground.
    mover := P2C.add_body(w, .{ kind = .KINEMATIC, position = .{ 20, -0.25 } }, P2C.box_shape(2, 0.25));
    rider := p2c_hero(.{ 20, 0.4 });

    P2C.move_character(w, *rider, .{ 0, -0.1 });
    expect(rider.on_ground && rider.ground_body == mover);
} @test
