// Overlap with a tolerance: shapes that meet only by coincidence in exact arithmetic (segments that
// cross, a segment resting on a face) are found once rounding is given some room, near-parallel
// segments are told apart by their gap, and the answer agrees with an independent search for the
// distance between the shapes.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Linear";
#import "Extensions/Geometry";
Tolerance_Geometry :: #import "Extensions/Geometry";
#import "Math";
#import,dir "generators";

// ---- Hand-made cases ----

two_segments_that_cross_are_found_after_rounding_moves_them :: () {
    // These cross at (0.3, 0.3, 0.3) in exact arithmetic; the float32 endpoints carry the rounding of 0.3.
    a := Segment3.{ Vec3.{ 0, 0, 0 }, Vec3.{ 0.6, 0.6, 0.6 } };
    b := Segment3.{ Vec3.{ 0.3, 0.1, 0.3 }, Vec3.{ 0.3, 0.5, 0.3 } };

    expect(overlaps(a, b, 1.0e-6), "crossing segments");
    expect(overlaps(b, a, 1.0e-6), "in either order");
    expect(overlaps(a, b, 0) == overlaps(a, b), "a tolerance of 0 is the exact test");

    // Moved off each other by 0.001: seen at 0.01, not at 0.0001.
    lifted := Segment3.{ b.a + Vec3.{ 0, 0, 0.001 }, b.b + Vec3.{ 0, 0, 0.001 } };

    expect(!overlaps(a, lifted), "exactly, they miss");
    expect(!overlaps(a, lifted, 1.0e-4) && overlaps(a, lifted, 0.01), "tolerance between the gap and its tenth");
} @test

near_parallel_segments_are_told_apart_by_their_gap :: () {
    a := Segment3.{ Vec3.{ -5, 0, 0 }, Vec3.{ 5, 0, 0 } };

    // Nearly parallel (an angle of 1e-5 radians), 2e-4 apart at the nearest point.
    b := Segment3.{ Vec3.{ -5, 2.0e-4, 1.0e-4 }, Vec3.{ 5, 2.0e-4, 1.0e-4 + 1.0e-4 } };
    gap := distance_between(a, b);

    expect(gap > 2.0e-4 && gap < 2.3e-4, tprint("gap %", gap));
    expect(!overlaps(a, b) && !overlaps(a, b, 1.0e-4) && overlaps(a, b, 3.0e-4), "tolerance picks the gap");

    // Exactly parallel and apart, and parallel and collinear with a shared stretch.
    c := Segment3.{ Vec3.{ -5, 1, 0 }, Vec3.{ 5, 1, 0 } };

    expect(!overlaps(a, c, 0.99) && overlaps(a, c, 1), "parallel and 1 apart");

    d := Segment3.{ Vec3.{ 2, 0, 0 }, Vec3.{ 8, 0, 0 } };

    expect(overlaps(a, d), "collinear with a shared stretch");

    e := Segment3.{ Vec3.{ 5.000001, 0, 0 }, Vec3.{ 9, 0, 0 } };

    expect(!overlaps(a, e) && overlaps(a, e, 1.0e-5), "collinear, end to end with a hair between");
} @test

segments_touching_at_an_end_count_within_any_tolerance :: () {
    a := Segment3.{ Vec3.ZERO, Vec3.X };
    b := Segment3.{ Vec3.X, Vec3.{ 1, 1, 0 } };

    expect(overlaps(a, b) && overlaps(a, b, 0) && overlaps(a, b, 1.0e-6), "sharing an end");

    // Degenerate segments are points.
    p := Segment3.{ Vec3.{ 0.5, 0, 0 }, Vec3.{ 0.5, 0, 0 } };

    expect(overlaps(a, p) && overlaps(p, a, 0), "a point on a segment");
    expect(!overlaps(Segment3.{ Vec3.{ 0.5, 0.001, 0 }, Vec3.{ 0.5, 0.001, 0 } }, a, 1.0e-4), "a point near a segment");
} @test

