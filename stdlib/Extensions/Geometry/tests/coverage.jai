// The parts of the shape and query matrix that 2D and 3D, and the shapes among themselves, share:
// ray casts against 2D triangles, 2D segments and frustums, frustum tests of capsules, segments and
// triangles, frustum corners from every projection Linear builds, and a light frustum fitted to a box.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Linear";
#import "Extensions/Geometry";
#import "Math";

// ---- 2D triangles ----

a_ray_hits_a_2d_triangle_from_either_winding :: () {
    ccw := Triangle2.{ Vec2.{ 0, 0 }, Vec2.{ 4, 0 }, Vec2.{ 0, 4 } };
    cw := Triangle2.{ ccw.a, ccw.c, ccw.b };

    for t: Triangle2.[ccw, cw] {
        hit, ok := raycast(Ray2.{ Vec2.{ -2, 1 }, Vec2.X }, t);

        expect(ok && hit.distance == 2 && hit.point == Vec2.{ 0, 1 } && hit.normal == Vec2.NEG_X, tprint("from the left: % %", ok, hit));

        hit, ok = raycast(Ray2.{ Vec2.{ 1, -3 }, Vec2.Y }, t);
        expect(ok && hit.distance == 3 && hit.normal == Vec2.NEG_Y, "from below");

        // Through the slanted side.
        hit, ok = raycast(Ray2.{ Vec2.{ 6, 1 }, Vec2.NEG_X }, t);
        expect(ok && approx_equal(hit.distance, 3, 1.0e-5) && approx_equal(hit.point, Vec2.{ 3, 1 }, 1.0e-5) && approx_equal(hit.normal, normalize(Vec2.{ 1, 1 }), 1.0e-5), tprint("from the right: %", hit));

        _, ok = raycast(Ray2.{ Vec2.{ -2, 5 }, Vec2.X }, t);
        expect(!ok, "above the triangle");

        _, ok = raycast(Ray2.{ Vec2.{ 6, 1 }, Vec2.X }, t);
        expect(!ok, "pointing away");

        _, ok = raycast(Ray2.{ Vec2.{ -2, 1 }, Vec2.X }, t, 1.5);
        expect(!ok, "beyond max_distance");

        // Inside: a hit at distance 0 with no normal, and the way out from ray_interval.
        inside := Ray2.{ Vec2.{ 1, 1 }, Vec2.X };

        hit, ok = raycast(inside, t);
        enter, exit, interval_ok := ray_interval(inside, t);

        expect(ok && hit.distance == 0 && hit.normal == Vec2.ZERO && hit.point == inside.origin, "inside");
        expect(interval_ok && enter == -1 && exit == 2, tprint("interval % %", enter, exit));

        // Along an edge and through a corner: shapes are closed.
        _, ok = raycast(Ray2.{ Vec2.{ -3, 0 }, Vec2.X }, t);
        expect(ok, "along the bottom edge");
        hit, ok = raycast(Ray2.{ Vec2.{ -3, 4 }, Vec2.X }, t);
        expect(ok && hit.distance == 3, "touching the top corner");
    }

    _, ok := raycast(Ray2.{ Vec2.{ -1, 0 }, Vec2.X }, Triangle2.{ Vec2.ZERO, Vec2.X, Vec2.{ 2, 0 } });

    expect(!ok, "a triangle with no area is never hit");
} @test

