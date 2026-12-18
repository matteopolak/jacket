#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Navigation";

// A 20 x 20 floor with a wall across the middle (x = 10) that leaves a gap at the far end (z > 16).
nav_test_walled_floor :: (scene: *Nav_Test_Scene) {
    nav_test_floor(scene, 0, 0, 20, 20, 0);
    nav_test_box(scene, .{ 9.5, 0, 0 }, .{ 10.5, 3, 16 });
}

navigation_path_goes_around_a_wall :: (t: *Test) {
    scene: Nav_Test_Scene;

    defer nav_test_free(*scene);
    nav_test_walled_floor(*scene);
    mesh := bake_navmesh(nav_test_input(*scene), .{});

    defer close(mesh);

    points: [..] Vec3;

    defer array_free(points);
    expect(nav_test_path(mesh, .{ 2, 0, 8 }, .{ 18, 0, 8 }, *points) == .COMPLETE);
    expect(points.count >= 3);

    // It bends around the end of the wall, keeping the agent's radius from it.
    bend_z: float = 0;
    for points bend_z = max(bend_z, it.z);

    expect(bend_z >= 16.4 && bend_z < 17.5, tprint("bend at z = %", bend_z));
    expect(nav_test_length(points) > 23.5 && nav_test_length(points) < 24.6, tprint("length %", nav_test_length(points)));

    // And back the other way: about the same (the corridors found may differ a little).
    back: [..] Vec3;

    defer array_free(back);
    expect(nav_test_path(mesh, .{ 18, 0, 8 }, .{ 2, 0, 8 }, *back) == .COMPLETE);
    expect(abs(nav_test_length(back) - nav_test_length(points)) < 1.2);

    // Every stretch of it is on the mesh.
    query := create_query(mesh);

    defer close(query);

    for i: 1..points.count - 1 {
        for step: 0..10 {
            p := mix(points[i - 1], points[i], cast(float) step / 10);
            poly := nearest_poly(mesh, p, .{ 0.05, 0.5, 0.05 });
            expect(poly >= 0, tprint("off the mesh at %", p));
        }
    }
} @test

navigation_path_around_a_wall_turns_both_ways :: (t: *Test) {
    // The same wall mirrored in z: the gap is at the near end instead.
    scene: Nav_Test_Scene;

    defer nav_test_free(*scene);
    nav_test_floor(*scene, 0, 0, 20, 20, 0);
    nav_test_box(*scene, .{ 9.5, 0, 4 }, .{ 10.5, 3, 20 });
    mesh := bake_navmesh(nav_test_input(*scene), .{});

    defer close(mesh);

    points: [..] Vec3;

    defer array_free(points);
    expect(nav_test_path(mesh, .{ 2, 0, 12 }, .{ 18, 0, 12 }, *points) == .COMPLETE);

    bend_z: float = 100;
    for points bend_z = min(bend_z, it.z);

    expect(bend_z <= 3.6 && bend_z > 2.5, tprint("bend at z = %", bend_z));
} @test

navigation_path_goes_around_a_hole :: (t: *Test) {
    scene: Nav_Test_Scene;

    defer nav_test_free(*scene);

    // A floor of four slabs with a hole between them.
    nav_test_floor(*scene, 0, 0, 20, 8, 0);
    nav_test_floor(*scene, 0, 12, 20, 20, 0);
    nav_test_floor(*scene, 0, 8, 8, 12, 0);
    nav_test_floor(*scene, 12, 8, 20, 12, 0);
    mesh := bake_navmesh(nav_test_input(*scene), .{});

    defer close(mesh);

    points: [..] Vec3;

    defer array_free(points);
    expect(nav_test_path(mesh, .{ 10, 0, 2 }, .{ 10, 0, 18 }, *points) == .COMPLETE);
    expect(nav_test_length(points) > 16.5, "it cannot cross the hole");
    // Along the way it passes a corner of the hole.
    far := false;
    for p: points if abs(p.x - 10) > 1.5 far = true;

    expect(far);
} @test

navigation_agent_radius_keeps_paths_off_walls :: (t: *Test) {
    for radius: float.[0.25, 0.5, 0.9] {
        scene: Nav_Test_Scene;

        defer nav_test_free(*scene);
        nav_test_walled_floor(*scene);
        mesh := bake_navmesh(nav_test_input(*scene), .{ agent_radius = radius });

        defer close(mesh);

        // No polygon corner is closer to the wall (x 9.5..10.5, z 0..16) than the radius.
        for v: mesh.vertices {
            dx := max(max(9.5 - v.x, v.x - 10.5), 0);
            dz := max(0 - v.z, max(v.z - 16, 0));
            expect(sqrt(dx * dx + dz * dz) >= radius - 0.001,
                   tprint("corner % is % from the wall (radius %)", v, sqrt(dx * dx + dz * dz), radius));
        }

        // And from the edge of the floor.
        expect(mesh.bounds.min.x >= radius - 0.001 && mesh.bounds.max.x <= 20 - radius + 0.001);
    }
} @test

