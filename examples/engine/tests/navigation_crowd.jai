#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Navigation";

NAV_TEST_DT :: 1.0 / 60.0;

// A big open floor, 40 x 40, with a mesh on it.
nav_test_arena :: (scene: *Nav_Test_Scene) -> *Nav_Mesh {
    nav_test_floor(scene, 0, 0, 40, 40, 0);
    return bake_navmesh(nav_test_input(scene), .{});
}

// How far the agents' bodies overlap at worst: the most by which two are closer than their radii.
nav_test_overlap :: (crowd: *Nav_Crowd) -> float {
    worst: float = 0;

    for *a, i: crowd.agents {
        if !a.active continue;

        for *b, j: crowd.agents {
            if j <= i || !b.active continue;
            worst = max(worst, a.params.radius + b.params.radius - nav_test_flat(a.position, b.position));
        }
    }

    return worst;
}

// Whether every agent is over the mesh.
nav_test_on_mesh :: (crowd: *Nav_Crowd) -> bool {
    for *a: crowd.agents {
        if !a.active continue;
        if a.poly < 0 || !point_in_poly(crowd.mesh, a.poly, a.position.x, a.position.z) return false;
        if abs(a.position.y - poly_height(crowd.mesh, a.poly, a.position.x, a.position.z)) > 0.001 return false;
    }

    return true;
}

navigation_agent_walks_to_its_target_and_stops :: (t: *Test) {
    scene: Nav_Test_Scene;

    defer nav_test_free(*scene);
    mesh := nav_test_arena(*scene);

    defer close(mesh);

    crowd := create_crowd(mesh);

    defer close(crowd);

    agent := add_agent(crowd, .{ 5, 0, 5 }, .{ max_speed = 4 });

    expect(agent.index >= 0);
    expect(set_target(crowd, agent, .{ 30, 0, 25 }));
    a := get_agent(crowd, agent);

    expect(a.status == .PENDING);

    fastest: float = 0;
    steps := 0;

    while a.status != .ARRIVED && steps < 1200 {
        update_crowd(crowd, NAV_TEST_DT);
        steps += 1;
        fastest = max(fastest, sqrt(a.velocity.x * a.velocity.x + a.velocity.z * a.velocity.z));
        expect(nav_test_on_mesh(crowd), tprint("off the mesh at step %", steps));
    }

    expect(a.status == .ARRIVED, tprint("did not arrive in % steps", steps));
    expect(nav_test_flat(a.position, .{ 30, 0, 25 }) <= 0.16);
    expect(fastest <= 4.001, tprint("fastest %", fastest));
    expect(fastest > 3.5, "it reached its top speed");
    expect(steps > 200 && steps < 600, tprint("% steps", steps));

    // Once arrived it stays.
    before := a.position;

    for 1..60 update_crowd(crowd, NAV_TEST_DT);

    expect(approx_equal(a.position, before, 0.001));
    expect(a.status == .ARRIVED);
} @test

navigation_agent_slows_down_near_the_goal :: (t: *Test) {
    scene: Nav_Test_Scene;

    defer nav_test_free(*scene);
    mesh := nav_test_arena(*scene);

    defer close(mesh);

    crowd := create_crowd(mesh);

    defer close(crowd);

    agent := add_agent(crowd, .{ 5, 0, 20 }, .{ max_speed = 4 });

    set_target(crowd, agent, .{ 25, 0, 20 });
    a := get_agent(crowd, agent);

    slowest_near: float = 100;

    for 1..600 {
        update_crowd(crowd, NAV_TEST_DT);
        speed := sqrt(a.velocity.x * a.velocity.x + a.velocity.z * a.velocity.z);
        left := nav_test_flat(a.position, .{ 25, 0, 20 });
        if left < 0.5 && left > 0.3 slowest_near = min(slowest_near, speed);
    }

    expect(slowest_near < 2.4, tprint("speed %", slowest_near));
    expect(a.status == .ARRIVED);
} @test