a_ray_hits_a_2d_segment_where_the_lines_cross :: () {
    s := Segment2.{ Vec2.{ 0, -1 }, Vec2.{ 0, 3 } };

    hit, ok := raycast(Ray2.{ Vec2.{ -4, 1 }, Vec2.X }, s);

    expect(ok && hit.distance == 4 && hit.point == Vec2.{ 0, 1 } && hit.normal == Vec2.NEG_X, tprint("%", hit));

    // From the other side the normal faces the ray.
    hit, ok = raycast(Ray2.{ Vec2.{ 4, 1 }, Vec2.NEG_X }, s);
    expect(ok && hit.distance == 4 && hit.normal == Vec2.X, "other side");

    _, ok = raycast(Ray2.{ Vec2.{ -4, 3.5 }, Vec2.X }, s);
    expect(!ok, "past the end");

    _, ok = raycast(Ray2.{ Vec2.{ -4, 3 }, Vec2.X }, s);
    expect(ok, "through an endpoint");

    _, ok = raycast(Ray2.{ Vec2.{ 4, 1 }, Vec2.X }, s);
    expect(!ok, "pointing away");

    _, ok = raycast(Ray2.{ Vec2.{ -4, 1 }, Vec2.X }, s, 3);
    expect(!ok, "beyond max_distance");

    _, ok = raycast(Ray2.{ Vec2.{ -4, 1 }, Vec2.Y }, s);
    expect(!ok, "parallel");

    _, ok = raycast(Ray2.{ Vec2.{ 0, -5 }, Vec2.Y }, s);
    expect(!ok, "along the segment, which has no single entry point");

    hit, ok = raycast(Ray2.{ Vec2.{ 0, 1 }, Vec2.X }, s);
    expect(ok && hit.distance == 0 && hit.point == Vec2.{ 0, 1 }, "starting on the segment");

    _, ok = raycast(Ray2.{ Vec2.{ -4, 1 }, Vec2.X }, Segment2.{ Vec2.ONE, Vec2.ONE });
    expect(!ok, "a point segment");
} @test

// The nearest hit with the edges of a 2D triangle, each cast on its own.
edge_cast_distance :: (ray: Ray2, t: Triangle2) -> float32, bool {
    best: float32 = 0;
    found := false;

    for edge: Segment2.[.{ t.a, t.b }, .{ t.b, t.c }, .{ t.c, t.a }] {
        hit, ok := raycast(ray, edge);

        if ok && (!found || hit.distance < best) {
            best = hit.distance;
            found = true;
        }
    }

    return best, found;
}

a_ray_hits_a_2d_triangle_where_the_edge_casts_say :: (ray: Ray2, t: Triangle2) {
    assume(abs(area(t)) > 0.2);

    // Skip rays that pass within a hair of a corner or start on an edge, where each formulation
    // may round the other way.
    for c: Vec2.[t.a, t.b, t.c] assume(abs(perp_dot(c - ray.origin, ray.direction)) > 1.0e-3);

    for edge: Segment2.[.{ t.a, t.b }, .{ t.b, t.c }, .{ t.c, t.a }] assume(distance_to(edge, ray.origin) > 1.0e-3);

    hit, ok := raycast(ray, t);
    inside := contains(t, ray.origin);
    through, found := edge_cast_distance(ray, t);

    expect(ok == (inside || found), tprint("ray % triangle %: raycast % inside % edges %", ray, t, ok, inside, found));

    if ok && !inside {
        expect(abs(hit.distance - through) < 1.0e-3, tprint("distance % vs %", hit.distance, through));
        expect(dot(hit.normal, ray.direction) <= 0 && approx_equal(length(hit.normal), 1, 1.0e-4), "a unit normal facing the ray");
    }

    if ok && inside expect(hit.distance == 0 && hit.normal == Vec2.ZERO, "inside is a hit at 0");
} @test @property(600) @generate(any_ray2) @generate(any_triangle2)

// ---- Frustums ----

a_ray_hits_an_orthographic_frustum_like_the_box_it_is :: (ray: Ray3, box: Aabb3) {
    // Looking down -Z from the origin, the orthographic frustum is the box with z from -far to -near.
    f := frustum_no(Frustum, orthographic_rh_no(Mat4, box.min.x, box.max.x, box.min.y, box.max.y, -box.max.z, -box.min.z));

    hit, ok := raycast(ray, f);
    want, want_ok := raycast(ray, box);

    // Rays that graze a face or an edge can round either way.
    assume(abs(hit.distance - want.distance) < 1.0e-2 || ok == want_ok);

    expect(ok == want_ok, tprint("ray % box %: frustum % box %", ray, box, ok, want_ok));
    if ok expect(abs(hit.distance - want.distance) < 1.0e-3 && approx_equal(hit.normal, want.normal, 1.0e-3), tprint("hit % vs %", hit, want));
} @test @property(500) @generate(any_ray3) @generate(any_aabb3)