navigation_ramp_leads_to_a_second_floor :: (t: *Test) {
    scene: Nav_Test_Scene;

    defer nav_test_free(*scene);
    nav_test_floor(*scene, 0, 0, 10, 10, 0);
    nav_test_ramp(*scene, 10, 16, 0, 10, 0, 2); // 18 degrees
    nav_test_floor(*scene, 16, 0, 26, 10, 2);
    mesh := bake_navmesh(nav_test_input(*scene), .{});

    defer close(mesh);

    points: [..] Vec3;

    defer array_free(points);
    expect(nav_test_path(mesh, .{ 2, 0, 5 }, .{ 24, 2, 5 }, *points) == .COMPLETE);
    expect_near(points[points.count - 1].y, 2, 0.12);

    // Heights along the way rise with the ramp.
    query := create_query(mesh);

    defer close(query);
    poly, at := nearest_poly(mesh, .{ 13, 1, 5 }, .{ 0.5, 2, 0.5 });

    expect(poly >= 0);
    expect_near(at.y, 1, 0.15);
} @test

navigation_off_mesh_link_joins_floors_and_is_used_when_shorter :: (t: *Test) {
    scene: Nav_Test_Scene;

    defer nav_test_free(*scene);

    // Two floors with a chasm between them, and a long way around by a bridge to the north.
    nav_test_floor(*scene, 0, 0, 10, 10, 0);
    nav_test_floor(*scene, 14, 0, 24, 10, 0);
    nav_test_floor(*scene, 0, 10, 24, 14, 0);
    nav_test_box(*scene, .{ 10, -1, 0 }, .{ 14, 0.01, 10 }, NAV_AREA_NONE); // the chasm floor, not walkable
    mesh := bake_navmesh(nav_test_input(*scene), .{});

    defer close(mesh);

    points: [..] Vec3;

    defer array_free(points);
    around := nav_test_path(mesh, .{ 5, 0, 2 }, .{ 19, 0, 2 }, *points);

    expect(around == .COMPLETE);
    long_way := nav_test_length(points);

    expect(long_way > 14 + 8);

    // A jump across the chasm: the path takes it.
    link := add_off_mesh_link(mesh, .{ start = .{ 9, 0, 2 }, end = .{ 15, 0, 2 } });

    expect_equal(link, 0);
    expect(mesh.link_valid[0]);
    expect(nav_test_path(mesh, .{ 5, 0, 2 }, .{ 19, 0, 2 }, *points) == .COMPLETE);
    expect(nav_test_length(points) < long_way - 4);

    query := create_query(mesh);

    defer close(query);
    start_poly, start_point := nearest_poly(mesh, .{ 5, 0, 2 }, .{ 1, 1, 1 });
    end_poly, end_point := nearest_poly(mesh, .{ 19, 0, 2 }, .{ 1, 1, 1 });
    path: Nav_Path;

    defer free(*path);
    filter: Nav_Filter;

    find_path(query, start_poly, end_poly, start_point, end_point, *filter, *path);
    straight: [..] Nav_Path_Point;

    defer array_free(straight);
    find_straight_path(query, path, start_point, end_point, *straight, 16);

    takeoffs := 0;
    landings := 0;

    for straight {
        if it.flags & .OFF_MESH_START takeoffs += 1;
        if it.flags & .OFF_MESH_END landings += 1;
    }

    expect_equal(takeoffs, 1);
    expect_equal(landings, 1);

    // Coming back: the link is two-way.
    expect(nav_test_path(mesh, .{ 19, 0, 2 }, .{ 5, 0, 2 }, *points) == .COMPLETE);
    expect(nav_test_length(points) < long_way - 4);

    // One-way links are not: remove it and add one the other way only.
    remove_off_mesh_link(mesh, 0);
    expect(nav_test_path(mesh, .{ 5, 0, 2 }, .{ 19, 0, 2 }, *points) == .COMPLETE);
    expect_near(nav_test_length(points), long_way, 0.01);

    add_off_mesh_link(mesh, .{ start = .{ 9, 0, 2 }, end = .{ 15, 0, 2 }, bidirectional = false });
    expect(nav_test_path(mesh, .{ 5, 0, 2 }, .{ 19, 0, 2 }, *points) == .COMPLETE);
    expect(nav_test_length(points) < long_way - 4);
    expect(nav_test_path(mesh, .{ 19, 0, 2 }, .{ 5, 0, 2 }, *points) == .COMPLETE);
    expect_near(nav_test_length(points), long_way, 0.01);

    // An expensive link is not worth taking.
    remove_off_mesh_link(mesh, 0);
    add_off_mesh_link(mesh, .{ start = .{ 9, 0, 2 }, end = .{ 15, 0, 2 }, area = 7 });
    filter.cost[7] = 100;
    expect(nav_test_path(mesh, .{ 5, 0, 2 }, .{ 19, 0, 2 }, *points, filter) == .COMPLETE);
    expect_near(nav_test_length(points), long_way, 0.01);
} @test