navigation_agents_walk_around_walls_and_up_ramps :: (t: *Test) {
    scene: Nav_Test_Scene;

    defer nav_test_free(*scene);
    nav_test_floor(*scene, 0, 0, 20, 20, 0);
    nav_test_box(*scene, .{ 9.5, 0, 0 }, .{ 10.5, 3, 16 });
    nav_test_ramp(*scene, 20, 26, 0, 20, 0, 2);
    nav_test_floor(*scene, 26, 0, 36, 20, 2);
    mesh := bake_navmesh(nav_test_input(*scene), .{});

    defer close(mesh);

    crowd := create_crowd(mesh);

    defer close(crowd);

    agent := add_agent(crowd, .{ 3, 0, 5 }, .{});

    set_target(crowd, agent, .{ 33, 2, 5 });
    a := get_agent(crowd, agent);

    furthest_z: float = 0;

    for 1..1800 {
        update_crowd(crowd, NAV_TEST_DT);
        furthest_z = max(furthest_z, a.position.z);
        expect(nav_test_on_mesh(crowd));
        if a.status == .ARRIVED break;
    }

    expect(a.status == .ARRIVED);
    expect(furthest_z > 16.2, "went around the end of the wall");
    expect_near(a.position.y, 2, 0.12);
    expect(nav_test_flat(a.position, .{ 33, 2, 5 }) < 0.2);
} @test

navigation_moving_the_target_makes_a_new_path :: (t: *Test) {
    scene: Nav_Test_Scene;

    defer nav_test_free(*scene);
    mesh := nav_test_arena(*scene);

    defer close(mesh);

    crowd := create_crowd(mesh);

    defer close(crowd);

    agent := add_agent(crowd, .{ 5, 0, 5 }, .{});

    set_target(crowd, agent, .{ 35, 0, 5 });
    a := get_agent(crowd, agent);

    for 1..90 update_crowd(crowd, NAV_TEST_DT);

    expect(a.status == .MOVING && a.position.x > 7);

    // A small nudge keeps the path.
    last_poly := a.corridor[a.corridor.count - 1];
    corridor := a.corridor.count;

    set_target(crowd, agent, .{ 35, 0, 5.3 });
    expect(!a.need_path);
    expect_equal(a.corridor.count, corridor);
    expect_equal(a.corridor[a.corridor.count - 1], last_poly);

    // A move across the floor does not.
    expect(set_target(crowd, agent, .{ 8, 0, 35 }));
    expect(a.need_path);

    for 1..1500 {
        update_crowd(crowd, NAV_TEST_DT);
        if a.status == .ARRIVED break;
    }

    expect(a.status == .ARRIVED);
    expect(nav_test_flat(a.position, .{ 8, 0, 35 }) < 0.2);

    // A target off the mesh is refused, and the old one stays.
    expect(!set_target(crowd, agent, .{ 100, 0, 100 }));
    clear_target(crowd, agent);
    expect(a.status == .IDLE);
} @test

navigation_agents_crossing_do_not_overlap :: (t: *Test) {
    scene: Nav_Test_Scene;

    defer nav_test_free(*scene);
    mesh := nav_test_arena(*scene);

    defer close(mesh);

    crowd := create_crowd(mesh);

    defer close(crowd);

    // Head on, and across each other's way.
    a := add_agent(crowd, .{ 5, 0, 20 }, .{ radius = 0.4 });
    b := add_agent(crowd, .{ 35, 0, 20 }, .{ radius = 0.5 });
    c := add_agent(crowd, .{ 20, 0, 5 }, .{ radius = 0.4 });
    d := add_agent(crowd, .{ 20, 0, 35 }, .{ radius = 0.4 });

    set_target(crowd, a, .{ 35, 0, 20 });
    set_target(crowd, b, .{ 5, 0, 20 });
    set_target(crowd, c, .{ 20, 0, 35 });
    set_target(crowd, d, .{ 20, 0, 5 });

    worst: float = 0;
    closest: float = 100;

    for 1..1500 {
        update_crowd(crowd, NAV_TEST_DT);
        worst = max(worst, nav_test_overlap(crowd));
        closest = min(closest, nav_test_flat(get_agent(crowd, a).position, get_agent(crowd, b).position));
        expect(nav_test_on_mesh(crowd));
    }

    expect(worst < 0.06, tprint("agents overlapped by %", worst));
    expect(closest < 3, "they did pass each other");

    for id: Nav_Agent_Id.[a, b, c, d] {
        ag := get_agent(crowd, id);
        expect(ag.status == .ARRIVED, tprint("agent % is %", id.index, ag.status));
    }
} @test

