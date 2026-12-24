// The documented edge cases: rays starting inside, parallel and grazing rays, degenerate shapes,
// empty boxes and both depth conventions of a frustum.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Linear";
#import "Extensions/Geometry";
Edge_Geometry :: #import "Extensions/Geometry";
#import "Math";
Geometry :: #import "Extensions/Geometry";

// `Math` has a `Plane3` of its own; the tests mean the geometry one.
Plane3 :: Geometry.Plane3;

UNIT_BOX :: Aabb3.{ min = Vec3.{ -1, -1, -1 }, max = Vec3.{ 1, 1, 1 } };

a_long_thin_triangle_keeps_accurate_barycentric_weights :: () {
    t := Triangle3.{
        a = Vec3.{ 1.471147, 9.325781, -8.438684 },
        b = Vec3.{ 4.666151, -8.32564, 1.03889 },
        c = Vec3.{ 3.844819, -3.740232, -1.288131 },
    };
    p := Vec3.{ 6.040508, 6.850097, 7.538824 };
    w, ok := barycentric(t, p);
    flat := closest_point(Edge_Geometry.Plane3.{ normal = normal(t), offset = dot(normal(t), t.a) }, p);
    rebuilt := from_barycentric(t, w);

    print("weights % rebuilt % expected %\n", w, rebuilt, flat);
    expect(ok && approx_equal(rebuilt, flat, 2.0e-3));
}

a_ray_starting_inside_a_solid_hits_at_zero :: () {
    ray := Ray3.{ origin = Vec3.ZERO, direction = Vec3.X };

    hits: [4] Hit3;
    found: [4] bool;
    hits[0], found[0] = raycast(ray, UNIT_BOX);
    hits[1], found[1] = raycast(ray, Sphere3.{ center = Vec3.ZERO, radius = 2 });
    hits[2], found[2] = raycast(ray, Capsule3.{ a = Vec3.{ 0, -1, 0 }, b = Vec3.{ 0, 1, 0 }, radius = 1 });
    hits[3], found[3] = raycast(ray, Obb3.{ center = Vec3.ZERO, half_extents = Vec3.ONE });

    for 0..3 {
        expect(found[it] && hits[it].distance == 0 && hits[it].point == Vec3.ZERO && hits[it].normal == Vec3.ZERO, tprint("shape %: %", it, hits[it]));
    }

    enter, exit, ok := ray_interval(ray, UNIT_BOX);

    expect(ok && enter == -1 && exit == 1, tprint("interval % %", enter, exit));
} @test

a_ray_leaving_a_box_from_its_surface_hits_at_zero :: () {
    hit, ok := raycast(Ray3.{ Vec3.X, Vec3.X }, UNIT_BOX);
    expect(ok && hit.distance == 0, "starts on the face and moves out");
} @test

a_ray_parallel_to_a_face_hits_only_through_the_slab :: () {
    through := Ray3.{ origin = Vec3.{ -5, 0.5, 0 }, direction = Vec3.X };
    above := Ray3.{ origin = Vec3.{ -5, 1.5, 0 }, direction = Vec3.X };
    on_face := Ray3.{ origin = Vec3.{ -5, 1, 0 }, direction = Vec3.X };

    hit, ok := raycast(through, UNIT_BOX);

    expect(ok && hit.distance == 4 && hit.normal == Vec3.NEG_X, "through the slab");
    _, missed := raycast(above, UNIT_BOX);

    expect(!missed, "above the slab");
    grazing, touched := raycast(on_face, UNIT_BOX);

    expect(touched && grazing.distance == 4, "touching a face counts");
} @test

a_ray_pointing_away_misses :: () {
    _, ok := raycast(Ray3.{ origin = Vec3.{ 5, 0, 0 }, direction = Vec3.X }, UNIT_BOX);
    expect(!ok, "box behind");
    _, sphere := raycast(Ray3.{ origin = Vec3.{ 5, 0, 0 }, direction = Vec3.X }, Sphere3.{ center = Vec3.ZERO, radius = 1 });
    expect(!sphere, "sphere behind");
} @test

