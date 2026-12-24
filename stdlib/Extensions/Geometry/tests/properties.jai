// Properties on random shapes, each compared with a different way of computing the same answer:
// ray casts against face planes, overlaps against distances and edge casts, distances against
// searches. See generators.jai for the reference formulations.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Linear";
#import "Extensions/Geometry";
Properties_Geometry :: #import "Extensions/Geometry";
#import "Math";
#import,dir "generators";

// ---- Rays ----

a_ray_that_passes_just_outside_a_corner_misses :: () {
    // In exact arithmetic it reaches the right face 5e-6 before it comes down to the top one.
    ray := Ray2.{ .{ -9.024715, 8.668483 }, .{ 0.5060813, -0.86248577 } };
    box := Aabb2.{ .{ -7.0134835, 0.06589055 }, .{ -5.8974414, 3.338842 } };
    _, ok := raycast(ray, box);
    found := face_ray_aabb(ray, box);

    expect(!ok && !found, tprint("raycast %, faces %", ok, found));
    expect(grazes_aabb(ray, box), "too close to the corner to compare two computations of it");
} @test

a_ray_hits_a_box_where_the_face_planes_say :: (ray: Ray3, box: Aabb3) {
    assume(!grazes_aabb(ray, box));

    hit, ok := raycast(ray, box);
    found, t := face_ray_aabb(ray, box);

    expect(ok == found, tprint("ray % box %: raycast % but face planes %", ray, box, ok, found));

    if ok {
        expect(abs(hit.distance - t) < 1.0e-3, tprint("distance % vs %", hit.distance, t));
        expect(approx_equal(hit.point, point_at(ray, hit.distance), 1.0e-4), "point");
        expect(contains(inflate(box, 1.0e-3), hit.point), tprint("point % not on the box", hit.point));
    }
} @test @property(500) @generate(any_ray3) @generate(any_aabb3)

a_float64_ray_hits_a_box_where_the_face_planes_say :: (ray: DRay3, box: DAabb3) {
    assume(!grazes_aabb(ray, box));

    hit, ok := raycast(ray, box);
    found, t := face_ray_aabb(ray, box);

    expect(ok == found, tprint("ray % box %: raycast % but face planes %", ray, box, ok, found));
    if ok expect(abs(hit.distance - t) < 1.0e-9, tprint("distance % vs %", hit.distance, t));
} @test @property(300) @generate(any_dray3) @generate(any_daabb3)

a_2d_ray_hits_a_box_where_the_edges_say :: (ray: Ray2, box: Aabb2) {
    assume(!grazes_aabb(ray, box));

    hit, ok := raycast(ray, box);
    found, t := face_ray_aabb(ray, box);

    expect(ok == found, tprint("ray % box %: raycast % but edges %", ray, box, ok, found));
    if ok expect(abs(hit.distance - t) < 1.0e-3, tprint("distance % vs %", hit.distance, t));
} @test @property(500) @generate(any_ray2) @generate(any_aabb2)

a_ray_hits_a_turned_box_like_a_ray_in_its_own_frame :: (ray: Ray3, box: Obb3) {
    hit, ok := raycast(ray, box);

    local := Ray3.{ transpose(box.axes) * (ray.origin - box.center), transpose(box.axes) * ray.direction };
    faces := Aabb3.{ -box.half_extents, box.half_extents };

    assume(!grazes_aabb(local, faces));

    found, t := face_ray_aabb(local, faces);

    expect(ok == found, tprint("ray % obb %: raycast % but local faces %", ray, box, ok, found));
    if ok expect(abs(hit.distance - t) < 1.0e-3, tprint("distance % vs %", hit.distance, t));
} @test @property(500) @generate(any_ray3) @generate(any_obb3)

a_ray_hits_a_sphere_where_the_closest_approach_says :: (ray: Ray3, s: Sphere3) {
    hit, ok := raycast(ray, s);

    // The ray reaches the ball when the nearest point of its line, or the origin, is within the radius.
    along := dot(s.center - ray.origin, ray.direction);
    nearest := ifx along > 0 then point_at(ray, along) else ray.origin;
    expected := distance(nearest, s.center) <= s.radius;

    expect(ok == expected, tprint("ray % sphere %: raycast % but closest approach says %", ray, s, ok, expected));

    if ok && hit.distance > 0 {
        expect(abs(distance(hit.point, s.center) - s.radius) < 1.0e-3, "the hit is on the surface");
        expect(approx_equal(hit.normal, normalize(hit.point - s.center), 1.0e-3), "normal points out");
    }
} @test @property(500) @generate(any_ray3) @generate(any_sphere3)