navigation_a_link_with_no_ground_near_joins_nothing :: (t: *Test) {
    scene: Nav_Test_Scene;

    defer nav_test_free(*scene);
    nav_test_floor(*scene, 0, 0, 10, 10, 0);
    mesh := bake_navmesh(nav_test_input(*scene), .{});

    defer close(mesh);

    add_off_mesh_link(mesh, .{ start = .{ 5, 0, 5 }, end = .{ 50, 0, 5 } });
    expect(!mesh.link_valid[0]);
} @test

navigation_area_costs_change_the_route :: (t: *Test) {
    scene: Nav_Test_Scene;

    defer nav_test_free(*scene);
    nav_test_floor(*scene, 0, 0, 20, 20, 0);
    array_add(*scene.boxes, .{ center = .{ 10, 0, 10 }, half = .{ 2, 1, 6 }, area = NAV_AREA_WATER }); // z 4..16
    mesh := bake_navmesh(nav_test_input(*scene), .{});

    defer close(mesh);

    points: [..] Vec3;

    defer array_free(points);

    // Water costs as much as ground: straight through.
    cheap: Nav_Filter;
    cheap.cost[NAV_AREA_WATER] = 1;
    expect(nav_test_path(mesh, .{ 2, 0, 10 }, .{ 18, 0, 10 }, *points, cheap) == .COMPLETE);
    expect_near(nav_test_length(points), 16, 0.05);

    // Four times the cost: around the end of the pool.
    costly: Nav_Filter;
    costly.cost[NAV_AREA_WATER] = 4;
    expect(nav_test_path(mesh, .{ 2, 0, 10 }, .{ 18, 0, 10 }, *points, costly) == .COMPLETE);
    expect(nav_test_length(points) > 20);
    detour: float = 0;
    for points detour = max(detour, abs(it.z - 10));

    expect(detour > 5.5, "it leaves the water's side");

    // Not allowed at all: the same route.
    banned: Nav_Filter;
    banned.allowed &= ~(cast(u32) 1 << NAV_AREA_WATER);
    expect(nav_test_path(mesh, .{ 2, 0, 10 }, .{ 18, 0, 10 }, *points, banned) == .COMPLETE);
    expect(nav_test_length(points) > 20);

    // A start in the water that is not allowed starts from the nearest ground that is.
    expect(nav_test_path(mesh, .{ 9, 0, 10 }, .{ 18, 0, 10 }, *points, banned) == .COMPLETE);
    expect(points[0].x < 8.05);
} @test

navigation_unreachable_goals_give_the_nearest_reachable_point :: (t: *Test) {
    scene: Nav_Test_Scene;

    defer nav_test_free(*scene);
    nav_test_floor(*scene, 0, 0, 10, 10, 0);
    nav_test_floor(*scene, 14, 0, 24, 10, 0); // an island
    mesh := bake_navmesh(nav_test_input(*scene), .{});

    defer close(mesh);

    points: [..] Vec3;

    defer array_free(points);
    status := nav_test_path(mesh, .{ 5, 0, 5 }, .{ 19, 0, 5 }, *points);

    expect(status == .PARTIAL);
    expect(points.count >= 2);
    last := points[points.count - 1];

    expect(last.x > 9 && last.x <= 9.6, tprint("ended at %", last));
} @test

navigation_surface_raycast_stops_at_walls :: (t: *Test) {
    scene: Nav_Test_Scene;

    defer nav_test_free(*scene);
    nav_test_walled_floor(*scene);
    mesh := bake_navmesh(nav_test_input(*scene), .{});

    defer close(mesh);

    query := create_query(mesh);

    defer close(query);
    filter: Nav_Filter;

    poly, at := nearest_poly(mesh, .{ 2, 0, 8 }, .{ 1, 1, 1 });
    hit := surface_raycast(query, poly, at, .{ 18, 0, 8 }, *filter);

    expect(hit.hit);
    expect(hit.point.x > 8.9 && hit.point.x < 9.2, tprint("hit at %", hit.point));
    expect(hit.normal.x > 0.99, tprint("normal %", hit.normal));
    expect(hit.t > 0 && hit.t < 1);

    // Along the open end of the floor: no hit, and the ray ends where it should.
    hit = surface_raycast(query, poly, at, .{ 7, 0, 18 }, *filter);
    expect(!hit.hit);
    expect_near(hit.t, 1, 0.0001);
    expect(approx_equal(hit.point, .{ 7, 0, 18 }, 0.001));
    expect(point_in_poly(mesh, hit.poly, 7, 18));

    // Off the far edge of the mesh.
    hit = surface_raycast(query, poly, at, .{ 2, 0, 40 }, *filter);
    expect(hit.hit);
    expect_near(hit.point.z, 19.5, 0.01);
    expect(hit.normal.z > 0.99);
} @test