navigation_a_ring_of_agents_swaps_places :: (t: *Test) {
    scene: Nav_Test_Scene;

    defer nav_test_free(*scene);
    mesh := nav_test_arena(*scene);

    defer close(mesh);

    crowd := create_crowd(mesh);

    defer close(crowd);

    count :: 16;
    ids: [count] Nav_Agent_Id;

    for i: 0..count - 1 {
        s, c := dsincos(cast(float) i * TAU / count);
        ids[i] = add_agent(crowd, .{ 20 + c * 10, 0, 20 + s * 10 }, .{});
        set_target(crowd, ids[i], .{ 20 - c * 10, 0, 20 - s * 10 });
    }

    worst: float = 0;

    for 1..2400 {
        update_crowd(crowd, NAV_TEST_DT);
        worst = max(worst, nav_test_overlap(crowd));
    }

    expect(worst < 0.15, tprint("agents overlapped by %", worst));

    arrived := 0;
    for id: ids if get_agent(crowd, id).status == .ARRIVED arrived += 1;

    expect(arrived >= count - 1, tprint("% of % arrived", arrived, count));
    expect(nav_test_on_mesh(crowd));
} @test

navigation_agents_avoid_obstacles :: (t: *Test) {
    scene: Nav_Test_Scene;

    defer nav_test_free(*scene);
    mesh := nav_test_arena(*scene);

    defer close(mesh);

    crowd := create_crowd(mesh);

    defer close(crowd);

    // A pillar and a wall of crates on the straight way from x = 5 to x = 35.
    pillar := add_obstacle(crowd, .{ shape = .CYLINDER, position = .{ 15, 0, 20 }, radius = 1, height = 3 });
    crate := add_obstacle(crowd, .{ shape = .BOX, position = .{ 25, 0, 20 }, half = .{ 0.5, 1.5 }, yaw = 0.5, height = 2 });

    expect(get_obstacle(crowd, pillar) != null);

    agent := add_agent(crowd, .{ 5, 0, 20 }, .{ radius = 0.4 });

    set_target(crowd, agent, .{ 35, 0, 20 });
    a := get_agent(crowd, agent);

    closest_pillar: float = 100;
    box_depth: float = 0;
    deviated: float = 0;

    for 1..1200 {
        update_crowd(crowd, NAV_TEST_DT);
        closest_pillar = min(closest_pillar, nav_test_flat(a.position, .{ 15, 0, 20 }) - 1 - 0.4);
        deviated = max(deviated, abs(a.position.z - 20));

        // How far the agent's circle reaches into the (turned) crate.
        s, c := dsincos(0.5);
        dx := a.position.x - 25;
        dz := a.position.z - 20;
        lx := dx * c + dz * s;
        lz := -dx * s + dz * c;
        inside := min(0.5 + 0.4 - abs(lx), 1.5 + 0.4 - abs(lz));

        box_depth = max(box_depth, inside);
        if a.status == .ARRIVED break;
    }

    expect(a.status == .ARRIVED);
    expect(closest_pillar > -0.05, tprint("went into the pillar by %", -closest_pillar));
    expect(box_depth < 0.05, tprint("went into the crate by %", box_depth));
    expect(deviated > 0.5, "it went round them");

    // A moved obstacle is a new obstacle; a removed one is gone.
    remove_obstacle(crowd, pillar);
    expect(get_obstacle(crowd, pillar) == null);
    expect(get_obstacle(crowd, crate) != null);
} @test

navigation_agents_cross_off_mesh_links :: (t: *Test) {
    scene: Nav_Test_Scene;

    defer nav_test_free(*scene);
    nav_test_floor(*scene, 0, 0, 10, 10, 0);
    nav_test_floor(*scene, 14, 0, 24, 10, 0);
    array_add(*scene.links, .{ start = .{ 9, 0, 5 }, end = .{ 15, 0, 5 } });
    mesh := bake_navmesh(nav_test_input(*scene), .{});

    defer close(mesh);

    crowd := create_crowd(mesh);

    defer close(crowd);

    agent := add_agent(crowd, .{ 3, 0, 5 }, .{});

    set_target(crowd, agent, .{ 20, 0, 5 });
    a := get_agent(crowd, agent);

    crossed := 0;
    highest: float = 0;

    for 1..900 {
        update_crowd(crowd, NAV_TEST_DT);

        if a.status == .OFF_MESH {
            crossed += 1;
            highest = max(highest, a.position.y);
        }

        if a.status == .ARRIVED break;
    }

    expect(a.status == .ARRIVED);
    expect(crossed > 10, tprint("% steps on the link", crossed));
    expect(highest > 0.05, "the jump arcs");
    expect(nav_test_flat(a.position, .{ 20, 0, 5 }) < 0.2);
    expect(nav_test_on_mesh(crowd));
} @test

