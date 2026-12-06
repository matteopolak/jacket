// Frustum and infinite projections, rotation vectors, turning toward a target, spherical vector
// interpolation, Euclidean remainders and 2D placements: the procedures added after the glam port.
// The expected values are worked by hand from the definitions; the properties hold for any input.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Linear";

// ---- Frustums ----

// The projection of the edges of the near plane that `perspective_*` makes for `fov_y` and `aspect`.
symmetric_edges :: (fov_y: float32, aspect: float32, near: float32) -> top: float32, right: float32 {
    top := near * tan(fov_y * 0.5);
    return top, top * aspect;
}

centered_frustums_match_the_perspective_projections :: () {
    fov, aspect, near, far: float = 1.1, 1.6, 0.3, 90.0;
    top, right := symmetric_edges(fov, aspect, near);

    expect(approx_equal(frustum_rh_zo(Mat4, -right, right, -top, top, near, far), perspective_rh_zo(Mat4, fov, aspect, near, far), 1.0e-5), "rh zo");
    expect(approx_equal(frustum_lh_zo(Mat4, -right, right, -top, top, near, far), perspective_lh_zo(Mat4, fov, aspect, near, far), 1.0e-5), "lh zo");
    expect(approx_equal(frustum_rh_no(Mat4, -right, right, -top, top, near, far), perspective_rh_no(Mat4, fov, aspect, near, far), 1.0e-5), "rh no");
    expect(approx_equal(frustum_lh_no(Mat4, -right, right, -top, top, near, far), perspective_lh_no(Mat4, fov, aspect, near, far), 1.0e-5), "lh no");
} @test

off_center_frustums_map_the_near_and_far_corners :: () {
    left, right, bottom, top, near, far: float = -0.5, 2.0, -1.0, 0.25, 1.0, 20.0;

    // The right-handed camera looks down -Z: the near plane's corners go to the corners of the cube.
    rh_zo := frustum_rh_zo(Mat4, left, right, bottom, top, near, far);

    expect(approx_equal(project_point(rh_zo, Vec3.{ left, bottom, -near }), Vec3.{ -1, -1, 0 }, 1.0e-6), "rh zo, near, left bottom");
    expect(approx_equal(project_point(rh_zo, Vec3.{ right, top, -near }), Vec3.{ 1, 1, 0 }, 1.0e-6), "rh zo, near, right top");
    expect(approx_equal(project_point(rh_zo, Vec3.{ right, top, -near } * (far / near)), Vec3.{ 1, 1, 1 }, 1.0e-5), "rh zo, far, right top");

    rh_no := frustum_rh_no(Mat4, left, right, bottom, top, near, far);

    expect(approx_equal(project_point(rh_no, Vec3.{ left, top, -near }), Vec3.{ -1, 1, -1 }, 1.0e-6), "rh no, near, left top");
    expect(approx_equal(project_point(rh_no, Vec3.{ right, bottom, -near } * (far / near)), Vec3.{ 1, -1, 1 }, 1.0e-5), "rh no, far, right bottom");

    // The left-handed camera looks down +Z.
    lh_zo := frustum_lh_zo(Mat4, left, right, bottom, top, near, far);

    expect(approx_equal(project_point(lh_zo, Vec3.{ left, bottom, near }), Vec3.{ -1, -1, 0 }, 1.0e-6), "lh zo, near, left bottom");
    expect(approx_equal(project_point(lh_zo, Vec3.{ right, top, near } * (far / near)), Vec3.{ 1, 1, 1 }, 1.0e-5), "lh zo, far, right top");

    lh_no := frustum_lh_no(Mat4, left, right, bottom, top, near, far);

    expect(approx_equal(project_point(lh_no, Vec3.{ right, bottom, near }), Vec3.{ 1, -1, -1 }, 1.0e-6), "lh no, near, right bottom");
    expect(approx_equal(project_point(lh_no, Vec3.{ left, top, near } * (far / near)), Vec3.{ -1, 1, 1 }, 1.0e-5), "lh no, far, left top");

    dp := frustum_rh_zo(DMat4, -0.5, 2.0, -1.0, 0.25, 1.0, 20.0);

    expect(approx_equal(project_point(dp, DVec3.{ 2, 0.25, -1 }), DVec3.{ 1, 1, 0 }, 1.0e-12), "float64");
} @test