a_segment_resting_on_a_plane_or_a_face_is_found_within_a_tolerance :: () {
    ground := from_point_normal(Tolerance_Geometry.Plane3, Vec3.ZERO, Vec3.Y);

    // Both ends a hair above, the lowest at 1e-6.
    above := Segment3.{ Vec3.{ 0, 1.0e-6, 0 }, Vec3.{ 3, 2, 0 } };

    expect(!overlaps(above, ground) && overlaps(above, ground, 1.0e-5) && overlaps(ground, above, 1.0e-5), "a plane");
    expect(!overlaps(above, ground, 1.0e-8), "a gap larger than the tolerance");

    // A segment ending 1e-6 short of the top face of a box.
    box := Aabb3.{ Vec3.{ -1, -1, -1 }, Vec3.{ 1, 1, 1 } };
    reaching := Segment3.{ Vec3.{ 0, 4, 0 }, Vec3.{ 0, 1.000001, 0 } };

    expect(!overlaps(reaching, box) && overlaps(reaching, box, 1.0e-5) && overlaps(box, reaching, 1.0e-5), "a box");

    turned := Obb3.{ center = Vec3.ZERO, half_extents = Vec3.ONE, axes = rotation_z(Mat3, radians(cast(float) 30.0)) };
    // The corner of the turned box nearest +y, reached from above with a hair between.
    top := Vec3.{ 0.3660254, 1.3660254, 0 };
    above_corner := Segment3.{ top + Vec3.{ 0, 5, 0 }, top + Vec3.{ 0, 1.0e-5, 0 } };

    expect(!overlaps(above_corner, turned) && overlaps(above_corner, turned, 1.0e-4), "an oriented box");

    // A segment passing 1e-6 over a triangle's face, and one crossing it.
    triangle := Triangle3.{ Vec3.{ 0, 0, 0 }, Vec3.{ 4, 0, 0 }, Vec3.{ 0, 4, 0 } };
    grazing := Segment3.{ Vec3.{ 1, 1, 1.0e-6 }, Vec3.{ 2, 1, 1.0e-6 } };

    expect(!overlaps(grazing, triangle) && overlaps(grazing, triangle, 1.0e-5), "parallel over a triangle");

    through := Segment3.{ Vec3.{ 1, 1, -1 }, Vec3.{ 1, 1, 1 } };

    expect(overlaps(through, triangle) && overlaps(through, triangle, 0), "through a triangle");

    short := Segment3.{ Vec3.{ 1, 1, -1 }, Vec3.{ 1, 1, -1.0e-6 } };

    expect(!overlaps(short, triangle) && overlaps(short, triangle, 1.0e-5), "stopping a hair short of a triangle");
} @test

touching_boxes_and_triangles_are_found_within_a_tolerance :: () {
    a := Aabb3.{ Vec3.ZERO, Vec3.ONE };
    b := Aabb3.{ Vec3.{ 1.0001, 0, 0 }, Vec3.{ 2, 1, 1 } };

    expect(!overlaps(a, b) && overlaps(a, b, 0.001) && !overlaps(a, b, 0.00001), "boxes a hair apart");

    // Boxes apart along a diagonal are as far as their corners, not the larger of the axis gaps.
    c := Aabb3.{ Vec3.{ 2, 2, 2 }, Vec3.{ 3, 3, 3 } };
    corner_gap := sqrt(3.0);

    expect(!overlaps(a, c, corner_gap - 0.01) && overlaps(a, c, corner_gap + 0.01), "diagonal gap");

    // Edges that cross in 3D with a gap: two long thin boxes, one above the other.
    long_x := Obb3.{ center = Vec3.ZERO, half_extents = Vec3.{ 5, 0.1, 0.1 }, axes = Mat3.IDENTITY };
    long_z := Obb3.{ center = Vec3.{ 0, 0.5, 0 }, half_extents = Vec3.{ 0.1, 0.1, 5 }, axes = rotation_y(Mat3, radians(cast(float) 45.0)) };

    expect(!overlaps(long_x, long_z) && overlaps(long_x, long_z, 0.31) && !overlaps(long_x, long_z, 0.29), "crossing bars, 0.3 between their faces");

    t1 := Triangle3.{ Vec3.{ 0, 0, 0 }, Vec3.{ 2, 0, 0 }, Vec3.{ 0, 2, 0 } };
    t2 := Triangle3.{ Vec3.{ 0.5, 0.5, 0.001 }, Vec3.{ 2, 0.5, 0.001 }, Vec3.{ 0.5, 2, 0.001 } };

    expect(!overlaps(t1, t2) && overlaps(t1, t2, 0.002) && !overlaps(t1, t2, 0.0005), "parallel triangles a hair apart");

    // A triangle and a box.
    t3 := Triangle3.{ Vec3.{ 3, 0.5, 0.5 }, Vec3.{ 3, 2, 0.5 }, Vec3.{ 3, 0.5, 2 } };

    expect(!overlaps(a, t3) && overlaps(a, t3, 2.001) && !overlaps(t3, a, 1.999), "a triangle and a box, 2 apart");
} @test

