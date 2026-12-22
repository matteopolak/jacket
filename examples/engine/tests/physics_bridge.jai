#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";

// A game with physics, a static floor (top at y = 0) and nothing else.
bridge_game :: () -> *Game, Entity {
    game := create_game(.{ window = false, threads = 0 });

    enable_physics(game);
    floor := spawn_with(*game.world, Transform.{ position = Vec3.{ 0, -0.5, 0 } }, Rigid_Body.{ kind = .STATIC },
                        Collider.{ size = Vec3.{ 40, 1, 40 } });

    return game, floor;
}

physics_bridge_ball_falls_and_rests_on_the_floor :: (t: *Test) {
    game, floor := bridge_game();

    defer destroy_game(game);

    ball := spawn_with(*game.world, Transform.{ position = Vec3.{ 0, 3, 0 } }, Rigid_Body.{ restitution = 0 },
                       Collider.{ shape = .SPHERE, radius = 0.5 });

    for 1..240 tick(game, 1.0 / 60);

    y := get(*game.world, ball, Transform).position.y;

    expect(y > 0.45 && y < 0.55, tprint("ball rests at y = %", y));
    expect(is_sleeping(game, ball), "the resting ball did not sleep");
    expect(get(*game.world, ball, Rigid_Body).handle != 0);
    expect_equal(physics_stats(game).bodies, 2);
    _ = floor;
} @test

physics_bridge_despawning_removes_the_body :: (t: *Test) {
    game, floor := bridge_game();

    defer destroy_game(game);

    box := spawn_with(*game.world, Transform.{ position = Vec3.{ 0, 2, 0 } }, Rigid_Body.{}, Collider.{});

    tick(game, 1.0 / 60);
    expect_equal(physics_stats(game).bodies, 2);

    despawn(*game.world, box);
    tick(game, 1.0 / 60);
    expect_equal(physics_stats(game).bodies, 1);

    // Taking a component away does the same.
    sphere := spawn_with(*game.world, Transform.{ position = Vec3.{ 0, 2, 0 } }, Rigid_Body.{}, Collider.{ shape = .SPHERE });

    tick(game, 1.0 / 60);
    expect_equal(physics_stats(game).bodies, 2);
    remove_component(*game.world, sphere, Rigid_Body);
    tick(game, 1.0 / 60);
    expect_equal(physics_stats(game).bodies, 1);
    _ = floor;
} @test

Seen :: struct {
    begins: s64;
    enters: s64;
    exits: s64;
    ball_and_floor: bool;
}

physics_bridge_events_reach_gameplay :: (t: *Test) {
    game, floor := bridge_game();

    defer destroy_game(game);

    ball := spawn_with(*game.world, Transform.{ position = Vec3.{ 0, 2, 0 } }, Rigid_Body.{ restitution = 0 },
                       Collider.{ shape = .SPHERE, radius = 0.5 });
    zone := spawn_with(*game.world, Transform.{ position = Vec3.{ 0, 1.2, 0 } }, Rigid_Body.{ kind = .STATIC, sensor = true },
                       Collider.{ size = Vec3.{ 4, 0.2, 4 } });

    seen: Seen;

    for 1..180 {
        tick(game, 1.0 / 60);

        for collision_events(game) {
            if it.kind == .BEGIN {
                seen.begins += 1;
                if (it.a == ball && it.b == floor) || (it.a == floor && it.b == ball) seen.ball_and_floor = true;
            } else if it.kind == .TRIGGER_ENTER {
                seen.enters += 1;
                expect(it.a == zone || it.b == zone);
            } else if it.kind == .TRIGGER_EXIT {
                seen.exits += 1;
            }
        }
    }

    expect(seen.ball_and_floor, "no BEGIN between the ball and the floor");
    expect_equal(seen.enters, 1);
    expect_equal(seen.exits, 1);
} @test