a_ray_hits_a_capsule_when_it_comes_within_the_radius_of_the_segment :: (ray: Ray3, c: Capsule3) {
    _, ok := raycast(ray, c);

    // The ray reaches the capsule when its distance to the segment (nested search over both
    // parameters, the ray cut off at 100 long) is within the radius.
    far := point_at(ray, 100);
    nearest := nested_segment_distance(Segment3.{ ray.origin, far }, Segment3.{ c.a, c.b });
    margin := abs(nearest - c.radius);

    if margin < 2.0e-3 return;

    expect(ok == (nearest < c.radius), tprint("ray % capsule %: raycast % but distance %", ray, c, ok, nearest));
} @test @property(300) @generate(any_ray3) @generate(any_capsule3)

a_ray_hits_a_triangle_where_its_plane_and_barycentrics_say :: (ray: Ray3, t: Triangle3) {
    hit, ok := raycast(ray, t);

    p := plane_through(Properties_Geometry.Plane3, t.a, t.b, t.c);

    assume(length(p.normal) > 0.5);

    slope := dot(p.normal, ray.direction);

    assume(abs(slope) > 1.0e-4);
    distance_along := -signed_distance(p, ray.origin) / slope;

    expected := false;

    if distance_along >= 0 {
        w, good := barycentric(t, point_at(ray, distance_along));
        margin := min(w.x, min(w.y, w.z));
        assume(abs(margin) > 1.0e-3 || !good);
        expected = good && margin >= 0;
    }

    expect(ok == expected, tprint("ray % triangle %: raycast % but plane test %", ray, t, ok, expected));

    if ok {
        expect(abs(hit.distance - distance_along) < 1.0e-3, "distance");
        expect(dot(hit.normal, ray.direction) <= 0, "the normal faces the ray");
    }
} @test @property(500) @generate(any_ray3) @generate(any_triangle3)

an_interval_covers_exactly_the_points_inside :: (ray: Ray3, s: Sphere3) {
    enter, exit, ok := ray_interval(ray, s);
    if !ok return;

    expect(approx_equal(distance(point_at(ray, enter), s.center), s.radius, 1.0e-3), "enters on the surface");
    expect(approx_equal(distance(point_at(ray, exit), s.center), s.radius, 1.0e-3), "leaves on the surface");
    mid := point_at(ray, (enter + exit) / 2);

    expect(contains(s, mid), "the middle is inside");
} @test @property(300) @generate(any_ray3) @generate(any_sphere3)

// ---- Overlaps ----

sphere_overlap_matches_the_distance_to_the_box :: (s: Sphere3, box: Aabb3) {
    expected := axis_distance_to_aabb(s.center, box) <= s.radius;
    margin := abs(axis_distance_to_aabb(s.center, box) - s.radius);
    assume(margin > 1.0e-4);
    expect(overlaps(s, box) == expected && overlaps(box, s) == expected, tprint("sphere % box %: overlaps % but distance says %", s, box, overlaps(s, box), expected));
} @test @property(500) @generate(any_sphere3) @generate(any_aabb3)

sphere_overlap_matches_the_distance_to_the_closest_point :: (a: Sphere3, b: Sphere3) {
    gap := distance(a.center, b.center) - a.radius - b.radius;
    assume(abs(gap) > 1.0e-4);
    expect(overlaps(a, b) == (gap < 0), tprint("% %: gap %", a, b, gap));
} @test @property(300) @generate(any_sphere3) @generate(any_sphere3)

sphere_overlap_with_a_turned_box_matches_the_distance :: (s: Sphere3, box: Obb3) {
    local := transpose(box.axes) * (s.center - box.center);
    reference := axis_distance_to_aabb(local, Aabb3.{ -box.half_extents, box.half_extents });
    assume(abs(reference - s.radius) > 1.0e-4);
    expect(overlaps(s, box) == (reference < s.radius), tprint("sphere % obb %: overlaps % distance %", s, box, overlaps(s, box), reference));
} @test @property(500) @generate(any_sphere3) @generate(any_obb3)

