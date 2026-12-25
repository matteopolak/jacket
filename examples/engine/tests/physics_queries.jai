#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Geometry";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Physics";

// A world with no gravity, for queries.
query_world :: () -> *Physics_World {
    return create_world(.{ gravity = .{ 0, 0, 0 } });
}

// Shoots a ray from `origin` along `direction` at the world.
shoot :: (world: *Physics_World, origin: Vec3, direction: Vec3, max_distance: float = 100) -> Ray_Hit {
    return raycast(world, .{ origin = origin, direction = vnormalize(direction) }, max_distance, .{});
}

// A unit vector along `v`.
vnormalize :: (v: Vec3) -> Vec3 {
    return v * (1 / sqrt(dot(v, v)));
}

physics_ray_hits_sphere_at_the_analytic_distance :: (t: *Test) {
    world := query_world();

    defer close(world);
    ball := add_body(world, .{ shape = create_shape_sphere(world, 1), kind = .STATIC, position = .{ 0, 0, 5 } });

    hit := shoot(world, .{ 0, 0, 0 }, .{ 0, 0, 1 });

    expect(hit.hit && hit.body == ball);
    expect_near(hit.distance, 4, 0.0001);
    expect(approx_equal(hit.normal, .{ 0, 0, -1 }, 0.0001));
    expect(approx_equal(hit.point, .{ 0, 0, 4 }, 0.0001));

    // Grazing off-center: sqrt(1 - 0.36) = 0.8 in front of the center.
    hit = shoot(world, .{ 0.6, 0, 0 }, .{ 0, 0, 1 });
    expect_near(hit.distance, 5 - 0.8, 0.0001);

    expect(!shoot(world, .{ 1.1, 0, 0 }, .{ 0, 0, 1 }).hit);
    expect(!shoot(world, .{ 0, 0, 0 }, .{ 0, 0, 1 }, 3.9).hit);
    expect(!shoot(world, .{ 0, 0, 0 }, .{ 0, 0, -1 }).hit);
} @test

physics_ray_hits_box_faces :: (t: *Test) {
    world := query_world();

    defer close(world);
    box := create_shape_box(world, .{ 1, 2, 3 });

    add_body(world, .{ shape = box, kind = .STATIC, position = .{ 0, 0, 10 } });

    hit := shoot(world, .{ 0.5, 0.5, 0 }, .{ 0, 0, 1 });

    expect_near(hit.distance, 7, 0.0001);
    expect(approx_equal(hit.normal, .{ 0, 0, -1 }, 0.0001));

    // Rotated a quarter turn about z, the box is 2 wide in x and 1 in y.
    world2 := query_world();

    defer close(world2);
    add_body(world2, .{ shape = create_shape_box(world2, .{ 1, 2, 3 }), kind = .STATIC, rotation = quat_axis_angle(.{ 0, 0, 1 }, PI / 2) });

    hit = shoot(world2, .{ -10, 0.5, 0 }, .{ 1, 0, 0 });
    expect_near(hit.distance, 8, 0.0001);
    expect(approx_equal(hit.normal, .{ -1, 0, 0 }, 0.0001));
    expect(!shoot(world2, .{ -10, 1.5, 0 }, .{ 1, 0, 0 }).hit);

    // From inside the box the hit is at distance zero.
    hit = shoot(world2, .{ 0, 0, 0 }, .{ 1, 0, 0 });
    expect(hit.hit && hit.distance == 0);
} @test

physics_ray_hits_capsule_side_and_cap :: (t: *Test) {
    world := query_world();

    defer close(world);
    add_body(world, .{ shape = create_shape_capsule(world, 0.5, 1), kind = .STATIC });

    // Side: the cylinder's wall is 0.5 from the axis.
    hit := shoot(world, .{ -5, 0.3, 0 }, .{ 1, 0, 0 });

    expect_near(hit.distance, 4.5, 0.0001);
    expect(approx_equal(hit.normal, .{ -1, 0, 0 }, 0.001));

    // Cap: the sphere around (0, 1, 0), hit at height 1.3.
    hit = shoot(world, .{ -5, 1.3, 0 }, .{ 1, 0, 0 });
    expect_near(hit.distance, 5 - sqrt(0.25 - 0.09), 0.0001);
    expect(hit.normal.y > 0.5);

    // Straight down onto the top of the cap.
    hit = shoot(world, .{ 0, 5, 0 }, .{ 0, -1, 0 });
    expect_near(hit.distance, 5 - 1.5, 0.0001);
    expect(!shoot(world, .{ -5, 2.1, 0 }, .{ 1, 0, 0 }).hit);
} @test