a_negative_tolerance_matches_nothing_and_an_empty_shape_stays_empty :: () {
    a := Segment3.{ Vec3.ZERO, Vec3.X };

    expect(!overlaps(a, a, -0.001), "a negative tolerance");
    expect(!overlaps(Aabb3.{}, Aabb3.{ Vec3.ZERO, Vec3.ONE }, 100) && !overlaps(Sphere3.{ Vec3.ZERO, -1 }, a, 100), "empty shapes");
    expect(!overlaps(Capsule3.{ Vec3.ZERO, Vec3.X, -0.5 }, Segment3.{ Vec3.Y, Vec3.Y }, 100), "a negative radius");
} @test

two_dimensional_shapes_take_a_tolerance_too :: () {
    a := Segment2.{ Vec2.ZERO, Vec2.{ 2, 0 } };
    b := Segment2.{ Vec2.{ 1, 0.001 }, Vec2.{ 1, 2 } };

    expect(!overlaps(a, b) && overlaps(a, b, 0.002), "segments");
    expect(overlaps(Aabb2.{ Vec2.ZERO, Vec2.ONE }, Triangle2.{ Vec2.{ 1.001, 0 }, Vec2.{ 3, 0 }, Vec2.{ 1.001, 2 } }, 0.01), "a box and a triangle");
    expect(!overlaps(Aabb2.{ Vec2.ZERO, Vec2.ONE }, Triangle2.{ Vec2.{ 1.001, 0 }, Vec2.{ 3, 0 }, Vec2.{ 1.001, 2 } }, 0.0001), "a box and a triangle, within too little");
} @test

// Ours: segments an angle of about 3e-4 radians apart that cross at their midpoints, after a rotation. The
// square of that angle is under the rounding of `float32`, so the meeting point cannot be taken from it.
nearly_parallel_segments_that_cross_are_found :: () {
    a := Segment3.{ Vec3.{ 8.27493, 10.209702, -6.618982 }, Vec3.{ 10.553548, 7.348307, -3.159941 } };
    b := Segment3.{ Vec3.{ 8.067437, 10.473099, -6.935296 }, Vec3.{ 10.761041, 7.084909, -2.843627 } };
    turn := Quat.{ x = -0.237829, y = 0.234169, z = -0.084585, w = 0.938854 };
    spun_a := Segment3.{ turn * a.a, turn * a.b };
    spun_b := Segment3.{ turn * b.a, turn * b.b };

    expect(overlaps(spun_a, spun_b, 1.0e-3), "after the rotation");
    expect(distance_between(spun_a, spun_b) < 1.0e-4, "the nearest points meet");
} @test

// ---- Properties ----

any_tolerance :: (rng: *Rng) -> float32 {
    return cast(float32) uniform(rng, 0, 3);
}

// Two segments that cross at their midpoints, in a random place.
Crossing :: struct {
    a: Segment3;
    b: Segment3;
}

