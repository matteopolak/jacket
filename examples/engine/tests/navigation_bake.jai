#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Navigation";

navigation_bake_flat_floor_makes_polygons_inside_the_floor :: (t: *Test) {
    scene: Nav_Test_Scene;

    defer nav_test_free(*scene);
    nav_test_floor(*scene, 0, 0, 10, 10, 0);

    mesh := bake_navmesh(nav_test_input(*scene), .{});

    defer close(mesh);

    expect(mesh.polys.count > 0);
    expect_equal(mesh.stats.polygons, cast(s32) mesh.polys.count);
    expect(mesh.stats.spans >= 40 * 40);
    expect(mesh.stats.walkable_spans > 0 && mesh.stats.walkable_spans <= mesh.stats.spans);
    expect_equal(mesh.stats.tiles, 1);

    // Eroded by the agent radius: the polygons stay that far from the floor's edge.
    expect(mesh.bounds.min.x >= 0.4 && mesh.bounds.min.z >= 0.4);
    expect(mesh.bounds.max.x <= 9.6 && mesh.bounds.max.z <= 9.6);

    // At the floor's height, which is 0.
    for v: mesh.vertices expect_near(v.y, 0, 0.001);

    poly, at := nearest_poly(mesh, .{ 5, 0.2, 5 }, .{ 1, 1, 1 });

    expect(poly >= 0);
    expect(approx_equal(at, .{ 5, 0, 5 }, 0.001));

    // Outside the mesh: the nearest point is on its edge.
    poly, at = nearest_poly(mesh, .{ 12, 0, 5 }, .{ 5, 1, 5 });
    expect(poly >= 0);
    expect_near(at.x, mesh.bounds.max.x, 0.001);
    expect(nearest_poly(mesh, .{ 12, 0, 5 }, .{ 1, 1, 1 }) < 0);
} @test

navigation_empty_input_makes_an_empty_mesh :: (t: *Test) {
    mesh := bake_navmesh(.{}, .{});

    defer close(mesh);
    expect_equal(mesh.polys.count, 0);

    query := create_query(mesh);

    defer close(query);
    points: [..] Vec3;

    defer array_free(points);
    expect(find_path_points(query, .{ 0, 0, 0 }, .{ 1, 0, 1 }, .{}, *points) == .FAILED);
} @test

navigation_slope_limit_decides_what_is_walkable :: (t: *Test) {
    for slope_height: float.[2, 6] {
        scene: Nav_Test_Scene;

        defer nav_test_free(*scene);

        // A ramp 6 long: 2 high is 18 degrees, 6 high is 45 degrees.
        nav_test_ramp(*scene, 0, 6, 0, 6, 0, slope_height);
        mesh := bake_navmesh(nav_test_input(*scene), .{ max_slope = 30, max_climb = 0.2, agent_radius = 0.25 });

        defer close(mesh);

        if slope_height == 2 expect(mesh.polys.count > 0, "the gentle ramp is walkable");
        else expect_equal(mesh.polys.count, 0, "the steep ramp is not");
    }
} @test

navigation_sloped_polygons_follow_the_ground :: (t: *Test) {
    scene: Nav_Test_Scene;

    defer nav_test_free(*scene);
    nav_test_ramp(*scene, 0, 8, 0, 4, 0, 2);

    mesh := bake_navmesh(nav_test_input(*scene), .{ agent_radius = 0.25, flatness = 0.1 });

    defer close(mesh);
    expect(mesh.polys.count > 0);

    // Heights agree with the ramp: y = x / 4.
    for p, i: mesh.polys {
        for k: 0..p.vertex_count - 1 {
            v := mesh.vertices[p.first_vertex + k];
            expect(abs(v.y - v.x * 0.25) < 0.13, tprint("polygon % corner % is off the ramp: %", i, k, v));
        }
    }

    // Few, large polygons rather than one per cell.
    expect(mesh.polys.count < 40, tprint("% polygons", mesh.polys.count));
} @test