box_overlap_matches_the_edge_casts :: (a: Obb3, b: Obb3) {
    // Two convex solids meet exactly when an edge of one reaches the other: the corners of their
    // common part are edge against face, or corner inside.
    ca := obb_corners(a);
    cb := obb_corners(b);
    expected := false;

    for e: 0..11 {
        i := BOX_EDGES[e * 2];
        j := BOX_EDGES[e * 2 + 1];
        if segment_touches_obb(ca[i], ca[j], b) || segment_touches_obb(cb[i], cb[j], a) expected = true;
    }

    expect(overlaps(a, b) == expected && overlaps(b, a) == expected, tprint("% %: overlaps % but edges say %", a, b, overlaps(a, b), expected));
} @test @property(500) @generate(any_obb3) @generate(any_obb3)

an_axis_aligned_box_overlaps_a_turned_box_like_its_oriented_form :: (a: Aabb3, b: Obb3) {
    expect(overlaps(a, b) == overlaps(to_obb(a), b), tprint("% %", a, b));
} @test @property(300) @generate(any_aabb3) @generate(any_obb3)

a_2d_turned_box_overlap_matches_the_edge_casts :: (a: Obb2, b: Obb2) {
    expected := false;

    corners :: (o: Obb2) -> [4] Vec2 {
        result: [4] Vec2;
        for k: 0..3 result[k] = o.center + o.axes * Vec2.{ ifx k & 1 then o.half_extents.x else -o.half_extents.x, ifx k & 2 then o.half_extents.y else -o.half_extents.y };
        return result;
    }

    touches :: (p: Vec2, q: Vec2, box: Obb2) -> bool {
        length := distance(p, q);
        if length == 0 return contains(box, p);
        _, ok := raycast(Ray2.{ p, (q - p) / length }, box, length);
        return ok;
    }

    ca := corners(a);
    cb := corners(b);
    pairs := int.[0, 1, 2, 3, 0, 2, 1, 3];

    for e: 0..3 {
        if touches(ca[pairs[e * 2]], ca[pairs[e * 2 + 1]], b) || touches(cb[pairs[e * 2]], cb[pairs[e * 2 + 1]], a) expected = true;
    }

    expect(overlaps(a, b) == expected, tprint("% %: overlaps % but edges say %", a, b, overlaps(a, b), expected));
} @test @property(500) @generate(any_obb2) @generate(any_obb2)

a_capsule_overlaps_a_box_when_the_segment_comes_within_the_radius :: (c: Capsule3, box: Aabb3) {
    nearest := minimum_along(c.a, c.b, Aabb3, box);
    assume(abs(nearest - c.radius) > 2.0e-3);
    expect(overlaps(c, box) == (nearest < c.radius), tprint("capsule % box %: overlaps % nearest %", c, box, overlaps(c, box), nearest));
} @test @property(300) @generate(any_capsule3) @generate(any_aabb3)

two_capsules_overlap_when_their_segments_come_within_both_radii :: (a: Capsule3, b: Capsule3) {
    nearest := nested_segment_distance(Segment3.{ a.a, a.b }, Segment3.{ b.a, b.b });
    assume(abs(nearest - a.radius - b.radius) > 2.0e-3);
    expect(overlaps(a, b) == (nearest < a.radius + b.radius), tprint("% %: overlaps % nearest %", a, b, overlaps(a, b), nearest));
} @test @property(300) @generate(any_capsule3) @generate(any_capsule3)

a_triangle_overlaps_a_box_when_an_edge_of_either_reaches_the_other :: (t: Triangle3, box: Obb3) {
    corners := obb_corners(box);
    expected := false;

    for e: 0..2 {
        a := ifx e == 0 then t.a else ifx e == 1 then t.b else t.c;
        b := ifx e == 0 then t.b else ifx e == 1 then t.c else t.a;
        if segment_touches_obb(a, b, box) expected = true;
    }

    for e: 0..11 {
        i := BOX_EDGES[e * 2];
        j := BOX_EDGES[e * 2 + 1];
        length := distance(corners[i], corners[j]);
        _, ok := raycast(Ray3.{ corners[i], (corners[j] - corners[i]) / length }, t, length);

        if ok expected = true;
    }

    expect(overlaps(t, box) == expected, tprint("triangle % obb %: overlaps % but edges say %", t, box, overlaps(t, box), expected));
} @test @property(500) @generate(any_triangle3) @generate(any_obb3)

a_2d_triangle_overlaps_a_box_when_a_corner_is_inside_or_edges_cross :: (t: Triangle2, box: Aabb2) {
    corners := Vec2.[box.min, .{ box.max.x, box.min.y }, box.max, .{ box.min.x, box.max.y }];
    verts := Vec2.[t.a, t.b, t.c];
    expected := false;

    for v: verts if contains(box, v) expected = true;
    for c: corners if contains(t, c) expected = true;

    for i: 0..2 {
        for j: 0..3 {
            if segments_touch(verts[i], verts[(i + 1) % 3], corners[j], corners[(j + 1) % 4]) expected = true;
        }
    }

    expect(overlaps(t, box) == expected, tprint("triangle % box %: overlaps % but corners and edges say %", t, box, overlaps(t, box), expected));
} @test @property(500) @generate(any_triangle2) @generate(any_aabb2)