max_distance_cuts_a_cast_off :: () {
    ray := Ray3.{ origin = Vec3.{ -5, 0, 0 }, direction = Vec3.X };
    _, near := raycast(ray, UNIT_BOX, 3.9);
    _, exact := raycast(ray, UNIT_BOX, 4);
    _, negative := raycast(ray, UNIT_BOX, -1);

    expect(!near && exact && !negative, tprint("% % %", near, exact, negative));
} @test

a_zero_direction_ray_is_a_point :: () {
    inside, ok := raycast(Ray3.{ origin = Vec3.ZERO, direction = Vec3.ZERO }, UNIT_BOX);
    expect(ok && inside.distance == 0, "inside");
    _, outside := raycast(Ray3.{ origin = Vec3.{ 3, 0, 0 }, direction = Vec3.ZERO }, UNIT_BOX);
    expect(!outside, "outside");
} @test

a_ray_direction_that_is_not_a_unit_vector_counts_in_its_own_lengths :: () {
    hit, ok := raycast(Ray3.{ origin = Vec3.{ -5, 0, 0 }, direction = Vec3.{ 2, 0, 0 } }, UNIT_BOX);
    expect(ok && hit.distance == 2 && hit.point == Vec3.{ -1, 0, 0 }, tprint("%", hit));
} @test

an_empty_box_is_never_hit :: () {
    _, ok := raycast(Ray3.{ origin = Vec3.{ -5, 0, 0 }, direction = Vec3.X }, Aabb3.EMPTY);

    expect(!ok, "ray");
    expect(!overlaps(Aabb3.EMPTY, UNIT_BOX) && !overlaps(UNIT_BOX, Aabb3.EMPTY), "overlap");
    expect(!overlaps(Sphere3.{ center = Vec3.ZERO, radius = 5 }, Aabb3.EMPTY), "sphere");
    expect(!contains(Aabb3.EMPTY, Vec3.ZERO), "point");
    expect(is_empty(Aabb3.EMPTY) && volume(Aabb3.EMPTY) == 0 && size(Aabb3.EMPTY) == Vec3.ZERO, "measures");
    expect(merge(Aabb3.EMPTY, UNIT_BOX) == UNIT_BOX, "merge");
    expect(is_empty(transform(Aabb3.EMPTY, translation(Mat4, Vec3.X))), "transform");
} @test

a_ray_hits_a_plane_from_either_side_and_misses_when_parallel :: () {
    ground := from_point_normal(Edge_Geometry.Plane3, Vec3.ZERO, Vec3.Y);
    down, ok := raycast(Ray3.{ origin = Vec3.{ 0, 3, 0 }, direction = Vec3.NEG_Y }, ground);

    expect(ok && down.distance == 3 && down.normal == Vec3.Y, "from above");
    up, ok2 := raycast(Ray3.{ origin = Vec3.{ 0, -3, 0 }, direction = Vec3.Y }, ground);

    expect(ok2 && up.distance == 3 && up.normal == Vec3.NEG_Y, "from below");
    _, ok3 := raycast(Ray3.{ origin = Vec3.{ 0, 3, 0 }, direction = Vec3.X }, ground);

    expect(!ok3, "parallel");
    _, ok4 := raycast(Ray3.{ origin = Vec3.{ 0, 3, 0 }, direction = Vec3.Y }, ground);

    expect(!ok4, "pointing away");
    on, ok5 := raycast(Ray3.{ origin = Vec3.{ 0, 0, 0 }, direction = Vec3.X }, ground);

    expect(!ok5 || on.distance == 0, "lying in the plane");
    start, ok6 := raycast(Ray3.{ origin = Vec3.{ 0, 0, 0 }, direction = Vec3.NEG_Y }, ground);

    expect(ok6 && start.distance == 0 && start.normal == Vec3.Y, "starting on the plane");
} @test

