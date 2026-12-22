#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";

// A 2D game with a static floor whose top is at y = 0.
game_2d :: () -> *Game, Entity {
    game := create_game(.{ window = false, threads = 0 });

    enable_physics_2d(game);
    floor := spawn_with(*game.world, Transform.{ position = Vec3.{ 0, -0.5, 0 } }, Rigid_Body_2D.{ kind = .STATIC },
                        Collider_2D.{ size = Vec2.{ 40, 1 } });

    return game, floor;
}

physics_bridge_2d_ball_falls_and_rests :: (t: *Test) {
    game, floor := game_2d();

    defer destroy_game(game);

    ball := spawn_with(*game.world, Transform.{ position = Vec3.{ 0, 3, 0 } }, Rigid_Body_2D.{ restitution = 0 },
                       Collider_2D.{ shape = .CIRCLE, radius = 0.5 });
    box := spawn_with(*game.world, Transform.{ position = Vec3.{ 3, 2, 0 } }, Rigid_Body_2D.{}, Collider_2D.{});

    for 1..240 tick(game, 1.0 / 60);

    y := get(*game.world, ball, Transform).position.y;

    expect(y > 0.45 && y < 0.56, tprint("ball rests at y = %", y));
    y = get(*game.world, box, Transform).position.y;
    expect(y > 0.45 && y < 0.56, tprint("box rests at y = %", y));
    expect(is_sleeping_2d(game, ball), "the ball did not sleep");
    expect_equal(physics_2d_stats(game).bodies, 3);
    _ = floor;
} @test

physics_bridge_2d_despawn_events_and_raycast :: (t: *Test) {
    game, floor := game_2d();

    defer destroy_game(game);

    ball := spawn_with(*game.world, Transform.{ position = Vec3.{ 0, 2, 0 } }, Rigid_Body_2D.{ restitution = 0 },
                       Collider_2D.{ shape = .CIRCLE });
    begun := false;

    for 1..120 {
        tick(game, 1.0 / 60);

        for collision_events_2d(game) {
            if it.kind == .BEGIN && ((it.a == ball && it.b == floor) || (it.a == floor && it.b == ball)) begun = true;
        }
    }

    expect(begun, "no BEGIN between the ball and the floor");

    hit := raycast_2d(game, Vec2.{ 5, 5 }, Vec2.{ 0, -10 });

    expect(hit.hit && hit.entity == floor);
    expect_near(hit.distance, 5, 0.001);

    found: [..] Entity;

    defer array_free(found);
    overlap_box_2d(game, Vec2.{ 0, 0.5 }, Vec2.{ 1, 1 }, *found);
    expect(found.count == 2); // the ball and the floor

    despawn(*game.world, ball);
    tick(game, 1.0 / 60);
    expect_equal(physics_2d_stats(game).bodies, 1);
} @test

physics_bridge_2d_games_agree_and_roll_back :: (t: *Test) {
    a, _ := game_2d();
    b, _ := game_2d();

    defer destroy_game(a);
    defer destroy_game(b);

    for 0..1 {
        game := ifx it == 0 then a else b;

        for i: 0..9 {
            spawn_with(*game.world, Transform.{ position = Vec3.{ cast(float) (i % 3) * 0.2, 1 + i * 1.2, 0 } },
                       Rigid_Body_2D.{ restitution = 0.2 },
                       Collider_2D.{ shape = ifx i % 2 == 0 then Collider_Shape_2D.BOX else Collider_Shape_2D.CIRCLE });
        }
    }

    for 1..120 {
        tick(a, 1.0 / 60);
        tick(b, 1.0 / 60);
        expect(physics_hash_2d(a) == physics_hash_2d(b), tprint("games diverged at frame %", a.time.frame));
    }

    saved: P2.State2D;

    defer P2.free_state(*saved);
    save_physics_2d(a, *saved);

    first: [..] u64;

    defer array_free(first);

    for 1..60 {
        tick(a, 1.0 / 60);
        array_add(*first, physics_hash_2d(a));
    }

    load_physics_2d(a, *saved);

    for 0..59 {
        tick(a, 1.0 / 60);
        expect(physics_hash_2d(a) == first[it], tprint("replay differs at step %", it));
    }
} @test

physics_bridge_2d_steady_state_does_not_allocate :: (t: *Test) {
    game, floor := game_2d();

    defer destroy_game(game);
    push_allocator(as_allocator(*game.memory.heap));

    for i: 0..9 {
        spawn_with(*game.world, Transform.{ position = Vec3.{ cast(float) (i % 3) * 0.2, 1 + i * 1.2, 0 } }, Rigid_Body_2D.{},
                   Collider_2D.{ shape = ifx i % 2 == 0 then Collider_Shape_2D.BOX else Collider_Shape_2D.CIRCLE });
    }

    for 1..300 tick(game, 1.0 / 60);

    for 1..30 {
        tick(game, 1.0 / 60);
        expect_equal(last_frame(*game.profiler).counters[Counter.ALLOCATIONS], 0);
    }

    _ = floor;
} @test

physics_bridge_2d_kinematic_and_teleport :: (t: *Test) {
    game, floor := game_2d();

    defer destroy_game(game);

    platform := spawn_with(*game.world, Transform.{ position = Vec3.{ 0, 0.5, 0 } }, Rigid_Body_2D.{ kind = .KINEMATIC },
                           Collider_2D.{ size = Vec2.{ 4, 0.2 } });
    box := spawn_with(*game.world, Transform.{ position = Vec3.{ 0, 1.1, 0 } }, Rigid_Body_2D.{ friction = 1 }, Collider_2D.{});

    for 1..30 tick(game, 1.0 / 60);

    for 1..120 {
        get(*game.world, platform, Transform).position.x += 0.01;
        tick(game, 1.0 / 60);
    }

    x := get(*game.world, box, Transform).position.x;

    expect(x > 0.8, tprint("box was carried to x = %", x));

    get(*game.world, box, Transform).position = Vec3.{ 10, 5, 0 };
    tick(game, 1.0 / 60);
    p := body_position_2d(game, box);

    expect(abs(p.x - 10) < 0.1 && p.y > 4.5, tprint("body at %", p)); // velocity is kept
    _ = floor;
} @test

physics_bridge_2d_bodies_that_go_together_end_each_contact_once :: (t: *Test) {
    game, floor := game_2d();

    defer destroy_game(game);
    boxes: [4] Entity;

    for *boxes it.* = spawn_with(*game.world, Transform.{ position = Vec3.{ it_index * 3.0, 0.5, 0 } }, Rigid_Body_2D.{}, Collider_2D.{});
    for 1..30 tick(game, 1.0 / 60);

    for 0..2 despawn(*game.world, boxes[it]);

    ends: [4] s64;

    for 1..5 {
        tick(game, 1.0 / 60);

        for event: collision_events_2d(game) {
            if event.kind != .END continue;
            for boxes if event.a == it || event.b == it ends[it_index] += 1;
        }
    }

    for ends expect_equal(it, ifx it_index < 3 then 1 else 0);

    _ = floor;
} @test