navigation_unreachable_targets_end_as_unreachable :: (t: *Test) {
    scene: Nav_Test_Scene;

    defer nav_test_free(*scene);
    nav_test_floor(*scene, 0, 0, 10, 10, 0);
    nav_test_floor(*scene, 14, 0, 24, 10, 0);
    mesh := bake_navmesh(nav_test_input(*scene), .{});

    defer close(mesh);

    crowd := create_crowd(mesh);

    defer close(crowd);

    agent := add_agent(crowd, .{ 3, 0, 5 }, .{});

    set_target(crowd, agent, .{ 20, 0, 5 });
    a := get_agent(crowd, agent);

    for 1..900 {
        update_crowd(crowd, NAV_TEST_DT);
        if a.status == .UNREACHABLE break;
    }

    expect(a.status == .UNREACHABLE);
    expect(a.position.x > 8.5, tprint("got as far as %", a.position.x));
} @test

navigation_a_new_mesh_makes_agents_find_their_way_again :: (t: *Test) {
    scene: Nav_Test_Scene;

    defer nav_test_free(*scene);
    nav_test_floor(*scene, 0, 0, 40, 20, 0);
    mesh := bake_navmesh(nav_test_input(*scene), .{ tile_size = 40 });

    defer close(mesh);

    crowd := create_crowd(mesh);

    defer close(crowd);

    agent := add_agent(crowd, .{ 3, 0, 10 }, .{});

    set_target(crowd, agent, .{ 37, 0, 10 });
    a := get_agent(crowd, agent);

    for 1..60 update_crowd(crowd, NAV_TEST_DT);

    // A wall goes up across the way, with a gap at the far end.
    nav_test_box(*scene, .{ 19, 0, 0 }, .{ 21, 3, 16 });
    rebake_navmesh(mesh, nav_test_input(*scene), .{ min = .{ 18, 0, 0 }, max = .{ 22, 3, 16 } });

    for 1..2000 {
        update_crowd(crowd, NAV_TEST_DT);
        expect(nav_test_on_mesh(crowd));
        if a.status == .ARRIVED break;
    }

    expect(a.status == .ARRIVED);
    expect(nav_test_flat(a.position, .{ 37, 0, 10 }) < 0.2);
} @test

navigation_path_requests_are_shared_out :: (t: *Test) {
    scene: Nav_Test_Scene;

    defer nav_test_free(*scene);
    mesh := nav_test_arena(*scene);

    defer close(mesh);

    crowd := create_crowd(mesh, .{ max_path_requests = 4 });

    defer close(crowd);

    rng := Prng.{ state = 3 };

    for 1..40 {
        id := add_agent(crowd, .{ next_range(*rng, 2, 38), 0, next_range(*rng, 2, 38) }, .{});
        set_target(crowd, id, .{ next_range(*rng, 2, 38), 0, next_range(*rng, 2, 38) });
    }

    update_crowd(crowd, NAV_TEST_DT);
    expect_equal(crowd.stats.path_requests, 4);
    expect_equal(crowd.stats.waiting, 36);

    for 1..12 update_crowd(crowd, NAV_TEST_DT);

    expect_equal(crowd.stats.waiting, 0);

    moving := 0;
    for *a: crowd.agents if a.status == .MOVING moving += 1;

    expect_equal(moving, 40);
} @test

navigation_agent_handles_go_stale_safely :: (t: *Test) {
    scene: Nav_Test_Scene;

    defer nav_test_free(*scene);
    mesh := nav_test_arena(*scene);

    defer close(mesh);

    crowd := create_crowd(mesh);

    defer close(crowd);

    first := add_agent(crowd, .{ 5, 0, 5 }, .{});

    expect(get_agent(crowd, first) != null);
    remove_agent(crowd, first);
    expect(get_agent(crowd, first) == null);
    expect(!set_target(crowd, first, .{ 10, 0, 10 }));

    // The slot is reused, with a new generation.
    second := add_agent(crowd, .{ 8, 0, 8 }, .{});

    expect_equal(second.index, first.index);
    expect(second != first);
    expect(get_agent(crowd, first) == null && get_agent(crowd, second) != null);

    // Off the mesh: no agent.
    expect(add_agent(crowd, .{ 100, 0, 100 }, .{}).index < 0);
    expect(teleport_agent(crowd, second, .{ 30, 0, 30 }));
    expect(approx_equal(get_agent(crowd, second).position, .{ 30, 0, 30 }, 0.001));
} @test