physics_ray_hits_hull_faces :: (t: *Test) {
    world := query_world();

    defer close(world);

    // A square pyramid: apex (0, 1, 0), base y = -1 with corners (+-1, -1, +-1).
    points := Vec3.[.{ 0, 1, 0 }, .{ 1, -1, 1 }, .{ -1, -1, 1 }, .{ 1, -1, -1 }, .{ -1, -1, -1 }];
    shape := create_shape_hull(world, points);

    expect(shape.index != 0);
    add_body(world, .{ shape = shape, kind = .STATIC });

    // The -x face is the plane -2x + y = 1, so at y = 0 it is at x = -0.5.
    hit := shoot(world, .{ -5, 0, 0 }, .{ 1, 0, 0 });

    expect_near(hit.distance, 4.5, 0.0001);
    expect(approx_equal(hit.normal, vnormalize(.{ -2, 1, 0 }), 0.0001));

    // From below, the flat base.
    hit = shoot(world, .{ 0.3, -5, 0.2 }, .{ 0, 1, 0 });
    expect_near(hit.distance, 4, 0.0001);
    expect(approx_equal(hit.normal, .{ 0, -1, 0 }, 0.0001));

    expect(shoot(world, .{ -5, 0.9, 0 }, .{ 1, 0, 0 }).hit);
    expect(!shoot(world, .{ -5, 1.1, 0 }, .{ 1, 0, 0 }).hit);
} @test

physics_hull_mass_matches_a_box :: (t: *Test) {
    world := query_world();

    defer close(world);

    // The eight corners of a 2 x 4 x 6 box make a hull with the box's mass.
    points: [..] Vec3;

    defer array_free(points);
    for i: 0..7 array_add(*points, Vec3.{ ifx i & 1 then 1.0 else -1.0, ifx i & 2 then 2.0 else -2.0, ifx i & 4 then 3.0 else -3.0 });

    // Interior and face points must not change it.
    array_add(*points, Vec3.{ 0, 0, 0 });
    array_add(*points, Vec3.{ 1, 0, 0 });

    hull := create_shape_hull(world, points);
    box := create_shape_box(world, .{ 1, 2, 3 });
    a := add_body(world, .{ shape = hull, density = 2 });
    b := add_body(world, .{ shape = box, density = 2 });

    expect_near(get_mass(world, a), get_mass(world, b), 0.001);
    expect_near(get_mass(world, a), 96, 0.001);
    expect(approx_equal(get_center_of_mass(world, a), .{ 0, 0, 0 }, 0.0001));
} @test

physics_ray_hits_triangle_mesh :: (t: *Test) {
    world := query_world();

    defer close(world);

    // A 10 x 10 floor of two triangles at y = 0 and a second quad at y = 3.
    verts := Vec3.[.{ -5, 0, -5 }, .{ 5, 0, -5 }, .{ 5, 0, 5 }, .{ -5, 0, 5 },
        .{ -5, 3, -5 }, .{ 5, 3, -5 }, .{ 5, 3, 5 }, .{ -5, 3, 5 }];
    indices := s32.[0, 2, 1, 0, 3, 2, 4, 6, 5, 4, 7, 6];
    mesh := create_shape_mesh(world, verts, indices);

    add_body(world, .{ shape = mesh, kind = .STATIC });

    hit := shoot(world, .{ 1, 10, 2 }, .{ 0, -1, 0 });

    expect_near(hit.distance, 7, 0.0001);
    expect(approx_equal(hit.normal, .{ 0, 1, 0 }, 0.0001));
    expect(hit.feature == 2 || hit.feature == 3);

    hit = shoot(world, .{ 1, 1.5, 2 }, .{ 0, -1, 0 });
    expect_near(hit.distance, 1.5, 0.0001);
    expect(hit.feature == 0 || hit.feature == 1);

    // Triangles are two-sided: from below the same plane is hit with the normal facing the ray.
    hit = shoot(world, .{ 1, -4, 2 }, .{ 0, 1, 0 });
    expect_near(hit.distance, 4, 0.0001);
    expect(hit.normal.y < -0.99);

    expect(!shoot(world, .{ 6, 10, 0 }, .{ 0, -1, 0 }).hit);
} @test