any_crossing :: (rng: *Rng) -> Crossing {
    at := any_vec3(rng);
    u := any_direction(rng) * cast(float32) uniform(rng, 0.2, 5);
    v := any_direction(rng) * cast(float32) uniform(rng, 0.2, 5);

    return .{ .{ at - u, at + u }, .{ at - v, at + v } };
}

// Carrying the crossing through a rotation about the origin puts rounding on every endpoint, so the
// segments no longer meet exactly, but a small tolerance finds them.
segments_that_cross_are_always_within_a_small_tolerance :: (crossing: Crossing, turn: Quat) {
    spun_a := Segment3.{ turn * crossing.a.a, turn * crossing.a.b };
    spun_b := Segment3.{ turn * crossing.b.a, turn * crossing.b.b };

    expect(overlaps(spun_a, spun_b, 1.0e-3), tprint("crossing segments % and % lost after a rotation", crossing.a, crossing.b));
    expect(overlaps(crossing.a, crossing.b, 1.0e-3), "before the rotation");
} @test @property(500) @generate(any_crossing) @generate(any_quat)

// The distance from a segment to a convex shape by ternary search on the segment's parameter, which
// is convex because the distance from a point to a convex shape is.
searched_gap :: (s: Segment3, shape: $S) -> float32 {
    low: float32 = 0;
    high: float32 = 1;

    for 0..59 {
        m1 := low + (high - low) / 3;
        m2 := high - (high - low) / 3;

        if distance_to(shape, point_at(s, m1)) < distance_to(shape, point_at(s, m2)) {
            high = m2;
        } else {
            low = m1;
        }
    }

    return distance_to(shape, point_at(s, (low + high) / 2));
}

// The tolerance test must say yes when the searched gap is clearly below the tolerance and no when
// it is clearly above.
agrees_with_the_search :: (s: Segment3, shape: $S, tolerance: float32) {
    gap := searched_gap(s, shape);

    if gap < tolerance - 2.0e-3 {
        expect(overlaps(s, shape, tolerance), tprint("gap % is within %, but overlaps said no (% and %)", gap, tolerance, s, shape));
        expect(overlaps(shape, s, tolerance), "in the other order");
    } else if gap > tolerance + 2.0e-3 {
        expect(!overlaps(s, shape, tolerance), tprint("gap % is beyond %, but overlaps said yes (% and %)", gap, tolerance, s, shape));
        expect(!overlaps(shape, s, tolerance), "in the other order");
    }
}

a_segment_is_within_a_tolerance_of_a_triangle_when_the_search_says :: (s: Segment3, t: Triangle3, tolerance: float32) {
    agrees_with_the_search(s, t, tolerance);
} @test @property(400) @generate(any_segment3) @generate(any_triangle3) @generate(any_tolerance)

a_segment_is_within_a_tolerance_of_a_box_when_the_search_says :: (s: Segment3, box: Aabb3, tolerance: float32) {
    agrees_with_the_search(s, box, tolerance);
} @test @property(400) @generate(any_segment3) @generate(any_aabb3) @generate(any_tolerance)

a_segment_is_within_a_tolerance_of_an_oriented_box_when_the_search_says :: (s: Segment3, box: Obb3, tolerance: float32) {
    agrees_with_the_search(s, box, tolerance);
} @test @property(400) @generate(any_segment3) @generate(any_obb3) @generate(any_tolerance)

a_segment_is_within_a_tolerance_of_a_segment_when_the_search_says :: (s: Segment3, other: Segment3, tolerance: float32) {
    agrees_with_the_search(s, other, tolerance);
} @test @property(400) @generate(any_segment3) @generate(any_segment3) @generate(any_tolerance)

a_segment_is_within_a_tolerance_of_a_capsule_when_the_search_says :: (s: Segment3, c: Capsule3, tolerance: float32) {
    agrees_with_the_search(s, c, tolerance);
} @test @property(400) @generate(any_segment3) @generate(any_capsule3) @generate(any_tolerance)