infinite_projections_reach_depth_one_at_infinity :: () {
    rh := perspective_infinite_rh_zo(Mat4, 1.2, 1.5, 0.1);
    lh := perspective_infinite_lh_zo(Mat4, 1.2, 1.5, 0.1);

    expect(approx_equal(project_point(rh, Vec3.{ 0, 0, -0.1 }).z, 0, 1.0e-6) && approx_equal(project_point(lh, Vec3.{ 0, 0, 0.1 }).z, 0, 1.0e-6), "depth 0 at the near plane");
    expect(project_point(rh, Vec3.{ 0, 0, -1.0e6 }).z > 0.99999 && project_point(lh, Vec3.{ 0, 0, 1.0e6 }).z > 0.99999, "depth approaches 1");
    expect(approx_equal(project_point(rh, Vec3.{ 1.5, 1, -2 }), project_point(perspective_rh_zo(Mat4, 1.2, 1.5, 0.1, 1.0e7), Vec3.{ 1.5, 1, -2 }), 1.0e-5), "the same x and y as a very far plane");

    // The reverse-Z projection is one minus the depth of this one.
    reverse := perspective_infinite_reverse_rh_zo(Mat4, 1.2, 1.5, 0.1);

    for z: Vec3.[.{ 0, 0, -0.1 }, .{ 0, 0, -3 }, .{ 1, 1, -250 }] {
        expect(approx_equal(project_point(reverse, z).z, 1 - project_point(rh, z).z, 1.0e-5), tprint("reverse depth at %", z));
    }
} @test

// ---- Rotation vectors and turning ----

rotation_vectors_round_trip :: () {
    for angle: float32.[0.1, 0.9, 2.5, 3.1, -1.7, -3.0] {
        axis := normalize(Vec3.{ 1, -2, 0.5 });
        v := axis * angle;
        q := from_scaled_axis(Quat, v);

        expect(approx_equal(q, from_axis_angle(Quat, axis, angle), 1.0e-6), tprint("from_scaled_axis at %", angle));
        expect(approx_equal(to_scaled_axis(q), v, 1.0e-5), tprint("to_scaled_axis at %", angle));
    }

    expect(from_scaled_axis(Quat, Vec3.ZERO) == Quat.IDENTITY && to_scaled_axis(Quat.IDENTITY) == Vec3.ZERO, "no rotation");
    long := rotation_x(Quat, 4.0);

    expect(approx_equal(to_scaled_axis(long), Vec3.{ 4.0 - TAU, 0, 0 }, 1.0e-5), "a long way round gives the short vector");
    expect(approx_equal(from_scaled_axis(DQuat, DVec3.{ 0, 0.5, 0 }), rotation_y(DQuat, 0.5), 1.0e-14), "float64");
} @test

near_identity_follows_the_angle :: () {
    expect(is_near_identity(Quat.IDENTITY) && is_near_identity(-Quat.IDENTITY), "the identity and its negative");
    expect(is_near_identity(rotation_y(Quat, 0.002)) && is_near_identity(rotation_y(Quat, -0.002)), "a tiny turn");
    expect(!is_near_identity(rotation_y(Quat, 0.0035)) && !is_near_identity(rotation_y(Quat, 1)), "a larger turn");
} @test

quaternions_turn_toward_a_target_at_a_limited_speed :: () {
    a := from_axis_angle(Quat, normalize(Vec3.{ 1, 1, 0 }), 0.4);
    b := from_axis_angle(Quat, normalize(Vec3.{ 0, 1, 1 }), 2.0);
    total := angle_between(a, b);

    step := rotate_towards(a, b, 0.3);

    expect(approx_equal(angle_between(a, step), 0.3, 1.0e-5) && approx_equal(angle_between(step, b), total - 0.3, 1.0e-5), "a step of 0.3 radians");
    expect(rotate_towards(a, b, total + 1) == b && rotate_towards(a, b, 100) == b, "it stops at the target");
    expect(rotate_towards(a, a, 0.5) == a, "already there");
    away := rotate_towards(a, b, -0.3);

    expect(approx_equal(angle_between(a, away), 0.3, 1.0e-5) && angle_between(away, b) > total, "a negative step turns away");
    expect(approx_equal(angle_between(rotate_towards(Quat.IDENTITY, -b, 0.2), Quat.IDENTITY), 0.2, 1.0e-5), "the shorter way round when the quaternions are negatives");
} @test

arc_between_2d_vectors_is_a_turn_about_z :: () {
    q := from_rotation_arc_2d(Quat, Vec2.X, normalize(Vec2.{ -1, 1 }));

    expect(approx_equal(q, rotation_z(Quat, 3 * PI / 4), 1.0e-6), "a quarter and an eighth");
    expect(approx_equal(from_rotation_arc_2d(Quat, Vec2.Y, Vec2.X), rotation_z(Quat, -PI / 2), 1.0e-6), "clockwise");
    expect(approx_equal(from_rotation_arc_2d(Quat, Vec2.X, Vec2.X), Quat.IDENTITY, 1.0e-6), "no turn");
    expect(approx_equal(from_rotation_arc_2d(DQuat, DVec2.X, DVec2.Y), rotation_z(DQuat, DHALF_PI), 1.0e-14), "float64");
} @test