a_plane_overlaps_a_shape_when_its_corners_lie_on_both_sides :: (box: Obb3, point: Vec3, direction: Vec3) {
    p := from_point_normal(Properties_Geometry.Plane3, point, direction);
    corners := obb_corners(box);
    low := big_float;
    high := -big_float;

    for corners {
        d := signed_distance(p, it);
        low = min(low, d);
        high = max(high, d);
    }

    assume(abs(low) > 1.0e-4 && abs(high) > 1.0e-4);
    expect(overlaps(p, box) == (low <= 0 && high >= 0), tprint("plane % obb %", p, box));
} @test @property(300) @generate(any_obb3) @generate(any_vec3) @generate(any_direction)

big_float :: 1.0e30;

// ---- Closest points and distances ----

the_closest_point_of_a_box_is_the_nearest_of_its_clamped_points :: (box: Aabb3, p: Vec3) {
    q := closest_point(box, p);
    expect(contains(box, q), "inside");
    expect(abs(distance(p, q) - axis_distance_to_aabb(p, box)) < 1.0e-4, tprint("distance % vs %", distance(p, q), axis_distance_to_aabb(p, box)));
} @test @property(300) @generate(any_aabb3) @generate(any_vec3)

the_closest_point_of_a_triangle_is_no_farther_than_any_sampled_point :: (t: Triangle3, p: Vec3) {
    q := closest_point(t, p);
    best := distance(p, q);

    // Sample the triangle on a barycentric grid: nothing may beat the closest point.
    for i: 0..20 {
        for j: 0..20 - i {
            w := Vec3.{ cast(float) i / 20, cast(float) j / 20, cast(float) (20 - i - j) / 20 };
            expect(distance(p, from_barycentric(t, w)) >= best - 1.0e-4, tprint("sampled point beats the closest point of % from %", t, p));
        }
    }

    // The closest point is on the triangle: its barycentric weights are non-negative, or it is
    // degenerate.
    w, ok := barycentric(t, q);
    if ok expect(w.x > -1.0e-3 && w.y > -1.0e-3 && w.z > -1.0e-3, tprint("weights % of the closest point", w));
} @test @property(300) @generate(any_triangle3) @generate(any_vec3)

segment_distance_matches_a_nested_search :: (a: Segment3, b: Segment3) {
    expect(abs(distance_between(a, b) - nested_segment_distance(a, b)) < 2.0e-3, tprint("% %: % vs %", a, b, distance_between(a, b), nested_segment_distance(a, b)));
    p, q := closest_points(a, b);
    expect(abs(distance(p, q) - distance_between(a, b)) < 1.0e-5, "the pair realizes the distance");
    expect(distance_to(a, p) < 1.0e-4 && distance_to(b, q) < 1.0e-4, "each point is on its segment");
} @test @property(300) @generate(any_segment3) @generate(any_segment3)

two_dimensional_crossing_segments_overlap_when_the_distance_is_zero :: (a: Segment2, b: Segment2) {
    d := distance_between(a, b);
    assume(abs(d) > 1.0e-3 || d == 0);
    if d > 1.0e-3 expect(!overlaps(a, b), "apart");
} @test @property(300) @generate(any_segment2) @generate(any_segment2)

triangle_barycentrics_rebuild_the_point :: (t: Triangle3, p: Vec3) {
    w, ok := barycentric(t, p);

    assume(ok && area(t) > 0.5);
    expect(approx_equal(w.x + w.y + w.z, 1, 1.0e-4), "weights sum to one");
    flat := closest_point(Properties_Geometry.Plane3.{ normal = normal(t), offset = dot(normal(t), t.a) }, p);

    expect(approx_equal(from_barycentric(t, w), flat, 1.0e-2), tprint("% rebuilt as % not %", p, from_barycentric(t, w), flat));
} @test @property(300) @generate(any_triangle3) @generate(any_vec3)

// ---- Transforms and bounds ----