a_ray_meets_a_perspective_frustum_where_its_planes_say :: (ray: Ray3, seed: Quat) {
    view := look_at_rh(Mat4, Vec3.{ 1, 2, 3 }, Vec3.{ 1, 2, 3 } + seed * Vec3.NEG_Z, Vec3.Y);
    f := frustum_zo(Frustum, perspective_rh_zo(Mat4, radians(cast(float) 70.0), 1.5, 0.5, 40) * view);

    hit, ok := raycast(ray, f);

    if ok {
        // The hit is on the surface: inside every plane, and on one of them.
        nearest: float32 = 1.0e9;

        for f.planes {
            d := signed_distance(it, hit.point);
            expect(d > -2.0e-3, tprint("hit % is outside a plane by %", hit.point, d));
            nearest = min(nearest, abs(d));
        }

        expect(hit.distance == 0 && contains(f, ray.origin) || nearest < 2.0e-3, tprint("hit % is not on the frustum", hit.point));
    } else {
        // No hit: no point along the ray is clearly inside.
        for k: 0..399 {
            p := point_at(ray, cast(float32) k * 0.5);
            clear := true;

            for f.planes if signed_distance(it, p) < 1.0e-2 clear = false;

            expect(!clear, tprint("the ray % passes through the frustum at % but raycast missed", ray, p));
        }
    }

    enter, exit, interval_ok := ray_interval(ray, f);

    expect(interval_ok == ok, "the interval agrees with the cast");

    if interval_ok && exit - max(enter, 0) > 0.05 {
        mid := point_at(ray, (max(enter, 0) + exit) * 0.5);

        for f.planes expect(signed_distance(it, mid) > -2.0e-3, "the middle of the interval is inside");
    }
} @test @property(400) @generate(any_ray3) @generate(any_quat)

a_ray_starting_inside_a_frustum_hits_at_zero :: () {
    f := frustum_zo(Frustum, perspective_rh_zo(Mat4, radians(cast(float) 90.0), 1, 1, 10));
    ray := Ray3.{ Vec3.{ 0, 0, -5 }, Vec3.NEG_Z };

    hit, ok := raycast(ray, f);
    enter, exit, interval_ok := ray_interval(ray, f);

    expect(ok && hit.distance == 0 && hit.normal == Vec3.ZERO, "inside");
    expect(interval_ok && approx_equal(enter, -4, 1.0e-5) && approx_equal(exit, 5, 1.0e-5), tprint("interval % %", enter, exit));

    hit, ok = raycast(Ray3.{ Vec3.ZERO, Vec3.NEG_Z }, f);
    expect(ok && approx_equal(hit.distance, 1, 1.0e-5) && approx_equal(hit.normal, Vec3.Z, 1.0e-5), tprint("into the near plane: %", hit));

    _, ok = raycast(Ray3.{ Vec3.{ 0, 0, 5 }, Vec3.Z }, f);
    expect(!ok, "away from the frustum");

    // A frustum with an infinite far plane is open: a ray along the axis enters and never leaves.
    open := frustum_zo(Frustum, perspective_infinite_reverse_rh_zo(Mat4, radians(cast(float) 90.0), 1, 1));

    hit, ok = raycast(Ray3.{ Vec3.ZERO, Vec3.NEG_Z }, open);
    enter, exit, interval_ok = ray_interval(Ray3.{ Vec3.ZERO, Vec3.NEG_Z }, open);
    expect(ok && approx_equal(hit.distance, 1, 1.0e-5) && interval_ok && exit == FLOAT32_INFINITY, tprint("open frustum: % %", hit, exit));
} @test

// ---- Frustum tests of capsules, segments and triangles ----

// Points along a shape, enough to find out whether any part of it is in view.
sample_segment :: (s: Segment3) -> [21] Vec3 {
    points: [21] Vec3;
    for 0..20 points[it] = point_at(s, cast(float32) it / 20);
    return points;
}