navigation_move_on_surface_slides_along_walls :: (t: *Test) {
    scene: Nav_Test_Scene;

    defer nav_test_free(*scene);
    nav_test_walled_floor(*scene);
    mesh := bake_navmesh(nav_test_input(*scene), .{});

    defer close(mesh);

    query := create_query(mesh);

    defer close(query);
    filter: Nav_Filter;

    poly, at := nearest_poly(mesh, .{ 8.5, 0, 8 }, .{ 1, 1, 1 });
    // Push into the wall at an angle: it slides up (+z) and stays against the wall.
    position := at;

    for 0..20 position, poly = move_on_surface(query, poly, position, position + Vec3.{ 0.2, 0, 0.1 }, *filter);

    expect(position.x <= 9.51 && position.x > 8.5, tprint("x = %", position.x));
    expect(position.z > 9.5, tprint("z = %", position.z));
    expect(point_in_poly(mesh, poly, position.x, position.z));
} @test

navigation_random_points_are_on_the_mesh_in_proportion_to_area :: (t: *Test) {
    scene: Nav_Test_Scene;

    defer nav_test_free(*scene);
    nav_test_floor(*scene, 0, 0, 10, 10, 0); // 81 m2 after erosion... and
    nav_test_floor(*scene, 20, 0, 50, 10, 0); // a floor three times as long
    mesh := bake_navmesh(nav_test_input(*scene), .{});

    defer close(mesh);

    query := create_query(mesh);

    defer close(query);
    filter: Nav_Filter;
    rng := Prng.{ state = 99 };

    small := 0;
    large := 0;

    for 1..3000 {
        p, poly, ok := random_point(query, *rng, *filter);

        expect(ok);
        expect(point_in_poly(mesh, poly, p.x, p.z));
        expect_near(p.y, 0, 0.001);
        if p.x < 15 small += 1;
        else large += 1;
    }

    // 9.1^2 = 82.8 against 29.1 x 9.1 = 264.8: about 3.2 to one.
    ratio := cast(float) large / cast(float) small;

    expect(ratio > 2.7 && ratio < 3.7, tprint("ratio %", ratio));

    // The same seed, the same points.
    a := Prng.{ state = 5 };
    b := Prng.{ state = 5 };

    for 1..50 {
        pa, _, _ := random_point(query, *a, *filter);
        pb, _2, _3 := random_point(query, *b, *filter);
        expect(pa == pb);
    }

    // Around a center.
    center := Vec3.{ 5, 0, 5 };

    for 1..100 {
        p, _, ok := random_point_around(query, *rng, center, 2, *filter);
        expect(ok);
        expect(nav_test_flat(p, center) <= 2.0001);
    }

    // A filter that allows nothing finds nothing.
    nothing: Nav_Filter;
    nothing.allowed = 0;
    _, _4, found := random_point(query, *rng, *nothing);

    expect(!found);
} @test

navigation_queries_do_not_allocate_after_the_first :: (t: *Test) {
    scene: Nav_Test_Scene;

    defer nav_test_free(*scene);
    nav_test_walled_floor(*scene);
    mesh := bake_navmesh(nav_test_input(*scene), .{});

    defer close(mesh);

    query := create_query(mesh);

    defer close(query);
    filter: Nav_Filter;
    path: Nav_Path;

    defer free(*path);
    straight: [..] Nav_Path_Point;

    defer array_free(straight);

    sp, spt := nearest_poly(mesh, .{ 2, 0, 8 }, .{ 1, 1, 1 });
    ep, ept := nearest_poly(mesh, .{ 18, 0, 8 }, .{ 1, 1, 1 });

    find_path(query, sp, ep, spt, ept, *filter, *path);
    find_straight_path(query, path, spt, ept, *straight, 64);

    nodes := query.nodes.data;
    open := query.open.data;
    path_data := path.polys.data;

    for 1..20 {
        find_path(query, sp, ep, spt, ept, *filter, *path);
        find_straight_path(query, path, spt, ept, *straight, 64);
    }

    // The same storage was reused.
    expect(nodes == query.nodes.data && open == query.open.data && path_data == path.polys.data);
    expect(query.expanded > 0);
} @test