// ---- Vectors ----

spherical_interpolation_turns_at_a_constant_rate :: () {
    a, b := Vec3.{ 2, 0, 0 }, Vec3.{ 0, 0, 6 };

    expect(slerp(a, b, 0) == a && approx_equal(slerp(a, b, 1), b, 1.0e-6), "the ends");
    expect(approx_equal(slerp(Vec3.X, Vec3.Y, 0.5), Vec3.{ 0.70710677, 0.70710677, 0 }, 1.0e-6), "the midpoint of two unit vectors");

    mid := slerp(a, b, 0.5);

    expect(approx_equal(length(mid), 4, 1.0e-5) && approx_equal(angle_between(a, mid), PI / 4, 1.0e-5), "the length is the mean, the direction half way");

    for t: float32.[0.1, 0.25, 0.6, 0.9] {
        v := slerp(a, b, t);
        expect(approx_equal(angle_between(a, v), t * PI / 2, 1.0e-5), tprint("angle at %", t));
        expect(approx_equal(length(v), 2 + 4 * t, 1.0e-5), tprint("length at %", t));
    }

    opposite := slerp(Vec3.X, Vec3.NEG_X, 0.5);

    expect(approx_equal(length(opposite), 1, 1.0e-5) && approx_equal(dot(opposite, Vec3.X), 0, 1.0e-5), "a half turn goes through a perpendicular");
    expect(approx_equal(slerp(Vec3.X, Vec3.NEG_X, 1), Vec3.NEG_X, 1.0e-5), "and ends opposite");
    expect(approx_equal(slerp(Vec3.X, normalize(Vec3.{ 1, 0.0001, 0 }), 0.5), Vec3.X, 1.0e-4), "almost equal vectors");
    expect(approx_equal(slerp(DVec3.X, DVec3.Y, 0.5), DVec3.{ sqrt(cast(float64) 0.5), sqrt(cast(float64) 0.5), 0 }, 1.0e-15), "float64");
} @test

vectors_rotate_toward_a_direction :: () {
    expect(approx_equal(rotate_towards(Vec3.{ 2, 0, 0 }, Vec3.Y, 0.25), Vec3.{ 2 * cos(0.25), 2 * sin(0.25), 0 }, 1.0e-5), "a step keeps the length");
    expect(approx_equal(rotate_towards(Vec3.{ 2, 0, 0 }, Vec3.Y, 3), Vec3.{ 0, 2, 0 }, 1.0e-5), "it stops at the direction");
    expect(approx_equal(rotate_towards(Vec3.X, Vec3.Y, -0.25), Vec3.{ cos(0.25), -sin(0.25), 0 }, 1.0e-5), "a negative step turns away");
    side := rotate_towards(Vec3.X, Vec3.NEG_X, 0.5);

    expect(approx_equal(length(side), 1, 1.0e-5) && approx_equal(angle_between(Vec3.X, side), 0.5, 1.0e-5), "opposite vectors turn about some axis");
    expect(approx_equal(rotate_towards(Vec3.X, Vec3.X, 0.5), Vec3.X, 1.0e-6), "already there");
} @test

orthonormal_pairs_complete_a_basis :: () {
    for v: Vec3.[Vec3.X, Vec3.Y, Vec3.Z, Vec3.NEG_X, Vec3.NEG_Y, Vec3.NEG_Z, normalize(Vec3.{ 1, 2, 3 }), normalize(Vec3.{ -3, 0.1, -2 }), normalize(Vec3.{ 0.01, 0.01, -1 })] {
        a, b := any_orthonormal_pair(v);
        expect(approx_equal(length(a), 1, 1.0e-5) && approx_equal(length(b), 1, 1.0e-5), tprint("unit length for %", v));
        expect(approx_equal(dot(a, b), 0, 1.0e-5) && approx_equal(dot(a, v), 0, 1.0e-5) && approx_equal(dot(b, v), 0, 1.0e-5), tprint("perpendicular for %", v));
    }

    a, b := any_orthonormal_pair(DVec3.Z);

    expect(approx_equal(length(a), 1, 1.0e-14) && approx_equal(dot(a, b), 0, 1.0e-14), "float64");
} @test

