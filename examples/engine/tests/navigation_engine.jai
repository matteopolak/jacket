#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";

// A game with navigation and a static floor, 40 x 40, top at y = 0.
nav_engine_game :: () -> *Game {
    game := create_game(.{ window = false, threads = 0 });
    enable_navigation(game);
    spawn_with(*game.world, Transform.{ position = Vec3.{ 0, -0.5, 0 } }, Collider.{ size = Vec3.{ 40, 1, 40 } });
    return game;
}

// A tall static wall; `solid` keeps its top from being walkable.
nav_engine_wall :: (game: *Game, position: Vec3, size: Vec3) -> Entity {
    return spawn_with(*game.world, Transform.{ position = position }, Collider.{ size = size }, Nav_Surface.{ area = 0 });
}

navigation_engine_bakes_static_colliders :: (t: *Test) {
    game := nav_engine_game();

    defer destroy_game(game);

    stats := bake_navmesh(game);

    expect(stats.polygons > 0, "no polygons");
    expect(navmesh(game) != null);
    expect_equal(navigation_stats(game).polygons, stats.polygons);

    point, found := nearest_nav_point(game, Vec3.{ 3, 0.2, 3 });

    expect(found);
    expect_near(point.y, 0, 0.2);
} @test

navigation_engine_ignores_dynamic_bodies :: (t: *Test) {
    game := nav_engine_game();

    defer destroy_game(game);

    spawn_with(*game.world, Transform.{ position = Vec3.{ 0, 10, 0 } }, Rigid_Body.{}, Collider.{ size = Vec3.{ 8, 1, 8 } });
    bake_navmesh(game);

    _, found := nearest_nav_point(game, Vec3.{ 0, 10, 0 }, Vec3.{ 1, 1, 1 });

    expect(!found, "a dynamic body was baked");
} @test

navigation_engine_agent_walks_to_destination :: (t: *Test) {
    game := nav_engine_game();

    defer destroy_game(game);

    agent := spawn_with(*game.world, Transform.{ position = Vec3.{ -10, 0, 0 } }, Nav_Agent.{});

    expect(set_destination(game, agent, Vec3.{ 10, 0, 0 }));

    for 1..900 tick(game, 1.0 / 60);

    position := get(*game.world, agent, Transform).position;

    expect(distance(position, Vec3.{ 10, 0, 0 }) < 0.5, tprint("agent stopped at %", position));
    expect(has_arrived(game, agent));
} @test

navigation_engine_agent_goes_around_a_wall :: (t: *Test) {
    game := nav_engine_game();

    defer destroy_game(game);

    nav_engine_wall(game, Vec3.{ 0, 1, 0 }, Vec3.{ 1, 2, 24 });
    agent := spawn_with(*game.world, Transform.{ position = Vec3.{ -8, 0, 0 } }, Nav_Agent.{});

    set_destination(game, agent, Vec3.{ 8, 0, 0 });

    crossed_wall := false;

    for 1..1800 {
        tick(game, 1.0 / 60);
        p := get(*game.world, agent, Transform).position;
        if abs(p.x) < 0.5 && abs(p.z) < 11 crossed_wall = true;
    }

    p := get(*game.world, agent, Transform).position;

    expect(!crossed_wall, "the agent went through the wall");
    expect(distance(p, Vec3.{ 8, 0, 0 }) < 0.6, tprint("agent stopped at %", p));
} @test

navigation_engine_find_path_and_random_points :: (t: *Test) {
    game := nav_engine_game();

    defer destroy_game(game);
    bake_navmesh(game);

    path: [..] Vec3;

    defer array_free(path);
    status := find_nav_path(game, Vec3.{ -10, 0, -10 }, Vec3.{ 10, 0, 10 }, *path);

    expect(status == .COMPLETE);
    expect(path.count >= 2);

    for 1..20 {
        point, ok := random_nav_point(game);
        expect(ok);
        expect(abs(point.x) < 20 && abs(point.z) < 20);
    }
} @test

navigation_engine_obstacle_blocks_agents :: (t: *Test) {
    game := nav_engine_game();

    defer destroy_game(game);
    bake_navmesh(game);

    spawn_with(*game.world, Transform.{ position = Vec3.{ 0, 1, 0 } }, Nav_Obstacle.{ radius = 1.5 });
    agent := spawn_with(*game.world, Transform.{ position = Vec3.{ -8, 0, 0 } }, Nav_Agent.{});

    set_destination(game, agent, Vec3.{ 8, 0, 0 });

    closest: float = 100;

    for 1..1200 {
        tick(game, 1.0 / 60);
        p := get(*game.world, agent, Transform).position;
        closest = min(closest, distance(Vec3.{ p.x, 0, p.z }, Vec3.ZERO));
    }

    expect(closest > 1.5, tprint("the agent came within % of the obstacle's center", closest));
    expect(has_arrived(game, agent));
} @test

navigation_engine_carving_obstacle_cuts_the_mesh :: (t: *Test) {
    game := nav_engine_game();

    defer destroy_game(game);
    bake_navmesh(game);

    _, found := nearest_nav_point(game, Vec3.{ 0, 0, 0 }, Vec3.{ 0.1, 1, 0.1 });

    expect(found);

    spawn_with(*game.world, Transform.{ position = Vec3.{ 0, 1, 0 } }, Nav_Obstacle.{ shape = .BOX, size = Vec3.{ 4, 2, 4 }, carve = true });
    for 1..60 tick(game, 1.0 / 60);

    _, found = nearest_nav_point(game, Vec3.{ 0, 0, 0 }, Vec3.{ 0.1, 1, 0.1 });
    expect(!found, "the carved area is still walkable");
} @test