navigation_crowd_updates_allocate_nothing_after_warming_up :: (t: *Test) {
    scene: Nav_Test_Scene;

    defer nav_test_free(*scene);
    mesh := nav_test_arena(*scene);

    defer close(mesh);

    crowd := create_crowd(mesh);

    defer close(crowd);

    rng := Prng.{ state = 11 };

    for 1..20 {
        id := add_agent(crowd, .{ next_range(*rng, 2, 38), 0, next_range(*rng, 2, 38) }, .{});
        set_target(crowd, id, .{ next_range(*rng, 2, 38), 0, next_range(*rng, 2, 38) });
    }

    for 1..120 update_crowd(crowd, NAV_TEST_DT);

    points := crowd.points.data;
    items := crowd.grid_items.data;
    nodes := crowd.query.nodes.data;
    corridors: [20] *s32;

    for *a, i: crowd.agents corridors[i] = a.corridor.data;

    // New targets mean new paths, with no new storage.
    for 1..20 for *a, i: crowd.agents {
        id := Nav_Agent_Id.{ cast(s32) i, a.generation };
        set_target(crowd, id, .{ next_range(*rng, 2, 38), 0, next_range(*rng, 2, 38) });
    }

    for 1..600 update_crowd(crowd, NAV_TEST_DT);

    expect(points == crowd.points.data && items == crowd.grid_items.data && nodes == crowd.query.nodes.data);
    for *a, i: crowd.agents expect(corridors[i] == a.corridor.data);
} @test

nav_test_run_crowd :: (seed: u64, steps: s64) -> u64 {
    scene: Nav_Test_Scene;

    defer nav_test_free(*scene);
    nav_test_floor(*scene, 0, 0, 30, 30, 0);
    nav_test_box(*scene, .{ 14, 0, 0 }, .{ 16, 3, 20 });
    nav_test_ramp(*scene, 30, 36, 0, 30, 0, 2);
    nav_test_floor(*scene, 36, 0, 46, 30, 2);
    array_add(*scene.links, .{ start = .{ 5, 0, 29 }, end = .{ 5, 0, 31 } });
    mesh := bake_navmesh(nav_test_input(*scene), .{ tile_size = 64 });

    defer close(mesh);

    crowd := create_crowd(mesh);

    defer close(crowd);
    add_obstacle(crowd, .{ shape = .CYLINDER, position = .{ 8, 0, 8 }, radius = 1.5 });

    rng := Prng.{ state = seed };
    filter: Nav_Filter;
    query := create_query(mesh);

    defer close(query);

    for 1..24 {
        p, _, found := random_point(query, *rng, *filter);
        if !found continue;

        id := add_agent(crowd, p, .{ radius = next_range(*rng, 0.3, 0.5), max_speed = next_range(*rng, 2, 4) });
        q, _, goal_found := random_point(query, *rng, *filter);

        if goal_found set_target(crowd, id, q);
    }

    h: u64 = 0xcbf29ce484222325;

    for step: 1..steps {
        update_crowd(crowd, NAV_TEST_DT);

        // Every so often an agent gets a new place to go.
        if step % 40 == 0 {
            i := cast(s32) next_int(*rng, 0, 23);
            q, _, found := random_point(query, *rng, *filter);
            if found set_target(crowd, .{ i, crowd.agents[i].generation }, q);
        }

        h = (h ^ crowd_hash(crowd)) * 0x100000001b3;
    }

    return h;
}

navigation_crowd_is_deterministic_over_600_steps :: (t: *Test) {
    a := nav_test_run_crowd(7, 600);
    b := nav_test_run_crowd(7, 600);
    c := nav_test_run_crowd(8, 600);

    expect_equal(a, b);
    expect(a != c, "another seed makes another crowd");
} @test