a_segment_classifies_by_where_its_points_lie :: (s: Segment3, seed: Quat) {
    view := look_at_rh(Mat4, Vec3.ZERO, seed * Vec3.NEG_Z, Vec3.Y);
    f := frustum_zo(Frustum, perspective_rh_zo(Mat4, radians(cast(float) 80.0), 1, 0.5, 30) * view);
    state := classify(f, s);

    seen := false;
    all_in := true;

    for p: sample_segment(s) {
        if contains(f, p) seen = true;
        else all_in = false;
    }

    // Never drops a visible one, and INSIDE means every point is.
    if seen expect(state != .OUTSIDE, tprint("segment % is visible but classified outside", s));

    if state == .INSIDE {
        for p: sample_segment(s) {
            for f.planes expect(signed_distance(it, p) > -1.0e-3, "inside means every point is in view");
        }
    }

    expect(overlaps(f, s) == (state != .OUTSIDE) && overlaps(s, f) == overlaps(f, s), "overlaps agrees with classify");
} @test @property(500) @generate(any_segment3) @generate(any_quat)

a_capsule_classifies_by_where_its_axis_lies :: (c: Capsule3, seed: Quat) {
    view := look_at_rh(Mat4, Vec3.ZERO, seed * Vec3.NEG_Z, Vec3.Y);
    f := frustum_zo(Frustum, perspective_rh_zo(Mat4, radians(cast(float) 80.0), 1, 0.5, 30) * view);
    state := classify(f, c);

    for p: sample_segment(Segment3.{ c.a, c.b }) {
        if contains(f, p) expect(state != .OUTSIDE, tprint("capsule % has an axis point in view but is outside", c));
    }

    // A capsule wholly inside has its fat axis in view: the axis points are inside by more than the radius.
    if state == .INSIDE {
        for p: sample_segment(Segment3.{ c.a, c.b }) {
            for f.planes expect(signed_distance(it, p) >= c.radius - 1.0e-3, "inside means the whole radius is");
        }
    }

    expect(overlaps(f, c) == (state != .OUTSIDE), "overlaps agrees with classify");
} @test @property(500) @generate(any_capsule3) @generate(any_quat)

a_triangle_classifies_by_where_its_points_lie :: (t: Triangle3, seed: Quat) {
    view := look_at_rh(Mat4, Vec3.ZERO, seed * Vec3.NEG_Z, Vec3.Y);
    f := frustum_zo(Frustum, perspective_rh_zo(Mat4, radians(cast(float) 80.0), 1, 0.5, 30) * view);
    state := classify(f, t);

    seen := false;

    for i: 0..10 {
        for j: 0..10 - i {
            w := Vec3.{ cast(float32) i / 10, cast(float32) j / 10, 1 - cast(float32) (i + j) / 10 };
            p := from_barycentric(t, w);

            if contains(f, p) seen = true;

            if state == .INSIDE {
                for f.planes expect(signed_distance(it, p) > -1.0e-3, "inside means every point is");
            }
        }
    }

    if seen expect(state != .OUTSIDE, tprint("triangle % is visible but classified outside", t));

    expect(overlaps(f, t) == (state != .OUTSIDE) && overlaps(t, f) == overlaps(f, t), "overlaps agrees with classify");
} @test @property(500) @generate(any_triangle3) @generate(any_quat)