a_triangle_is_hit_from_both_sides_and_along_its_edges :: () {
    t := Triangle3.{ a = Vec3.ZERO, b = Vec3.{ 4, 0, 0 }, c = Vec3.{ 0, 4, 0 } };
    front, ok := raycast(Ray3.{ origin = Vec3.{ 1, 1, 5 }, direction = Vec3.NEG_Z }, t);

    expect(ok && front.distance == 5 && front.normal == Vec3.Z, "front");
    back, ok2 := raycast(Ray3.{ origin = Vec3.{ 1, 1, -5 }, direction = Vec3.Z }, t);

    expect(ok2 && back.distance == 5 && back.normal == Vec3.NEG_Z, "back faces the ray");
    _, edge := raycast(Ray3.{ origin = Vec3.{ 2, 2, 5 }, direction = Vec3.NEG_Z }, t);

    expect(edge, "on the hypotenuse");
    _, corner := raycast(Ray3.{ origin = Vec3.{ 0, 0, 5 }, direction = Vec3.NEG_Z }, t);

    expect(corner, "on a corner");
    _, outside := raycast(Ray3.{ origin = Vec3.{ 3, 3, 5 }, direction = Vec3.NEG_Z }, t);

    expect(!outside, "outside");
    _, parallel := raycast(Ray3.{ origin = Vec3.{ 1, 1, 5 }, direction = Vec3.X }, t);

    expect(!parallel, "parallel");
    _, in_plane := raycast(Ray3.{ origin = Vec3.{ -1, 1, 0 }, direction = Vec3.X }, t);

    expect(!in_plane, "lying in the plane");
} @test

a_ray_hits_a_capsule_on_its_side_and_on_its_cap :: () {
    c := Capsule3.{ a = Vec3.ZERO, b = Vec3.{ 0, 2, 0 }, radius = 1 };
    side, ok := raycast(Ray3.{ origin = Vec3.{ 5, 1, 0 }, direction = Vec3.NEG_X }, c);

    expect(ok && side.distance == 4 && side.normal == Vec3.X, tprint("side %", side));
    cap, ok2 := raycast(Ray3.{ origin = Vec3.{ 0, 8, 0 }, direction = Vec3.NEG_Y }, c);

    expect(ok2 && cap.distance == 5 && cap.normal == Vec3.Y, tprint("cap %", cap));
    _, ok3 := raycast(Ray3.{ origin = Vec3.{ 5, 4, 0 }, direction = Vec3.NEG_X }, c);

    expect(!ok3, "above the capsule");
    along, ok4 := raycast(Ray3.{ origin = Vec3.{ 0, -9, 0 }, direction = Vec3.Y }, c);

    expect(ok4 && along.distance == 8, tprint("along the axis %", along));
} @test

shapes_in_two_dimensions_use_the_same_calls :: () {
    hit, ok := raycast(Ray2.{ origin = Vec2.{ -4, 0 }, direction = Vec2.X }, Circle.{ center = Vec2.ZERO, radius = 1 });

    expect(ok && hit.distance == 3 && hit.normal == Vec2.NEG_X, "circle");
    line, ok2 := raycast(Ray2.{ origin = Vec2.{ 0, 5 }, direction = Vec2.NEG_Y }, line_through(Line2, Vec2.ZERO, Vec2.X));

    expect(ok2 && line.distance == 5, "line");
    expect(overlaps(Circle.{ center = Vec2.ZERO, radius = 1 }, Aabb2.{ min = Vec2.{ 1, -1 }, max = Vec2.{ 2, 1 } }), "touching");
    expect(!overlaps(Circle.{ center = Vec2.ZERO, radius = 1 }, Aabb2.{ min = Vec2.{ 1.01, -1 }, max = Vec2.{ 2, 1 } }), "apart");
} @test

touching_shapes_overlap :: () {
    expect(overlaps(UNIT_BOX, Aabb3.{ min = Vec3.{ 1, -1, -1 }, max = Vec3.{ 3, 1, 1 } }), "boxes by a face");
    expect(overlaps(UNIT_BOX, Aabb3.{ min = Vec3.ONE, max = Vec3.{ 2, 2, 2 } }), "boxes by a corner");
    expect(overlaps(Sphere3.{ center = Vec3.{ 3, 0, 0 }, radius = 2 }, UNIT_BOX), "sphere and box");
    expect(overlaps(Sphere3.{ center = Vec3.{ 3, 0, 0 }, radius = 1 }, Sphere3.{ center = Vec3.ZERO, radius = 2 }), "spheres");
    expect(overlaps(Aabb3.{ min = Vec3.{ -9, -9, -9 }, max = Vec3.{ 9, 9, 9 } }, UNIT_BOX), "one inside the other");
    expect(overlaps(Capsule3.{ a = Vec3.{ 2, -5, 0 }, b = Vec3.{ 2, 5, 0 }, radius = 1 }, UNIT_BOX), "capsule by a face");
} @test