a_segment_is_within_a_tolerance_of_a_sphere_when_the_search_says :: (s: Segment3, ball: Sphere3, tolerance: float32) {
    agrees_with_the_search(s, ball, tolerance);
} @test @property(400) @generate(any_segment3) @generate(any_sphere3) @generate(any_tolerance)

a_segment_is_within_a_tolerance_of_a_plane_when_the_search_says :: (s: Segment3, where: Vec3, facing: Vec3, tolerance: float32) {
    plane := from_point_normal(Tolerance_Geometry.Plane3, where, facing);

    assume(length(plane.normal) > 0.5);
    agrees_with_the_search(s, plane, tolerance);
} @test @property(400) @generate(any_segment3) @generate(any_vec3) @generate(any_direction) @generate(any_tolerance)

// Two boxes whose gap is known: `b` starts `gap` past the corner of `a` on each axis.
boxes_apart_by_a_known_gap_overlap_within_exactly_that_tolerance :: (a: Aabb3, gap: Vec3, size: Vec3) {
    spread := Vec3.{ abs(gap.x), abs(gap.y), abs(gap.z) } * 0.2;
    low := a.max + spread;
    b := Aabb3.{ low, low + Vec3.{ abs(size.x) + 0.1, abs(size.y) + 0.1, abs(size.z) + 0.1 } };
    separation := length(spread);

    assume(separation > 0.01);

    expect(!overlaps(a, b, separation * 0.99 - 1.0e-4), tprint("a gap of % seen within %", separation, separation * 0.99));
    expect(overlaps(a, b, separation * 1.01 + 1.0e-4), tprint("a gap of % missed at %", separation, separation * 1.01));
    expect(overlaps(b, a, separation * 1.01 + 1.0e-4) && !overlaps(b, a, separation * 0.99 - 1.0e-4), "in the other order");
} @test @property(400) @generate(any_aabb3) @generate(any_vec3) @generate(any_vec3)

// A rigid motion of both shapes leaves the gap alone, so the answer cannot change except within the
// rounding of the motion.
a_rigid_motion_of_two_polytopes_does_not_change_their_tolerance_answer :: (a: Obb3, t: Triangle3, turn: Quat, shift: Vec3, tolerance: float32) {
    spin := from_quat(Mat3, turn);
    a2 := Obb3.{ center = turn * a.center + shift, half_extents = a.half_extents, axes = spin * a.axes };
    t2 := Triangle3.{ turn * t.a + shift, turn * t.b + shift, turn * t.c + shift };
    slack: float32 = 2.0e-3;

    if overlaps(a, t, tolerance) {
        expect(overlaps(a2, t2, tolerance + slack), tprint("lost after a motion: % % at %", a, t, tolerance));
    } else {
        expect(!overlaps(a2, t2, max(tolerance - slack, 0)), tprint("gained after a motion: % % at %", a, t, tolerance));
    }
} @test @property(500) @generate(any_obb3) @generate(any_triangle3) @generate(any_quat) @generate(any_vec3) @generate(any_tolerance)

a_larger_tolerance_never_loses_an_overlap :: (a: Obb3, t: Triangle3, s: Segment3, tolerance: float32) {
    larger := tolerance * 1.5 + 0.01;

    expect(!overlaps(a, t) || overlaps(a, t, tolerance), "exact overlap is within any tolerance");
    expect(!overlaps(a, t, tolerance) || overlaps(a, t, larger), "box and triangle");
    expect(!overlaps(s, t, tolerance) || overlaps(s, t, larger), "segment and triangle");
    expect(!overlaps(s, a, tolerance) || overlaps(s, a, larger), "segment and box");
    expect(overlaps(a, t, 0) == overlaps(a, t) && overlaps(s, t, 0) == overlaps(s, t), "a tolerance of 0");
} @test @property(500) @generate(any_obb3) @generate(any_triangle3) @generate(any_segment3) @generate(any_tolerance)