normalized_projections_match_the_general_ones :: () {
    a := Vec3.{ 3, -4, 5 };
    n := normalize(Vec3.{ 1, 2, -2 });

    expect(approx_equal(project_normalized(a, n), project(a, n), 1.0e-5) && approx_equal(reject_normalized(a, n), reject(a, n), 1.0e-5), "the same as project and reject");
    expect(approx_equal(project_normalized(a, n) + reject_normalized(a, n), a, 1.0e-5), "the parts add up");
    expect(approx_equal(dot(reject_normalized(a, n), n), 0, 1.0e-5), "the rejection is perpendicular");
} @test

vector_angle_of_a_2d_vector :: () {
    expect(to_angle(Vec2.X) == 0 && approx_equal(to_angle(Vec2.{ -1, 0 }), PI, 1.0e-6) && approx_equal(to_angle(Vec2.{ 0, -3 }), -HALF_PI, 1.0e-6), "to_angle");
    expect(approx_equal(to_angle(from_angle(Vec2, 0.7)), 0.7, 1.0e-6) && approx_equal(to_angle(DVec2.{ 1, 1 }), DPI / 4, 1.0e-15), "from_angle and back");
} @test

componentwise_functions_match_the_scalar_ones :: () {
    v := Vec3.{ 0.5, 2, 9 };

    expect(sqrt(v) == Vec3.{ sqrt(0.5), sqrt(2.0), 3 } && is_nan(sqrt(Vec2.{ -1, 4 })), "sqrt");
    expect(exp(v) == Vec3.{ exp(0.5), exp(2.0), exp(9.0) } && log(v) == Vec3.{ log(0.5), log(2.0), log(9.0) }, "exp and log");
    expect(sin(v) == Vec3.{ sin(0.5), sin(2.0), sin(9.0) } && cos(v) == Vec3.{ cos(0.5), cos(2.0), cos(9.0) }, "sin and cos");
    expect(pow(v, 2) == Vec3.{ 0.25, 4, 81 } && pow(v, Vec3.{ 2, 0.5, 0 }) == Vec3.{ 0.25, sqrt(2.0), 1 }, "pow");
    expect(approx_equal(pow(Vec3.{ 0.2, 0.5, 1 }, 2.2), Vec3.{ 0.02899, 0.21764, 1 }, 1.0e-5), "a gamma curve");
    expect(sqrt(DVec2.{ 2, 16 }) == DVec2.{ sqrt(cast(float64) 2), 4 }, "float64");
} @test

min_and_max_positions_name_the_first_extreme :: () {
    expect(min_position(Vec3.{ 3, -1, 2 }) == 1 && max_position(Vec3.{ 3, -1, 2 }) == 0, "Vec3");
    expect(min_position(IVec4.{ 5, 7, -2, -2 }) == 2 && max_position(IVec4.{ 5, 7, 7, 1 }) == 1, "the first of equal elements");
    expect(min_position(UVec2.{ 4, 3 }) == 1 && max_position(Vec2.{ 4, 3 }) == 0, "UVec2 and Vec2");
} @test

euclidean_remainders_are_never_negative :: () {
    expect(rem_euclid(IVec4.{ -1, 5, -9, 8 }, IVec4.{ 4, 4, 4, 4 }) == IVec4.{ 3, 1, 3, 0 }, "negative dividends wrap");
    expect(div_euclid(IVec4.{ -1, 5, -9, 8 }, IVec4.{ 4, 4, 4, 4 }) == IVec4.{ -1, 1, -3, 2 }, "and round down");
    expect(rem_euclid(IVec2.{ 7, -7 }, IVec2.{ -4, -4 }) == IVec2.{ 3, 1 } && div_euclid(IVec2.{ 7, -7 }, IVec2.{ -4, -4 }) == IVec2.{ -1, 2 }, "negative divisors");
    expect(rem_euclid(IVec2.{ -1, 5 }, 4) == IVec2.{ 3, 1 } && div_euclid(IVec2.{ -1, 5 }, 4) == IVec2.{ -1, 1 }, "one divisor for every element");
    expect(rem_euclid(UVec2.{ 7, 8 }, UVec2.{ 4, 4 }) == UVec2.{ 3, 0 } && div_euclid(UVec2.{ 7, 8 }, 4) == UVec2.{ 1, 2 }, "unsigned");
    expect(rem_euclid(Vec3.{ -0.5, 2.5, -4 }, Vec3.{ 2, 2, 2 }) == Vec3.{ 1.5, 0.5, 0 } && div_euclid(Vec3.{ -0.5, 2.5, -4 }, 2) == Vec3.{ -1, 1, -2 }, "floats");
    expect(rem_euclid(Vec2.{ 5.5, -5.5 }, Vec2.{ -2, -2 }) == Vec2.{ 1.5, 0.5 } && div_euclid(Vec2.{ 5.5, -5.5 }, -2) == Vec2.{ -2, 3 }, "float negative divisors");
} @test