segments_in_two_dimensions_overlap_exactly_when_they_share_a_point :: () {
    cross := Segment2.{ a = Vec2.{ -1, -1 }, b = Vec2.ONE };
    other := Segment2.{ a = Vec2.{ -1, 1 }, b = Vec2.{ 1, -1 } };

    expect(overlaps(cross, other), "crossing");
    expect(overlaps(cross, Segment2.{ a = Vec2.ONE, b = Vec2.{ 3, 0 } }), "sharing an end");
    expect(!overlaps(cross, Segment2.{ a = Vec2.{ 2, 2 }, b = Vec2.{ 3, 3 } }), "collinear and apart");
    expect(overlaps(cross, Segment2.{ a = Vec2.{ 0.5, 0.5 }, b = Vec2.{ 3, 3 } }), "collinear and overlapping");
    expect(!overlaps(cross, Segment2.{ a = Vec2.{ 0, 1 }, b = Vec2.{ 1, 3 } }), "apart");
} @test

closest_points_of_parallel_and_degenerate_segments :: () {
    a := Segment3.{ a = Vec3.ZERO, b = Vec3.{ 4, 0, 0 } };
    parallel := Segment3.{ a = Vec3.{ 1, 2, 0 }, b = Vec3.{ 3, 2, 0 } };

    expect(distance_between(a, parallel) == 2, "parallel");
    apart := Segment3.{ a = Vec3.{ 6, 0, 0 }, b = Vec3.{ 9, 0, 0 } };

    expect(distance_between(a, apart) == 2, "collinear and apart");
    point := Segment3.{ a = Vec3.{ 1, 3, 0 }, b = Vec3.{ 1, 3, 0 } };
    p, q := closest_points(a, point);

    expect(p == Vec3.X && q == Vec3.{ 1, 3, 0 }, "a point");
    both := Segment3.{ a = Vec3.Y, b = Vec3.Y };

    expect(approx_equal(distance_between(both, point), 2.236068, 1.0e-5), "two points");
    expect(closest_point(point, Vec3.{ 5, 5, 5 }) == Vec3.{ 1, 3, 0 }, "closest point of a point segment");
} @test

a_degenerate_triangle_has_no_weights_but_still_has_a_closest_point :: () {
    flat := Triangle3.{ a = Vec3.ZERO, b = Vec3.{ 2, 0, 0 }, c = Vec3.{ 4, 0, 0 } };
    _, ok := barycentric(flat, Vec3.X);

    expect(!ok, "no barycentrics");
    expect(area(flat) == 0 && normal(flat) == Vec3.ZERO, "no area or normal");
    expect(closest_point(flat, Vec3.{ 3, 5, 0 }) == Vec3.{ 3, 0, 0 }, "closest point");
    expect(distance_to(flat, Vec3.{ 9, 0, 0 }) == 5, "beyond the end");
    expect(!contains(Triangle2.{ a = Vec2.ZERO, b = Vec2.X, c = Vec2.{ 2, 0 } }, Vec2.X), "a 2D sliver contains nothing");
} @test