physics_bridge_raycast_and_queries_find_entities :: (t: *Test) {
    game, floor := bridge_game();

    defer destroy_game(game);

    box := spawn_with(*game.world, Transform.{ position = Vec3.{ 5, 1, 0 } }, Rigid_Body.{ kind = .STATIC }, Collider.{});

    spawn_with(*game.world, Transform.{ position = Vec3.{ 8, 1, 0 } }, Rigid_Body.{ kind = .STATIC }, Collider.{});
    tick(game, 1.0 / 60);

    hit := raycast(game, Vec3.{ 0, 5, 0 }, Vec3.{ 0, -2, 0 }, 100);

    expect(hit.hit && hit.entity == floor);
    expect_near(hit.distance, 5, 0.001);
    expect_near(hit.normal.y, 1, 0.001);

    hit = raycast(game, Vec3.{ 0, 1, 0 }, Vec3.{ 1, 0, 0 }, 100);
    expect(hit.hit && hit.entity == box);
    expect_near(hit.point.x, 4.5, 0.001);

    // Ignoring and masks.
    hit = raycast(game, Vec3.{ 0, 1, 0 }, Vec3.{ 1, 0, 0 }, 100, .{ ignore = box });
    expect(hit.hit && hit.entity != box && hit.point.x > 7);
    hit = raycast(game, Vec3.{ 0, 1, 0 }, Vec3.{ 1, 0, 0 }, 100, .{ mask = 2 });
    expect(!hit.hit);

    all: [..] Physics_Hit;

    defer array_free(all);
    raycast_all(game, Vec3.{ -10, 1, 0 }, Vec3.{ 1, 0, 0 }, 100, *all);
    expect(all.count == 2 && all[0].entity == box && all[0].distance < all[1].distance);

    found: [..] Entity;

    defer array_free(found);
    overlap(game, .{ shape = .SPHERE, radius = 0.8 }, .{ position = Vec3.{ 5, 1, 0 } }, *found);
    expect(found.count == 1 && found[0] == box, tprint("found % (scratch %)", found.count, physics(game).scratch.count));

    swept := shape_cast(game, .{ shape = .SPHERE, radius = 0.25 }, .{ position = Vec3.{ 0, 3, 0 } }, Vec3.{ 0, -1, 0 }, 10);

    expect(swept.hit && swept.entity == floor);
    expect_near(swept.distance, 2.75, 0.01);
} @test

// Builds a scene of a few boxes and spheres.
build_bridge_scene :: (game: *Game) {
    for i: 0..11 {
        shape := ifx i % 2 == 0 then Collider_Shape.BOX else Collider_Shape.SPHERE;
        spawn_with(*game.world, Transform.{ position = Vec3.{ cast(float) (i % 3) * 0.3, 1 + i * 1.1, cast(float) (i % 2) * 0.2 } },
                   Rigid_Body.{ restitution = 0.2 }, Collider.{ shape = shape, radius = 0.5 });
    }
}

physics_bridge_two_games_stay_identical_and_roll_back :: (t: *Test) {
    a, _ := bridge_game();
    b, _ := bridge_game();

    defer destroy_game(a);
    defer destroy_game(b);
    build_bridge_scene(a);
    build_bridge_scene(b);

    for 1..120 {
        tick(a, 1.0 / 60);
        tick(b, 1.0 / 60);
        expect(physics_hash(a) == physics_hash(b), tprint("games diverged at frame %", a.time.frame));
    }

    // Roll back: save, run on, load, run again, and the hashes repeat.
    saved: [..] u8;

    defer array_free(saved);
    save_physics(a, *saved);
    first: [..] u64;

    defer array_free(first);

    for 1..60 {
        tick(a, 1.0 / 60);
        array_add(*first, physics_hash(a));
    }

    expect(load_physics(a, saved));

    for 0..59 {
        tick(a, 1.0 / 60);
        expect(physics_hash(a) == first[it], tprint("replay differs at step %", it));
    }
} @test

physics_bridge_steady_state_does_not_allocate :: (t: *Test) {
    game, floor := bridge_game();

    defer destroy_game(game);
    push_allocator(as_allocator(*game.memory.heap));

    build_bridge_scene(game);
    for 1..300 tick(game, 1.0 / 60); // warm up and settle

    for 1..30 {
        tick(game, 1.0 / 60);
        frame := last_frame(*game.profiler);
        expect_equal(frame.counters[Counter.ALLOCATIONS], 0);
    }

    expect_equal(physics_stats(game).allocations_this_step, 0);
    _ = floor;
} @test

physics_bridge_kinematic_platform_carries_a_box :: (t: *Test) {
    game, floor := bridge_game();

    defer destroy_game(game);

    platform := spawn_with(*game.world, Transform.{ position = Vec3.{ 0, 0.5, 0 } }, Rigid_Body.{ kind = .KINEMATIC },
                           Collider.{ size = Vec3.{ 4, 0.2, 4 } });
    box := spawn_with(*game.world, Transform.{ position = Vec3.{ 0, 1.1, 0 } }, Rigid_Body.{ friction = 1 }, Collider.{});

    for 1..30 tick(game, 1.0 / 60);

    for 1..120 {
        get(*game.world, platform, Transform).position.x += 0.01;
        tick(game, 1.0 / 60);
    }

    x := get(*game.world, box, Transform).position.x;

    expect(x > 0.8, tprint("box was carried to x = %", x));
    _ = floor;
} @test