shapes_inside_and_outside_a_frustum_are_told_apart :: () {
    f := frustum_zo(Frustum, perspective_rh_zo(Mat4, radians(cast(float) 90.0), 1, 1, 10));

    expect(classify(f, Segment3.{ Vec3.{ 0, 0, -3 }, Vec3.{ 0, 0, -6 } }) == .INSIDE, "a segment inside");
    expect(classify(f, Segment3.{ Vec3.{ 0, 0, -3 }, Vec3.{ 0, 0, -20 } }) == .INTERSECTING, "a segment leaving through the far plane");
    expect(classify(f, Segment3.{ Vec3.{ 0, 0, 3 }, Vec3.{ 0, 0, 20 } }) == .OUTSIDE, "a segment behind the camera");
    expect(classify(f, Capsule3.{ Vec3.{ 0, 0, -3 }, Vec3.{ 0, 0, -6 }, 0.5 }) == .INSIDE, "a capsule inside");
    expect(classify(f, Capsule3.{ Vec3.{ 4, 0, -3 }, Vec3.{ 4, 0, -6 }, 0.5 }) != .INSIDE, "a capsule across a side plane");
    expect(classify(f, Triangle3.{ Vec3.{ -1, -1, -5 }, Vec3.{ 1, -1, -5 }, Vec3.{ 0, 1, -5 } }) == .INSIDE, "a triangle inside");
    expect(classify(f, Triangle3.{ Vec3.{ -1, -1, 5 }, Vec3.{ 1, -1, 5 }, Vec3.{ 0, 1, 5 } }) == .OUTSIDE, "a triangle behind");
    expect(overlaps(f, Capsule3.{ Vec3.{ 0, 0, -20 }, Vec3.{ 0, 0, -30 }, 11 }), "a fat capsule reaching in");
} @test

// ---- Frustums of every projection ----

Camera :: struct {
    name: string;
    view_proj: DMat4;
    depth_zero_to_one: bool;
    closed: bool;
}

// Every projection Linear builds, in both handednesses and both depth conventions, behind a
// look-at view of the same handedness.
all_cameras :: (eye: DVec3, target: DVec3) -> [10] Camera {
    cameras: [10] Camera;
    count := 0;
    up := DVec3.Y;
    rh := look_at_rh(DMat4, eye, target, up);
    lh := look_at_lh(DMat4, eye, target, up);
    fov := radians(65.0);

    cameras[count] = .{ "perspective_rh_zo", perspective_rh_zo(DMat4, fov, 1.6, 0.5, 40) * rh, true, true };
    count += 1;
    cameras[count] = .{ "perspective_rh_no", perspective_rh_no(DMat4, fov, 1.6, 0.5, 40) * rh, false, true };
    count += 1;
    cameras[count] = .{ "perspective_lh_zo", perspective_lh_zo(DMat4, fov, 1.6, 0.5, 40) * lh, true, true };
    count += 1;
    cameras[count] = .{ "perspective_lh_no", perspective_lh_no(DMat4, fov, 1.6, 0.5, 40) * lh, false, true };
    count += 1;
    cameras[count] = .{ "orthographic_rh_zo", orthographic_rh_zo(DMat4, -3, 4, -2, 2.5, 0.5, 30) * rh, true, true };
    count += 1;
    cameras[count] = .{ "orthographic_rh_no", orthographic_rh_no(DMat4, -3, 4, -2, 2.5, 0.5, 30) * rh, false, true };
    count += 1;
    cameras[count] = .{ "orthographic_lh_zo", orthographic_lh_zo(DMat4, -3, 4, -2, 2.5, 0.5, 30) * lh, true, true };
    count += 1;
    cameras[count] = .{ "orthographic_lh_no", orthographic_lh_no(DMat4, -3, 4, -2, 2.5, 0.5, 30) * lh, false, true };
    count += 1;
    cameras[count] = .{ "perspective_infinite_reverse_rh_zo", perspective_infinite_reverse_rh_zo(DMat4, fov, 1.6, 0.5) * rh, true, false };
    count += 1;
    cameras[count] = .{ "perspective_infinite_reverse_lh_zo", perspective_infinite_reverse_lh_zo(DMat4, fov, 1.6, 0.5) * lh, true, false };
    count += 1;

    return cameras;
}

frustum_of :: (camera: Camera) -> DFrustum {
    return ifx camera.depth_zero_to_one then frustum_zo(DFrustum, camera.view_proj) else frustum_no(DFrustum, camera.view_proj);
}