closest_point_of_a_solid_is_the_point_inside_and_the_surface_outside :: () {
    s := Sphere3.{ center = Vec3.ZERO, radius = 2 };

    expect(closest_point(s, Vec3.{ 1, 1, 0 }) == Vec3.{ 1, 1, 0 }, "inside a sphere");
    expect(approx_equal(closest_point(s, Vec3.{ 0, 4, 0 }), Vec3.{ 0, 2, 0 }, 1.0e-6), "outside a sphere");
    expect(closest_point(s, Vec3.ZERO) == Vec3.ZERO, "at the center");
    turned := Obb3.{ center = Vec3.ZERO, half_extents = Vec3.{ 2, 1, 1 }, axes = rotation_z(Mat3, radians(cast(float) 90.0)) };

    expect(approx_equal(closest_point(turned, Vec3.{ 0, 5, 0 }), Vec3.{ 0, 2, 0 }, 1.0e-5), "turned box");
    expect(approx_equal(closest_point(turned, Vec3.{ 5, 0, 0 }), Vec3.{ 1, 0, 0 }, 1.0e-5), "turned box side");
    r := Ray3.{ origin = Vec3.ZERO, direction = Vec3.X };

    expect(closest_point(r, Vec3.{ -3, 2, 0 }) == Vec3.ZERO && closest_point(r, Vec3.{ 3, 2, 0 }) == Vec3.{ 3, 0, 0 }, "ray");
} @test

frustums_agree_for_both_depth_conventions_and_orthographic_views :: () {
    view := look_at_rh(Mat4, Vec3.{ 0, 0, 10 }, Vec3.ZERO, Vec3.Y);
    zo := frustum_zo(Frustum, perspective_rh_zo(Mat4, radians(cast(float) 90.0), 1, 1, 20) * view);
    no := frustum_no(Frustum, perspective_rh_no(Mat4, radians(cast(float) 90.0), 1, 1, 20) * view);

    for p: Vec3.[Vec3.ZERO, .{ 0, 0, 8.5 }, .{ 0, 0, 9.5 }, .{ 0, 0, -9 }, .{ 0, 0, -11 }, .{ 8, 0, 0 }, .{ 12, 0, 0 }, .{ 0, -8, 0 }, .{ 0, 12, 0 }] {
        expect(contains(zo, p) == contains(no, p), tprint("% differs between depth conventions", p));
    }

    expect(contains(zo, Vec3.ZERO) && !contains(zo, Vec3.{ 0, 0, 9.5 }) && !contains(zo, Vec3.{ 0, 0, -11 }) && !contains(zo, Vec3.{ 12, 0, 0 }), "perspective");

    ortho := frustum_zo(Frustum, orthographic_rh_zo(Mat4, -2, 2, -1, 1, 0, 10));

    expect(contains(ortho, Vec3.{ 1.9, 0.9, -5 }) && !contains(ortho, Vec3.{ 2.1, 0, -5 }) && !contains(ortho, Vec3.{ 0, 0, 1 }), "orthographic");

    for plane: zo.planes expect(is_normalized(plane.normal), "unit normals");
} @test

a_reverse_z_frustum_with_an_infinite_far_plane_still_culls :: () {
    f := frustum_zo(Frustum, perspective_infinite_reverse_rh_zo(Mat4, radians(cast(float) 90.0), 1, 1));
    expect(contains(f, Vec3.{ 0, 0, -1000000 }) && !contains(f, Vec3.{ 0, 0, 0.5 }) && !contains(f, Vec3.{ 5, 0, -1 }), "infinite reverse-Z");
} @test

classify_tells_inside_from_crossing_from_outside :: () {
    f := frustum_zo(Frustum, perspective_rh_zo(Mat4, radians(cast(float) 90.0), 1, 1, 10));

    expect(classify(f, Aabb3.{ min = Vec3.{ -0.5, -0.5, -5 }, max = Vec3.{ 0.5, 0.5, -4 } }) == .INSIDE, "inside");
    expect(classify(f, Aabb3.{ min = Vec3.{ -0.5, -0.5, -12 }, max = Vec3.{ 0.5, 0.5, -9 } }) == .INTERSECTING, "across the far plane");
    expect(classify(f, Aabb3.{ min = Vec3.{ -0.5, -0.5, -20 }, max = Vec3.{ 0.5, 0.5, -15 } }) == .OUTSIDE, "beyond the far plane");
    expect(classify(f, Aabb3.EMPTY) == .OUTSIDE, "empty");
    expect(classify(f, Obb3.{ center = Vec3.{ 0, 0, -5 }, half_extents = Vec3.{ 0.2, 0.2, 0.2 } }) == .INSIDE, "oriented box");
} @test