physics_bridge_teleporting_moves_the_body :: (t: *Test) {
    game, floor := bridge_game();

    defer destroy_game(game);
    ball := spawn_with(*game.world, Transform.{ position = Vec3.{ 0, 3, 0 } }, Rigid_Body.{}, Collider.{ shape = .SPHERE });

    for 1..10 tick(game, 1.0 / 60);

    get(*game.world, ball, Transform).position = Vec3.{ 10, 5, 0 };
    tick(game, 1.0 / 60);
    p := body_position(game, ball);

    expect(abs(p.x - 10) < 0.01 && p.y > 4.5, tprint("body at %", p));
    _ = floor;
} @test

physics_bridge_character_walks_steps_and_stands :: (t: *Test) {
    game, floor := bridge_game();

    defer destroy_game(game);

    spawn_with(*game.world, Transform.{ position = Vec3.{ 3, 0.15, 0 } }, Rigid_Body.{ kind = .STATIC },
               Collider.{ size = Vec3.{ 2, 0.3, 4 } }); // a low step
    hero := spawn_with(*game.world, Transform.{ position = Vec3.{ 0, 1.2, 0 } }, Character_Controller.{});

    for 1..60 tick(game, 1.0 / 60);

    cc := get(*game.world, hero, Character_Controller);

    expect(cc.grounded, "the character did not land");
    y := get(*game.world, hero, Transform).position.y;

    expect(y > 0.85 && y < 0.95, tprint("standing at y = %", y));

    cc.desired = Vec3.{ 2, 0, 0 };
    for 1..120 tick(game, 1.0 / 60);

    x := get(*game.world, hero, Transform).position.x;

    y = get(*game.world, hero, Transform).position.y;
    expect(x > 3.5, tprint("walked to x = %", x));
    expect(y > 1.15, tprint("stepped up to y = %", y));

    cc.desired = .{};
    jump(game, hero, 5);
    peak := y;

    for 1..60 {
        tick(game, 1.0 / 60);
        peak = max(peak, get(*game.world, hero, Transform).position.y);
    }

    expect(peak > y + 0.8, tprint("jumped %", peak - y));
    _ = floor;
} @test

physics_bridge_editor_settings_are_reflected :: (t: *Test) {
    game, floor := bridge_game();

    defer destroy_game(game);

    settings := physics_settings(game);

    expect(settings != null);
    info := cast(*Type_Info_Struct) type_info(Phys.Physics_Settings);
    sliders := 0;

    for *info.members {
        low, high, ok := member_range(it);
        if ok {
            sliders += 1;
            expect(low < high);
        }
    }

    expect(sliders >= 15, tprint("only % sliders", sliders));

    // A changed gravity takes effect on the next step.
    ball := spawn_with(*game.world, Transform.{ position = Vec3.{ 0, 20, 0 } }, Rigid_Body.{ gravity_scale = 1 },
                       Collider.{ shape = .SPHERE });

    settings.gravity = Vec3.{ 0, -2, 0 };
    for 1..60 tick(game, 1.0 / 60);

    v := linear_velocity(game, ball);

    expect(v.y > -2.2 && v.y < -1.7, tprint("fell at %", v.y));

    // Debug lines come out when asked for.
    service := physics(game);
    service.debug_flags = .SHAPES | .CONTACTS;
    add_system(game, "probe", .RENDER, (g: *Game) {
        g.user_data = cast(*void) g.debug.lines.count;
    });
    tick(game, 1.0 / 60);
    expect(cast(s64) game.user_data > 20, tprint("% debug lines", cast(s64) game.user_data));
    _ = floor;
} @test

physics_bridge_bodies_that_go_together_end_each_contact_once :: (t: *Test) {
    game, floor := bridge_game();

    defer destroy_game(game);
    boxes: [4] Entity;

    for *boxes it.* = spawn_with(*game.world, Transform.{ position = Vec3.{ it_index * 3.0, 0.5, 0 } }, Rigid_Body.{}, Collider.{});
    for 1..30 tick(game, 1.0 / 60);

    for 0..2 despawn(*game.world, boxes[it]);

    ends: [4] s64;

    for 1..5 {
        tick(game, 1.0 / 60);

        for event: collision_events(game) {
            if event.kind != .END continue;
            for boxes if event.a == it || event.b == it ends[it_index] += 1;
        }
    }

    for ends expect_equal(it, ifx it_index < 3 then 1 else 0);

    _ = floor;
} @test