the_corners_of_every_frustum_are_where_the_clip_cube_unprojects :: () {
    eyes := DVec3.[.{ 0, 0, 5 }, .{ 3, -2, 7 }, .{ -4, 6, 1 }];

    for eye: eyes {
        for camera: all_cameras(eye, DVec3.{ 0.5, 0.25, -1 }) {
            f := frustum_of(camera);
            corners, ok := frustum_corners(f);

            expect(ok == camera.closed, tprint("%: ok is %", camera.name, ok));

            if !camera.closed {
                box := bounds(f);
                expect(box.min.x == -FLOAT64_INFINITY && box.max.z == FLOAT64_INFINITY, tprint("%: an open frustum has an unbounded box", camera.name));
                continue;
            }

            inverse_view_proj, invertible := inverse(camera.view_proj);

            expect(invertible, "invertible");

            near_depth: float64 = ifx camera.depth_zero_to_one then 0 else -1;
            xs := float64.[-1, 1, 1, -1];
            ys := float64.[-1, -1, 1, 1];

            for i: 0..7 {
                depth := ifx i < 4 then near_depth else 1.0;
                want := project_point(inverse_view_proj, DVec3.{ xs[i % 4], ys[i % 4], depth });

                expect(approx_equal(corners[i], want, 1.0e-8), tprint("%: corner % is % but unprojects to %", camera.name, i, corners[i], want));
            }

            // Every corner is on three planes and in the closed frustum; the box holds them all.
            box := bounds(f);

            for corner: corners {
                for plane: f.planes expect(signed_distance(plane, corner) > -1.0e-8, "a corner is inside every plane");
                expect(contains(box, corner), "a corner is inside the bounds");
            }

            // The box is the box of the corners, no larger.
            wanted := bounding_aabb(corners);

            expect(approx_equal(box.min, wanted.min, 1.0e-8) && approx_equal(box.max, wanted.max, 1.0e-8), "the bounds are those of the corners");
        }
    }
} @test

every_projection_makes_a_frustum_that_matches_its_clip_volume :: (p: Vec3, seed: Quat) {
    eye := DVec3.{ 1, 2, 3 };
    target := eye + convert(DVec3, seed * Vec3.NEG_Z);
    point := convert(DVec3, p);

    for camera: all_cameras(eye, target) {
        clip := camera.view_proj * extend(point, 1);
        f := frustum_of(camera);

        low: float64 = ifx camera.depth_zero_to_one then 0 else -clip.w;
        margin := min(min(clip.w - abs(clip.x), clip.w - abs(clip.y)), min(clip.z - low, clip.w - clip.z));

        // The left-handed projections look down +Z, so they see the points the clip test says they do:
        // the planes and the clip volume come from one matrix.
        if abs(margin) < 1.0e-6 continue;

        inside := clip.w - abs(clip.x) >= 0 && clip.w - abs(clip.y) >= 0 && clip.z >= low && clip.z <= clip.w;

        // A reverse-Z projection's depth is the reverse: its clip volume is z between 0 and w too.
        expect(contains(f, point) == inside, tprint("%: point % contains % but clip says %", camera.name, point, contains(f, point), inside));
    }
} @test @property(400) @generate(any_vec3) @generate(any_quat)

// ---- A light frustum fitted to a box ----

fitting_a_light_to_a_box_maps_the_box_onto_clip_space :: (box: Aabb3, direction: Vec3, up: Vec3) {
    assume(abs(dot(direction, up)) < 0.95);

    zo := fit_orthographic_zo(box, direction, up);
    no := fit_orthographic_no(box, direction, up);

    low := Vec3.{ 1.0e9, 1.0e9, 1.0e9 };
    high := -low;
    low_no := low;
    high_no := high;

    for k: 0..7 {
        p := project_point(zo, corner(box, k));
        q := project_point(no, corner(box, k));

        low = min(low, p);
        high = max(high, p);
        low_no = min(low_no, q);
        high_no = max(high_no, q);
    }

    // Every corner is inside clip space and the box touches each side: tight on x, y and depth.
    expect(approx_equal(low, Vec3.{ -1, -1, 0 }, 2.0e-3) && approx_equal(high, Vec3.{ 1, 1, 1 }, 2.0e-3), tprint("depth 0 to 1: % to %", low, high));
    expect(approx_equal(low_no, Vec3.{ -1, -1, -1 }, 2.0e-3) && approx_equal(high_no, Vec3.{ 1, 1, 1 }, 2.0e-3), tprint("depth -1 to 1: % to %", low_no, high_no));

    // The center of the box is in the middle of clip space, and the light looks along `direction`.
    expect(approx_equal(project_point(zo, center(box)), Vec3.{ 0, 0, 0.5 }, 2.0e-3), "center");
    expect(approx_equal(swizzle(project_point(zo, center(box) + direction * 50), "xy"), Vec2.ZERO, 2.0e-3), "looking along the direction");
} @test @property(400) @generate(any_aabb3) @generate(any_direction) @generate(any_direction)