aabb_measures_and_combinations :: () {
    box := Aabb3.{ min = Vec3.{ 1, 2, 3 }, max = Vec3.{ 4, 6, 9 } };

    expect(center(box) == Vec3.{ 2.5, 4, 6 } && size(box) == Vec3.{ 3, 4, 6 } && half_extents(box) == Vec3.{ 1.5, 2, 3 }, "center and size");
    expect(volume(box) == 72 && surface_area(box) == 2 * (12 + 24 + 18), "volume and area");
    expect(longest_axis(box) == 2 && longest_axis(Aabb3.{ min = Vec3.ZERO, max = Vec3.ONE }) == 0, "longest axis");
    expect(contains(box, box) && contains(box, Aabb3.EMPTY) && !contains(Aabb3.EMPTY, box), "contains");
    expect(intersection(box, Aabb3.{ min = Vec3.{ 4, 0, 0 }, max = Vec3.{ 5, 9, 9 } }).min.x == 4, "touching intersection is flat");
    expect(inflate(box, 1).min == Vec3.{ 0, 1, 2 } && is_empty(inflate(Aabb3.EMPTY, 1)), "inflate");
    expect(corner(box, 5) == Vec3.{ 4, 2, 9 }, "corner");
    expect(volume(Aabb2.{ min = Vec2.ZERO, max = Vec2.{ 2, 3 } }) == 6 && surface_area(Aabb2.{ min = Vec2.ZERO, max = Vec2.{ 2, 3 } }) == 10, "2D");
} @test

transforming_boxes_and_spheres :: () {
    turned := transform(UNIT_BOX, rotation_y(Mat4, radians(cast(float) 45.0)));

    expect(approx_equal(turned.max, Vec3.{ cast(float) SQRT2, 1, cast(float) SQRT2 }, 1.0e-5), tprint("%", turned));
    scaled := transform(Aabb2.{ min = Vec2.ZERO, max = Vec2.ONE }, scale(Mat3, Vec2.{ -2, 3 }));

    expect(scaled == Aabb2.{ min = Vec2.{ -2, 0 }, max = Vec2.{ 0, 3 } }, tprint("negative scale %", scaled));
    s := transform(Sphere3.{ center = Vec3.X, radius = 1 }, scale(Affine3, Vec3.{ 1, 3, 2 }));

    expect(s.center == Vec3.X && s.radius == 3, "non-uniform scale grows to the largest");
} @test

bounds_of_each_shape :: () {
    expect(bounds(Obb3.{ center = Vec3.ZERO, half_extents = Vec3.{ 1, 2, 3 } }) == Aabb3.{ min = Vec3.{ -1, -2, -3 }, max = Vec3.{ 1, 2, 3 } }, "oriented box");
    expect(is_empty(bounding_aabb(Vec3.[])), "no points");
    s := bounding_sphere(Vec3.[]);

    expect(s.radius == 0 && s.center == Vec3.ZERO, "no points, sphere");
    one := bounding_sphere(Vec3.[.{ 1, 2, 3 }]);

    expect(one.radius == 0 && one.center == Vec3.{ 1, 2, 3 }, "one point");
} @test

planes_lines_and_constructors :: () {
    p := plane_through(Edge_Geometry.Plane3, Vec3.{ 0, 1, 0 }, Vec3.{ 1, 1, 0 }, Vec3.{ 0, 1, 1 });

    expect(p.normal == Vec3.NEG_Y || p.normal == Vec3.Y, "plane through three points");
    expect(plane_through(Edge_Geometry.Plane3, Vec3.ZERO, Vec3.X, Vec3.{ 2, 0, 0 }).normal == Vec3.ZERO, "collinear points");
    l := line_through(Line2, Vec2.{ 0, 1 }, Vec2.{ 1, 1 });

    expect(l.normal == Vec2.Y && l.offset == 1 && signed_distance(l, Vec2.{ 5, 4 }) == 3, "line");
    expect(flip(l).normal == Vec2.NEG_Y, "flip");
    expect(from_point_normal(Edge_Geometry.Plane3, Vec3.ONE, Vec3.ZERO).normal == Vec3.ZERO, "zero normal");
    r := ray_through(Ray3, Vec3.ZERO, Vec3.{ 0, 3, 4 });

    expect(approx_equal(r.direction, Vec3.{ 0, 0.6, 0.8 }, 1.0e-6), "ray through");
    expect(ray_through(Ray3, Vec3.X, Vec3.X).direction == Vec3.ZERO, "ray through its own origin");
    box := from_center_half_extents(Aabb2, Vec2.{ 1, 1 }, Vec2.{ 2, 3 });

    expect(box.min == Vec2.{ -1, -2 } && box.max == Vec2.{ 3, 4 }, "from center");
} @test