navigation_obstacle_boxes_block_and_paint :: (t: *Test) {
    scene: Nav_Test_Scene;

    defer nav_test_free(*scene);
    nav_test_floor(*scene, 0, 0, 20, 10, 0);
    array_add(*scene.boxes, .{ center = .{ 10, 0, 5 }, half = .{ 2, 1, 2 }, area = NAV_AREA_NONE });
    array_add(*scene.boxes, .{ center = .{ 3, 0, 5 }, half = .{ 1, 1, 1 }, area = NAV_AREA_WATER });

    mesh := bake_navmesh(nav_test_input(*scene), .{});

    defer close(mesh);

    blocked, _ := nearest_poly(mesh, .{ 10, 0, 5 }, .{ 0.5, 1, 0.5 });

    expect_equal(blocked, -1, "the box leaves a hole");

    wet, _2 := nearest_poly(mesh, .{ 3, 0, 5 }, .{ 0.2, 1, 0.2 });

    expect(wet >= 0 && mesh.polys[wet].area == NAV_AREA_WATER);

    dry, _3 := nearest_poly(mesh, .{ 6, 0, 5 }, .{ 0.2, 1, 0.2 });

    expect(dry >= 0 && mesh.polys[dry].area == NAV_AREA_GROUND);
} @test

navigation_floors_above_each_other_stay_separate :: (t: *Test) {
    scene: Nav_Test_Scene;

    defer nav_test_free(*scene);
    nav_test_floor(*scene, 0, 0, 20, 10, 0);
    nav_test_floor(*scene, 6, 0, 12, 10, 4); // a bridge deck, 4 up, not joined to anything

    mesh := bake_navmesh(nav_test_input(*scene), .{});

    defer close(mesh);

    low, _ := nearest_poly(mesh, .{ 9, 0, 5 }, .{ 0.3, 0.5, 0.3 });
    high, _2 := nearest_poly(mesh, .{ 9, 4, 5 }, .{ 0.3, 0.5, 0.3 });

    expect(low >= 0 && high >= 0 && low != high);
    expect_near(mesh.polys[low].center.y, 0, 0.01);
    expect_near(mesh.polys[high].center.y, 4, 0.01);

    // No way from one to the other: the search ends at the nearest polygon it reached.
    points: [..] Vec3;

    defer array_free(points);
    status := nav_test_path(mesh, .{ 9, 0, 5 }, .{ 9, 4, 5 }, *points);

    expect(status != .COMPLETE);
} @test

navigation_low_ceilings_cut_the_floor_under_them :: (t: *Test) {
    scene: Nav_Test_Scene;

    defer nav_test_free(*scene);
    nav_test_floor(*scene, 0, 0, 20, 10, 0);
    nav_test_floor(*scene, 8, 0, 12, 10, 1.2, NAV_AREA_NONE); // a slab an agent 1.8 tall cannot go under

    mesh := bake_navmesh(nav_test_input(*scene), .{});

    defer close(mesh);

    under, _ := nearest_poly(mesh, .{ 10, 0, 5 }, .{ 0.3, 0.5, 0.3 });

    expect_equal(under, -1);
    clear, _2 := nearest_poly(mesh, .{ 5, 0, 5 }, .{ 0.3, 0.5, 0.3 });

    expect(clear >= 0);
} @test

navigation_ledges_are_not_walkable :: (t: *Test) {
    scene: Nav_Test_Scene;

    defer nav_test_free(*scene);
    nav_test_floor(*scene, 0, 0, 10, 10, 0);
    // A table-top 1 m up, with its sides.
    nav_test_box(*scene, .{ 12, -1, 0 }, .{ 20, 1, 10 }, NAV_AREA_GROUND);

    mesh := bake_navmesh(nav_test_input(*scene), .{});

    defer close(mesh);

    low, _ := nearest_poly(mesh, .{ 5, 0, 5 }, .{ 0.3, 0.5, 0.3 });
    high, _2 := nearest_poly(mesh, .{ 16, 1, 5 }, .{ 0.3, 0.5, 0.3 });

    expect(low >= 0 && high >= 0);

    // A 1 m step is more than the 0.4 an agent climbs.
    points: [..] Vec3;

    defer array_free(points);
    expect(nav_test_path(mesh, .{ 5, 0, 5 }, .{ 16, 1, 5 }, *points) != .COMPLETE);
} @test