the_fitted_frustum_holds_the_box_and_touches_it :: (box: Aabb3, direction: Vec3, up: Vec3) {
    assume(abs(dot(direction, up)) < 0.95);

    f := fit_frustum(Frustum, box, direction, up);

    expect(classify(f, box) != .OUTSIDE && overlaps(f, box), "the box is in view");

    for k: 0..7 {
        for f.planes expect(signed_distance(it, corner(box, k)) > -2.0e-3, tprint("corner % is outside a plane", k));
    }

    // Each plane touches the box: its nearest corner is on it.
    for plane: f.planes {
        nearest: float32 = 1.0e9;

        for k: 0..7 nearest = min(nearest, signed_distance(plane, corner(box, k)));

        expect(abs(nearest) < 2.0e-3, tprint("a plane is % from the box", nearest));
    }

    // Past the frustum on every side, a point is outside.
    expect(!contains(f, center(box) + direction * 1000) && !contains(f, center(box) - direction * 1000), "ends");

    _, ok := frustum_corners(f);

    expect(ok, "a fitted frustum is closed");

    // The frustum is a box in light space, so its corners hold the box's: its volume is at least the box's.
    wanted := bounds(f);

    expect(volume(wanted) >= volume(box) * 0.999, "the frustum's box is not smaller than the box");
} @test @property(300) @generate(any_aabb3) @generate(any_direction) @generate(any_direction)

a_light_looking_down_fits_the_box_by_hand :: () {
    box := Aabb3.{ Vec3.{ -4, 0, -4 }, Vec3.{ 4, 2, 4 } };
    light := fit_orthographic_zo(box, Vec3.NEG_Y, Vec3.Z);

    // Looking down with +Z up in the image: the top of the box is nearest.
    top := project_point(light, Vec3.{ 0, 2, 0 });
    bottom := project_point(light, Vec3.{ 0, 0, 0 });

    expect(approx_equal(top.z, 0, 1.0e-5) && approx_equal(bottom.z, 1, 1.0e-5), tprint("depth % and %", top.z, bottom.z));

    // Looking down -Y with +Z up, the image right is world -X and the image up is world +Z.
    right := project_point(light, Vec3.{ 4, 1, 0 });
    up_edge := project_point(light, Vec3.{ 0, 1, 4 });

    expect(approx_equal(right.x, -1, 1.0e-5) && approx_equal(up_edge.y, 1, 1.0e-5), tprint("edges % %", right, up_edge));

    f := fit_frustum(Frustum, box, Vec3.NEG_Y, Vec3.Z);

    expect(contains(f, Vec3.{ 3.9, 0.1, 3.9 }) && !contains(f, Vec3.{ 4.1, 1, 0 }) && !contains(f, Vec3.{ 0, 2.1, 0 }) && !contains(f, Vec3.{ 0, -0.1, 0 }), "the frustum is the box");

    expect(fit_orthographic_zo(Aabb3.{}, Vec3.NEG_Y, Vec3.Z) == Mat4.IDENTITY, "an empty box gives the identity");

    // float64 builds the same.
    dlight := fit_frustum(DFrustum, DAabb3.{ DVec3.{ -4, 0, -4 }, DVec3.{ 4, 2, 4 } }, DVec3.NEG_Y, DVec3.Z);

    expect(contains(dlight, DVec3.{ 3.9, 0.1, 3.9 }) && !contains(dlight, DVec3.{ 4.1, 1, 0 }), "float64");
} @test