picking_with_a_camera_ray :: () {
    view := look_at_rh(Mat4, Vec3.{ 0, 0, 5 }, Vec3.ZERO, Vec3.Y);
    proj := perspective_rh_zo(Mat4, radians(cast(float) 90.0), 1, 0.5, 50);
    inverse_vp, ok := inverse(proj * view);

    expect(ok, "invertible");

    middle := ray_from_ndc_zo(inverse_vp, Vec2.ZERO);

    expect(approx_equal(middle.direction, Vec3.NEG_Z, 1.0e-5) && approx_equal(middle.origin, Vec3.{ 0, 0, 4.5 }, 1.0e-4), tprint("%", middle));

    corner := ray_from_ndc_zo(inverse_vp, Vec2.{ 1, 1 });
    hit, found := raycast(corner, Edge_Geometry.Plane3.{ normal = Vec3.Z, offset = 0 });

    expect(found && approx_equal(hit.point, Vec3.{ 5, 5, 0 }, 1.0e-3), tprint("the corner of the screen at the origin plane: %", hit));

    gl := perspective_rh_no(Mat4, radians(cast(float) 90.0), 1, 0.5, 50);
    inverse_gl, ok2 := inverse(gl * view);

    expect(ok2, "invertible");
    expect(approx_equal(ray_from_ndc_no(inverse_gl, Vec2.{ 1, 1 }).direction, corner.direction, 1.0e-4), "both depth conventions agree");
} @test

float64_shapes_work_the_same_way :: () {
    ray := DRay3.{ origin = DVec3.{ 0, 0, 10 }, direction = DVec3.NEG_Z };
    hit, ok := raycast(ray, DSphere3.{ center = DVec3.ZERO, radius = 2 });

    expect(ok && hit.distance == 8 && hit.normal == DVec3.Z, "sphere");
    expect(overlaps(DAabb3.{ min = DVec3.ZERO, max = DVec3.ONE }, DAabb3.{ min = DVec3.ONE, max = DVec3.{ 2, 2, 2 } }), "boxes");
    f := frustum_zo(DFrustum, perspective_rh_zo(DMat4, radians(90.0), 1, 1, 10));

    expect(contains(f, DVec3.{ 0, 0, -5 }), "frustum");
} @test

a_far_away_ray_still_tells_a_hit_from_a_miss :: () {
    sphere := Sphere3.{ center = Vec3.ZERO, radius = 1 };
    capsule := Capsule3.{ a = Vec3.{ 0, 0, -1 }, b = Vec3.{ 0, 0, 1 }, radius = 1 };

    for distance: float32.[1000, 10000] {
        for offset: float32.[1.1, 1.5, 2, 3] {
            ray := Ray3.{ origin = Vec3.{ -distance, offset, 0 }, direction = Vec3.X };
            _, on_sphere := raycast(ray, sphere);
            _, on_capsule := raycast(ray, capsule);

            expect(!on_sphere && !on_capsule, tprint("from % passing at %", distance, offset));
        }

        for offset: float32.[0, 0.5, 0.9] {
            ray := Ray3.{ origin = Vec3.{ -distance, offset, 0 }, direction = Vec3.X };
            wanted := distance - cast(float32) sqrt(cast(float32) (1 - offset * offset));
            hit, ok := raycast(ray, sphere);

            expect(ok && abs(hit.distance - wanted) < 0.01, tprint("sphere from % at %: %", distance, offset, hit));
            hit, ok = raycast(ray, capsule);
            expect(ok && abs(hit.distance - wanted) < 0.01, tprint("capsule from % at %: %", distance, offset, hit));
        }
    }
} @test