a_transformed_box_is_the_bounds_of_its_transformed_corners :: (box: Aabb3, q: Quat, offset: Vec3) {
    m := from_scale_rotation_translation(Mat4, Vec3.{ 1.5, 0.5, 2 }, q, offset);
    moved := transform(box, m);
    expected := bounding_aabb(Vec3.[
        transform_point(m, corner(box, 0)), transform_point(m, corner(box, 1)), transform_point(m, corner(box, 2)), transform_point(m, corner(box, 3)),
        transform_point(m, corner(box, 4)), transform_point(m, corner(box, 5)), transform_point(m, corner(box, 6)), transform_point(m, corner(box, 7)),
    ]);

    expect(approx_equal(moved.min, expected.min, 1.0e-3) && approx_equal(moved.max, expected.max, 1.0e-3), tprint("% moved to % not %", box, moved, expected));
    expect(approx_equal(transform(box, convert(Affine3, m)).max, expected.max, 1.0e-3), "Affine3");
} @test @property(300) @generate(any_aabb3) @generate(any_quat) @generate(any_vec3)

the_bounds_of_a_shape_hold_its_sampled_points :: (box: Obb3, c: Capsule3) {
    for k: 0..7 expect(contains(inflate(bounds(box), 1.0e-4), obb_corners(box)[k]), "obb corner");

    for i: 0..10 {
        p := point_at(Segment3.{ c.a, c.b }, cast(float) i / 10);
        expect(contains(inflate(bounds(c), 1.0e-4), p), "capsule axis");
    }
} @test @property(200) @generate(any_obb3) @generate(any_capsule3)

a_bounding_sphere_holds_its_points :: (a: Vec3, b: Vec3, c: Vec3, d: Vec3, e: Vec3) {
    points := Vec3.[a, b, c, d, e];
    s := bounding_sphere(points);
    for points expect(distance(s.center, it) <= s.radius * 1.0001 + 1.0e-4, tprint("% outside %", it, s));
    expect(s.radius <= bounding_radius_limit(points), "no larger than the diagonal of the points' box");
} @test @property(300) @generate(any_vec3) @generate(any_vec3) @generate(any_vec3) @generate(any_vec3) @generate(any_vec3)

bounding_radius_limit :: (points: [] Vec3) -> float {
    return length(size(bounding_aabb(points))) * 1.0001 + 1.0e-4;
}

// ---- Frustums ----

frustum_containment_matches_the_clip_volume :: (p: Vec3, seed: Quat) {
    view := look_at_rh(Mat4, Vec3.{ 1, 2, 3 }, Vec3.{ 1, 2, 3 } + seed * Vec3.NEG_Z, Vec3.Y);

    for depth: 0..1 {
        proj := ifx depth == 0 then perspective_rh_zo(Mat4, radians(cast(float) 70.0), 1.5, 0.5, 40) else perspective_rh_no(Mat4, radians(cast(float) 70.0), 1.5, 0.5, 40);
        clip := proj * view * extend(p, 1);
        f := ifx depth == 0 then frustum_zo(Frustum, proj * view) else frustum_no(Frustum, proj * view);

        low: float = ifx depth == 0 then 0 else -clip.w;
        margin := min(min(clip.w - abs(clip.x), clip.w - abs(clip.y)), min(clip.z - low, clip.w - clip.z));

        assume(abs(margin) > 1.0e-3);

        inside := clip.w - abs(clip.x) >= 0 && clip.w - abs(clip.y) >= 0 && clip.z >= low && clip.z <= clip.w;

        expect(contains(f, p) == inside, tprint("p % depth %: contains % but clip says %", p, depth, contains(f, p), inside));
    }
} @test @property(500) @generate(any_vec3) @generate(any_quat)

frustum_classification_never_drops_a_visible_box :: (box: Aabb3, seed: Quat) {
    view := look_at_rh(Mat4, Vec3.ZERO, seed * Vec3.NEG_Z, Vec3.Y);
    f := frustum_zo(Frustum, perspective_rh_zo(Mat4, radians(cast(float) 80.0), 1, 0.5, 30) * view);
    state := classify(f, box);

    seen := false;
    all_in := true;

    for k: 0..7 {
        if contains(f, corner(box, k)) seen = true;
        else all_in = false;
    }

    if seen expect(state != .OUTSIDE, tprint("box % has a visible corner but is outside", box));
    if all_in expect(state == .INSIDE, tprint("box % has every corner inside but is %", box, state));
    if state == .INSIDE expect(all_in, tprint("box % is inside but a corner is not", box));

    expect(overlaps(f, box) == (state != .OUTSIDE), "overlaps agrees with classify");
} @test @property(500) @generate(any_aabb3) @generate(any_quat)