navigation_engine_off_mesh_link_is_crossed :: (t: *Test) {
    game := nav_engine_game();

    defer destroy_game(game);

    nav_engine_wall(game, Vec3.{ 0, 1, 0 }, Vec3.{ 1, 2, 40 });
    spawn_with(*game.world, Transform.{ position = Vec3.{ -2, 0, 0 } }, Nav_Link.{ end = Vec3.{ 2, 0, 0 } });
    bake_navmesh(game);

    agent := spawn_with(*game.world, Transform.{ position = Vec3.{ -8, 0, 0 } }, Nav_Agent.{});

    set_destination(game, agent, Vec3.{ 8, 0, 0 });
    for 1..900 tick(game, 1.0 / 60);

    p := get(*game.world, agent, Transform).position;

    expect(distance(p, Vec3.{ 8, 0, 0 }) < 0.6, tprint("agent stopped at %", p));
} @test

navigation_engine_character_controller_is_driven :: (t: *Test) {
    game := nav_engine_game();

    defer destroy_game(game);
    enable_physics(game);
    spawn_with(*game.world, Transform.{ position = Vec3.{ 0, -0.5, 0 } }, Rigid_Body.{ kind = .STATIC }, Collider.{ size = Vec3.{ 40, 1, 40 } });

    // A character: its origin is its middle, 0.9 above the floor.
    body := spawn_with(*game.world, Transform.{ position = Vec3.{ -8, 0.9, 0 } }, Character_Controller.{}, Nav_Agent.{});

    set_destination(game, body, Vec3.{ 8, 0, 0 });
    for 1..900 tick(game, 1.0 / 60);

    p := get(*game.world, body, Transform).position;

    expect(distance(Vec3.{ p.x, 0, p.z }, Vec3.{ 8, 0, 0 }) < 0.8, tprint("character stopped at %", p));
} @test

navigation_engine_saves_and_loads_the_mesh :: (t: *Test) {
    game := nav_engine_game();

    defer destroy_game(game);
    bake_navmesh(game);

    bytes: [..] u8;

    defer array_free(bytes);
    save_navmesh_data(game, *bytes);
    expect(bytes.count > 0);

    other := nav_engine_game();

    defer destroy_game(other);
    expect(load_navmesh_data(other, bytes));
    expect_equal(navmesh(other).polys.count, navmesh(game).polys.count);

    bytes[bytes.count / 2] ^= 0xFF;
    bytes.count -= 3;
    expect(!load_navmesh_data(other, bytes), "damaged data was accepted");
} @test

navigation_engine_agents_are_removed_with_their_entities :: (t: *Test) {
    game := nav_engine_game();

    defer destroy_game(game);
    bake_navmesh(game);

    agent := spawn_with(*game.world, Transform.{ position = Vec3.{ 0, 0, 0 } }, Nav_Agent.{});

    tick(game, 1.0 / 60);
    expect_equal(crowd_stats(game).agents, 1);

    despawn(*game.world, agent);
    tick(game, 1.0 / 60);
    expect_equal(crowd_stats(game).agents, 0);
} @test

navigation_engine_raycast_finds_the_ground_and_debug_draws :: (t: *Test) {
    game := nav_engine_game();

    defer destroy_game(game);
    bake_navmesh(game);

    point, hit := raycast_navmesh(game, Vec3.{ 3, 10, 4 }, Vec3.{ 0, -2, 0 });

    expect(hit);
    expect_near(point.x, 3, 0.01);
    expect_near(point.y, 0, 0.2);
    expect_near(point.z, 4, 0.01);

    _, hit = raycast_navmesh(game, Vec3.{ 100, 10, 4 }, Vec3.{ 0, -1, 0 });
    expect(!hit, "a ray beside the mesh hit it");

    draw_navigation(game, .POLYGONS | .BOUNDARIES);
    expect(game.debug.lines.count > 0, "nothing was drawn");

    agent := spawn_with(*game.world, Transform.{}, Nav_Agent.{});

    set_destination(game, agent, Vec3.{ 5, 0, 5 });
    clear_destination(game, agent);
    expect(!get(*game.world, agent, Nav_Agent).has_destination);
} @test

navigation_engine_a_tilted_ramp_box_meets_a_platform :: (t: *Test) {
    game := nav_engine_game();

    defer destroy_game(game);

    // A platform 1 m high and a thin box tilted up to its edge, whose end pokes into it.
    spawn_with(*game.world, Transform.{ position = Vec3.{ 14, 0.5, -10 } }, Collider.{ size = Vec3.{ 8, 1, 8 } });
    angle := datan2(1.0, 6.0);
    middle := Vec3.{ 7, 0.5, -10 } - Vec3.{ -dsin(angle), dcos(angle), 0 } * 0.2;

    spawn_with(*game.world, Transform.{ position = middle, rotation = quat_axis_angle(Vec3.{ 0, 0, 1 }, angle) },
               Collider.{ size = Vec3.{ sqrt(37.0), 0.4, 3 } });
    bake_navmesh(game);

    path: [..] Vec3;

    defer array_free(path);
    status := find_nav_path(game, Vec3.{ 0, 0, -10 }, Vec3.{ 14, 1, -10 }, *path);

    expect(status == .COMPLETE, "the ramp does not lead onto the platform");
} @test