a_triangle_with_corners_on_one_line_meets_as_a_segment_or_a_point :: () {
    line :: (from: float32, to: float32, y: float32) -> Triangle3 {
        return .{ Vec3.{ from, y, 0 }, Vec3.{ (from + to) / 2, y, 0 }, Vec3.{ to, y, 0 } };
    }

    line2 :: (from: float32, to: float32) -> Triangle2 {
        return .{ Vec2.{ from, 0 }, Vec2.{ from, 0 }, Vec2.{ to, 0 } };
    }

    far_point := line(100, 100, 0);
    real := Triangle3.{ Vec3.ZERO, Vec3.X, Vec3.Y };
    box := Aabb3.{ min = Vec3.ZERO, max = Vec3.ONE };

    expect(!overlaps(line(0, 1, 0), line(5, 6, 0)), "two pieces of one line");
    expect(!overlaps(line(0, 1, 0), line(0, 1, 5)), "parallel lines");
    expect(!overlaps(line(0, 0, 0), far_point), "two points");
    expect(!overlaps(line(0, 0, 0), far_point, 0.1), "two points with a tolerance");
    expect(overlaps(line(0, 0, 0), far_point, 100), "two points within the tolerance");
    expect(!overlaps(far_point, real) && !overlaps(real, far_point), "a point and a triangle");
    expect(!overlaps(line(5, 6, 0), real), "a line in a triangle's plane");
    expect(!overlaps(line(5, 6, 0), box) && !overlaps(far_point, box), "a box");
    expect(!overlaps(line2(0, 1), line2(5, 6)), "2D pieces of one line");
    expect(!overlaps(line2(100, 100), line2(0, 0)), "2D points");

    expect(overlaps(line(0, 2, 0), line(1, 3, 0)), "pieces that share a part");
    expect(overlaps(line(0.25, 0.25, 0.25), real), "a point inside a triangle");
    expect(overlaps(line(-1, 2, 0.25), real), "a line across a triangle");
    expect(overlaps(line(0.5, 2, 0.5), box) && overlaps(line(0.5, 0.5, 0.5), box), "a line and a point in a box");
    expect(overlaps(line2(0, 2), line2(1, 3)), "2D pieces that share a part");

    // Corners that are on one line only up to rounding.
    slope := Vec3.{ 0.1, 0.7, 0.3 };
    near := Triangle3.{ slope, slope * 2, slope * 3 };
    beyond := Triangle3.{ slope * 7, slope * 8, slope * 9 };

    expect(!overlaps(near, beyond), "rounded corners");

    big := Triangle3.{ Vec3.ZERO, Vec3.X * 1.0e10, Vec3.Y * 1.0e10 };

    expect(overlaps(big, Aabb3.{ min = Vec3.{ -1, -1, -1 }, max = Vec3.ONE }), "a large triangle is not a line");
} @test

a_moved_sphere_is_enclosed_under_a_stretch_after_a_rotation_and_under_a_shear :: () {
    sheared := Mat4.IDENTITY;
    sheared.cols[1].x = 2;
    maps := Mat4.[
        scale(Mat4, Vec3.{ 3, 1, 1 }) * rotation_z(Mat4, 0.785),
        sheared,
        rotation_y(Mat4, 0.4) * sheared * scale(Mat4, Vec3.{ 1, 4, 2 }),
    ];

    for m, m_index: maps {
        moved := transform(Sphere3.{ center = Vec3.ZERO, radius = 1 }, m);
        reach: float32 = 0;

        for i: 0..90 for j : 0..180 {
            latitude := cast(float32) (i - 45) * PI / 90;
            longitude := cast(float32) j * PI / 90;
            point := Vec3.{ cos(latitude) * cos(longitude), cos(latitude) * sin(longitude), sin(latitude) };
            reach = max(reach, length(transform_point(m, point)));
        }

        expect(moved.radius >= reach * 0.999999, tprint("map %: radius % but points reach %", m_index, moved.radius, reach));
    }

    stretched := transform(Sphere3.{ center = Vec3.ZERO, radius = 1 }, maps[0]);

    expect(abs(stretched.radius - 3) < 1.0e-5, tprint("a stretch after a rotation is exact: %", stretched.radius));
} @test