physics_ray_hits_heightfield :: (t: *Test) {
    world := query_world();

    defer close(world);

    // Heights rise 0.5 per cell in x: y = 0.5 x. Cells are 1 wide, 5 x 5 samples.
    heights: [25] float;
    for iz: 0..4 for ix : 0..4 heights[iz * 5 + ix] = ix * 0.5;

    field := create_shape_heightfield(world, 5, 5, 1, heights);

    add_body(world, .{ shape = field, kind = .STATIC });

    hit := shoot(world, .{ 2.2, 5, 1.7 }, .{ 0, -1, 0 });

    expect_near(hit.distance, 5 - 1.1, 0.0001);
    expect(approx_equal(hit.normal, vnormalize(.{ -0.5, 1, 0 }), 0.0001));

    hit = shoot(world, .{ 0.5, 5, 3.5 }, .{ 0, -1, 0 });
    expect_near(hit.distance, 5 - 0.25, 0.0001);

    // A slanted ray crossing several cells: from (0, 4, 2) towards +x and down by 1 per 1 across.
    hit = shoot(world, .{ 0, 4, 2 }, .{ 1, -1, 0 });
    // y = 4 - x meets y = 0.5 x at x = 8/3 = 2.667.
    expect_near(hit.point.x, 8.0 / 3.0, 0.001);

    expect(!shoot(world, .{ 7, 5, 1 }, .{ 0, -1, 0 }).hit);
} @test

physics_ray_filters_and_raycast_all :: (t: *Test) {
    world := query_world();

    defer close(world);
    ball := create_shape_sphere(world, 0.5);
    a := add_body(world, .{ shape = ball, kind = .STATIC, position = .{ 0, 0, 3 }, layer = 1 });
    b := add_body(world, .{ shape = ball, kind = .STATIC, position = .{ 0, 0, 6 }, layer = 2 });
    c := add_body(world, .{ shape = ball, kind = .STATIC, position = .{ 0, 0, 9 }, layer = 1, sensor = true });

    ray := Ray3.{ origin = .{ 0, 0, 0 }, direction = .{ 0, 0, 1 } };

    expect(raycast(world, ray, 100, .{}).body == a);
    expect(raycast(world, ray, 100, .{ mask = 2 }).body == b);
    expect(raycast(world, ray, 100, .{ exclude = a }).body == b);
    expect(!raycast(world, ray, 100, .{ mask = 1, exclude = a }).hit);
    expect(raycast(world, ray, 100, .{ mask = 1, exclude = a, include_sensors = true }).body == c);

    hits: [..] Ray_Hit;

    defer array_free(hits);
    raycast_all(world, ray, 100, .{ include_sensors = true }, *hits);
    expect_equal(hits.count, 3);
    expect(hits[0].body == a && hits[1].body == b && hits[2].body == c);
    expect(hits[0].distance < hits[1].distance && hits[1].distance < hits[2].distance);
} @test