navigation_tiles_join_and_rebake :: (t: *Test) {
    scene: Nav_Test_Scene;

    defer nav_test_free(*scene);
    nav_test_floor(*scene, 0, 0, 40, 20, 0);

    mesh := bake_navmesh(nav_test_input(*scene), .{ tile_size = 40 });

    defer close(mesh);
    expect_equal(mesh.tiles.count, 8);
    expect_equal(mesh.stats.tiles, 8);

    // Across the tile seams.
    points: [..] Vec3;

    defer array_free(points);
    expect(nav_test_path(mesh, .{ 1, 0, 1 }, .{ 39, 0, 19 }, *points) == .COMPLETE);
    expect_near(nav_test_length(points), distance(Vec3.{ 1, 0, 1 }, .{ 39, 0, 19 }), 0.01);

    // A wall built across the middle: the rebake touches only the tiles near it.
    nav_test_box(*scene, .{ 19, 0, 0 }, .{ 21, 3, 14 });
    version := mesh.version;
    stats := rebake_navmesh(mesh, nav_test_input(*scene), .{ min = .{ 18, 0, 0 }, max = .{ 22, 3, 14 } });

    expect(stats.tiles >= 1 && stats.tiles < 8, tprint("% tiles rebaked", stats.tiles));
    expect(mesh.version > version);

    expect(nav_test_path(mesh, .{ 1, 0, 1 }, .{ 39, 0, 1 }, *points) == .COMPLETE);
    expect(nav_test_length(points) > 38.5, "the path goes around the wall");

    // Baking again from scratch gives the same mesh as rebaking.
    fresh := bake_navmesh(nav_test_input(*scene), .{ tile_size = 40 });

    defer close(fresh);
    expect_equal(navmesh_hash(fresh), navmesh_hash(mesh));
} @test

navigation_meshes_save_and_load :: (t: *Test) {
    scene: Nav_Test_Scene;

    defer nav_test_free(*scene);
    nav_test_floor(*scene, 0, 0, 20, 20, 0);
    nav_test_box(*scene, .{ 8, 0, 0 }, .{ 9, 3, 15 });
    array_add(*scene.links, .{ start = .{ 5, 0, 5 }, end = .{ 15, 0, 5 } });

    mesh := bake_navmesh(nav_test_input(*scene), .{ tile_size = 40 });

    defer close(mesh);

    bytes: [..] u8;

    defer array_free(bytes);
    save_navmesh(mesh, *bytes);

    loaded := load_navmesh(bytes);

    expect(loaded != null);
    if !loaded return;

    defer close(loaded);

    expect_equal(navmesh_hash(loaded), navmesh_hash(mesh));
    expect_equal(loaded.polys.count, mesh.polys.count);
    expect_equal(loaded.off_mesh_links.count, 1);

    // Damaged bytes do not load.
    bytes.count /= 2;
    damaged := load_navmesh(bytes);

    expect(damaged == null);
    if damaged close(damaged);

    empty := load_navmesh(.[]);

    expect(empty == null);
    if empty close(empty);
} @test

navigation_bake_is_deterministic :: (t: *Test) {
    hashes: [2] u64;

    for run: 0..1 {
        scene: Nav_Test_Scene;

        defer nav_test_free(*scene);
        nav_test_floor(*scene, 0, 0, 30, 30, 0);
        nav_test_ramp(*scene, 30, 36, 0, 8, 0, 2);
        nav_test_floor(*scene, 36, 0, 44, 8, 2);
        nav_test_box(*scene, .{ 10, 0, 0 }, .{ 11, 3, 20 });
        array_add(*scene.boxes, .{ center = .{ 20, 0, 20 }, half = .{ 2, 1, 2 }, area = NAV_AREA_GRASS });

        mesh := bake_navmesh(nav_test_input(*scene), .{ tile_size = 64 });

        defer close(mesh);
        hashes[run] = navmesh_hash(mesh);
        expect(mesh.polys.count > 10);
    }

    expect_equal(hashes[0], hashes[1]);
} @test