euclidean_division_rebuilds_the_dividend :: () {
    for i: -13..13 for b : s32.[-5, -4, -3, -1, 1, 2, 3, 7] {
        a := cast(s32) i;
        q := div_euclid(IVec2.{ a, a }, IVec2.{ b, b }).x;
        r := rem_euclid(IVec2.{ a, a }, IVec2.{ b, b }).x;
        expect(a == b * q + r && r >= 0 && r < scalar_abs_of(b), tprint("% divided by %: % and %", a, b, q, r));
    }
} @test

scalar_abs_of :: (x: s32) -> s32 {
    return ifx x < 0 then -x else x;
}

// ---- Matrices ----

rotation_translation_is_a_placement_without_scale :: () {
    q := from_axis_angle(Quat, normalize(Vec3.{ 1, 2, 3 }), 0.8);
    t := Vec3.{ 4, -5, 6 };

    expect(from_rotation_translation(Mat4, q, t) == from_scale_rotation_translation(Mat4, Vec3.ONE, q, t), "Mat4");
    expect(from_rotation_translation(Affine3, q, t) == from_scale_rotation_translation(Affine3, Vec3.ONE, q, t), "Affine3");
    expect(from_rotation_translation(Affine3A, q, t) == from_scale_rotation_translation(Affine3A, Vec3.ONE, q, t), "Affine3A");
    expect(approx_equal(transform_point(from_rotation_translation(DMat4, rotation_z(DQuat, DHALF_PI), DVec3.{ 1, 2, 3 }), DVec3.X), DVec3.{ 1, 3, 3 }, 1.0e-14), "float64");
} @test

two_dimensional_placements_round_trip :: () {
    factors, shift := Vec2.{ 2, 3 }, Vec2.{ -4, 5 };
    angle: float = 0.6;
    m := from_scale_angle_translation(Mat3, factors, angle, shift);
    a := from_scale_angle_translation(Affine2, factors, angle, shift);

    expect(approx_equal(transform_point(m, Vec2.{ 1, 1 }), transform_point(a, Vec2.{ 1, 1 }), 1.0e-6), "the same point from a matrix and an affine transform");
    expect(m == translation(Mat3, shift) * rotation(Mat3, angle) * scale(Mat3, factors), "translate, rotate, scale");
    expect(convert(Mat3, a) == m && convert(Affine2, m) == a, "Mat3 and Affine2 agree");
    expect(from_scale_angle_translation(Mat3A, factors, angle, shift) == convert(Mat3A, m), "Mat3A");

    s, r, t := to_scale_angle_translation(m);

    expect(approx_equal(s, factors, 1.0e-5) && approx_equal(r, angle, 1.0e-6) && t == shift, "to_scale_angle_translation of a Mat3");
    s, r, t = to_scale_angle_translation(a);
    expect(approx_equal(s, factors, 1.0e-5) && approx_equal(r, angle, 1.0e-6) && t == shift, "of an Affine2");

    mirrored := from_scale_angle_translation(Mat3, Vec2.{ -2, 3 }, 0.6, shift);

    s, r, t = to_scale_angle_translation(mirrored);
    expect(approx_equal(s, Vec2.{ -2, 3 }, 1.0e-5) && approx_equal(r, 0.6, 1.0e-6), "a mirror keeps a negative X scale");
    expect(approx_equal(transform_point(from_scale_angle_translation(DMat3, DVec2.{ 2, 2 }, DHALF_PI, DVec2.{ 1, 0 }), DVec2.X), DVec2.{ 1, 2 }, 1.0e-14), "float64");
} @test

scale_and_angle_make_a_two_by_two_matrix :: () {
    m := from_scale_angle(Mat2, Vec2.{ 2, 3 }, HALF_PI);
    expect(approx_equal(m * Vec2.X, Vec2.{ 0, 2 }, 1.0e-6) && approx_equal(m * Vec2.Y, Vec2.{ -3, 0 }, 1.0e-6), "columns");
    expect(approx_equal(m, rotation(Mat2, HALF_PI) * diagonal(Mat2, Vec2.{ 2, 3 }), 1.0e-6), "rotate after scale");
    expect(approx_equal(from_scale_angle(DMat2, DVec2.{ 1, 1 }, 0.3), rotation(DMat2, 0.3), 1.0e-15), "float64");
} @test