physics_shape_cast_and_overlap :: (t: *Test) {
    world := query_world();

    defer close(world);
    floor := add_body(world, .{ shape = create_shape_box(world, .{ 10, 0.5, 10 }), kind = .STATIC, position = .{ 0, -0.5, 0 } });
    wall := add_body(world, .{ shape = create_shape_box(world, .{ 0.5, 5, 5 }), kind = .STATIC, position = .{ 8, 4, 0 } });
    ball := create_shape_sphere(world, 0.5);

    // A ball dropped from 5 stops when its bottom meets the floor: 5 - 0.5 = 4.5.
    hit := shape_cast(world, ball, .{ position = .{ 0, 5, 0 } }, .{ 0, -1, 0 }, 10, .{});

    expect(hit.hit && hit.body == floor);
    expect_near(hit.distance, 4.5, 0.001);
    expect(approx_equal(hit.normal, .{ 0, 1, 0 }, 0.01));

    // Sideways into the wall (its face is at x = 7.5): the ball's side touches at x = 7.
    hit = shape_cast(world, ball, .{ position = .{ 0, 2, 0 } }, .{ 1, 0, 0 }, 20, .{});
    expect(hit.hit && hit.body == wall);
    expect_near(hit.distance, 7, 0.001);

    // A box cast down.
    cube := create_shape_box(world, .{ 0.5, 0.5, 0.5 });

    hit = shape_cast(world, cube, .{ position = .{ 3, 4, 0 } }, .{ 0, -1, 0 }, 10, .{});
    expect_near(hit.distance, 3.5, 0.001);

    // Misses.
    expect(!shape_cast(world, ball, .{ position = .{ 0, 5, 0 } }, .{ 0, 1, 0 }, 10, .{}).hit);
    expect(!shape_cast(world, ball, .{ position = .{ 0, 5, 0 } }, .{ 0, -1, 0 }, 3, .{}).hit);

    // Overlaps: a ball at the floor touches the floor only; a big one reaches the wall too.
    found: [..] Body_Id;

    defer array_free(found);
    overlap(world, ball, .{ position = .{ 0, 0.2, 0 } }, .{}, *found);
    expect(found.count == 1 && found[0] == floor);

    found.count = 0;
    overlap(world, create_shape_sphere(world, 9), .{ position = .{ 0, 4, 0 } }, .{}, *found);
    expect(found.count == 2 && found[0] == floor && found[1] == wall);

    found.count = 0;
    overlap(world, ball, .{ position = .{ 0, 50, 0 } }, .{}, *found);
    expect_equal(found.count, 0);

    // Overlap against a compound: two spheres 6 apart.
    pair := create_shape_compound(world, Compound_Desc.[.{ shape = ball, position = .{ -3, 0, 0 } }, .{ shape = ball, position = .{ 3, 0, 0 } }]);
    comp := add_body(world, .{ shape = pair, kind = .STATIC, position = .{ 0, 20, 0 } });

    found.count = 0;
    overlap(world, ball, .{ position = .{ 2.8, 20, 0 } }, .{}, *found);
    expect(found.count == 1 && found[0] == comp);
    found.count = 0;
    overlap(world, ball, .{ position = .{ 0, 20, 0 } }, .{}, *found);
    expect_equal(found.count, 0);
    expect(raycast(world, .{ origin = .{ 3, 30, 0 }, direction = .{ 0, -1, 0 } }, 100, .{}).body == comp);
} @test

physics_ray_normals_of_turned_compound_children :: (t: *Test) {
    world := query_world();

    defer close(world);
    box := create_shape_box(world, .{ 1, 1, 1 });
    child := from_axis_angle(Quat, Vec3.{ 0, 0, 1 }, PI / 6);
    body := from_axis_angle(Quat, Vec3.{ 1, 0, 0 }, PI / 5);
    whole := create_shape_compound(world, Compound_Desc.[.{ shape = box, rotation = child }]);

    for turn: Quat.[Quat.IDENTITY, body] {
        // The same box as a part of a compound and as a body of its own.
        part := add_body(world, .{ shape = whole, kind = .STATIC, rotation = turn });
        a := shoot(world, .{ 0, 10, 0 }, .{ 0, -1, 0 });

        remove_body(world, part);
        alone := add_body(world, .{ shape = box, kind = .STATIC, rotation = turn * child });
        b := shoot(world, .{ 0, 10, 0 }, .{ 0, -1, 0 });

        remove_body(world, alone);
        assert(a.hit && b.hit);
        expect_near(a.distance, b.distance, 0.0001);
        expect(approx_equal(a.normal, b.normal, 0.0001), tprint("normal % as a part, % alone", a.normal, b.normal));
    }
} @test
