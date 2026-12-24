// Small helpers added after the glam port: remainder, reciprocal, midpoint, move_towards, matrix
// division, one-number scales, Quat normalize_or and rotation-only look_at.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Linear";

integer_vectors_take_remainders :: () {
    expect(IVec3.{ 7, -7, 8 } % IVec3.{ 4, 4, 4 } == IVec3.{ 3, -3, 0 }, "the remainder of an IVec3 and an IVec3 follows the dividend's sign");
    expect(IVec2.{ 7, -7 } % 4 == IVec2.{ 3, -3 }, "the remainder of an IVec2 and a scalar");
    expect(UVec4.{ 5, 6, 7, 8 } % UVec4.{ 3, 3, 3, 3 } == UVec4.{ 2, 0, 1, 2 }, "the remainder of two UVec4");
    expect(UVec3.{ 5, 6, 7 } % 3 == UVec3.{ 2, 0, 1 }, "the remainder of a UVec3 and a scalar");

    cell := IVec2.{ 13, 29 };

    expect(cell % 8 == IVec2.{ 5, 5 } && cell / 8 * 8 + cell % 8 == cell, "a cell splits into block and offset");
} @test

reciprocals :: () {
    expect(recip(Vec3.{ 2, 4, 0.5 }) == Vec3.{ 0.5, 0.25, 2 }, "Vec3");
    expect(recip(DVec2.{ 8, -2 }) == DVec2.{ 0.125, -0.5 }, "DVec2");

    r := recip(Vec2.{ 0, 1 });
    expect(r.y == 1 && !is_finite(r), "a zero element gives infinity");
} @test

midpoints_and_steps_toward_a_target :: () {
    expect(midpoint(Vec2.{ 0, 4 }, Vec2.{ 2, 8 }) == Vec2.{ 1, 6 }, "midpoint");
    expect(midpoint(DVec3.ZERO, DVec3.{ 2, 4, 6 }) == DVec3.{ 1, 2, 3 }, "DVec3 midpoint");

    expect(move_towards(Vec2.ZERO, Vec2.{ 10, 0 }, 3) == Vec2.{ 3, 0 }, "a partial step");
    expect(move_towards(Vec2.{ 9, 0 }, Vec2.{ 10, 0 }, 3) == Vec2.{ 10, 0 }, "a step that would pass the target stops at it");
    expect(move_towards(Vec2.{ 10, 0 }, Vec2.{ 10, 0 }, 3) == Vec2.{ 10, 0 }, "already there");
    expect(move_towards(Vec2.ZERO, Vec2.{ 10, 0 }, -3) == Vec2.{ -3, 0 }, "a negative step moves away");

    p := move_towards(Vec3.ZERO, Vec3.{ 3, 4, 0 }, 2.5);

    expect(approx_equal(p, Vec3.{ 1.5, 2, 0 }, 1.0e-6), tprint("diagonal step: %", p));
} @test

matrices_divide_by_a_scalar :: () {
    m := Mat3.{ cols = .[.{ 2, 4, 6 }, .{ 8, 10, 12 }, .{ 14, 16, 18 }] };
    h := m / 2;

    expect(h.cols[0] == Vec3.{ 1, 2, 3 } && h.cols[2] == Vec3.{ 7, 8, 9 }, "Mat3 / scalar");
    expect(h * 2 == m, "times the scalar again");
    expect(diagonal(DMat4, DVec4.{ 4, 4, 4, 4 }) / 4 == DMat4.IDENTITY, "DMat4");
} @test

one_number_scales :: () {
    p := Vec3.{ 1, 2, 3 };

    expect(transform_point(scale(Mat4, 2.0), p) == Vec3.{ 2, 4, 6 }, "Mat4");
    expect(scale(Mat4, 2.0) == scale(Mat4, Vec3.{ 2, 2, 2 }), "Mat4 is the vector form");
    expect(scale(Mat4, 2.0).cols[3] == Vec4.{ 0, 0, 0, 1 }, "the last row and column are untouched");
    expect(transform_point(scale(Affine3, 3.0), p) == Vec3.{ 3, 6, 9 }, "Affine3");
    expect(transform_point(scale(Affine2, 3.0), Vec2.{ 1, 2 }) == Vec2.{ 3, 6 }, "Affine2");
    expect(transform_point(scale(DMat4, 0.5), DVec3.{ 2, 4, 6 }) == DVec3.{ 1, 2, 3 }, "DMat4");
    expect(scale(Mat4, 2) == scale(Mat4, 2.0), "an integer literal");
} @test

uniform_scale_in_a_placement :: () {
    q := rotation_y(Quat, 0.5);
    t := Vec3.{ 1, 2, 3 };
    one := from_scale_rotation_translation(Mat4, 2.0, q, t);
    three := from_scale_rotation_translation(Mat4, Vec3.{ 2, 2, 2 }, q, t);

    expect(one == three, "Mat4 with a number is the same as with three equal factors");

    a := from_scale_rotation_translation(Affine3, 2.0, q, t);

    expect(approx_equal(convert(Mat4, a), one, 1.0e-6), "Affine3");

    s, r, tr := to_scale_rotation_translation(one);

    expect(approx_equal(s, Vec3.{ 2, 2, 2 }, 1.0e-5) && approx_equal(r, q, 1.0e-6) && approx_equal(tr, t, 1.0e-6), "it reads back");

    d := from_scale_rotation_translation(DMat4, 0.5, DQuat.IDENTITY, DVec3.{ 0, 1, 0 });

    expect(transform_point(d, DVec3.{ 2, 0, 0 }) == DVec3.{ 1, 1, 0 }, "DMat4");

    literal := from_scale_rotation_translation(Mat4, .{ 2, 2, 2 }, Quat.IDENTITY, .{ 0, 1, 0 });

    expect(transform_point(literal, Vec3.X) == Vec3.{ 2, 1, 0 }, "untyped literals still give the vector form");
} @test

quaternion_normalize_or :: () {
    expect(normalize_or(Quat.{ 0, 0, 0, 0 }, Quat.IDENTITY) == Quat.IDENTITY, "the zero quaternion gives the fallback");
    expect(normalize_or(Quat.{ 0, 0, 0, 2 }, rotation_x(Quat, 1)) == Quat.IDENTITY, "a finite one is normalized");

    huge := Quat.{ 1.0e30, 0, 0, 0 };

    expect(normalize_or(huge, Quat.IDENTITY) == Quat.IDENTITY, "one whose length overflows gives the fallback");

    q := normalize_or(Quat.{ 1, 2, 3, 4 }, Quat.IDENTITY);

    expect(is_normalized(q) && q == normalize(Quat.{ 1, 2, 3, 4 }), "it agrees with normalize");
    expect(normalize_or(DQuat.{ 0, 0, 0, 0 }, DQuat.IDENTITY) == DQuat.IDENTITY, "DQuat");
} @test

look_at_for_rotations_matches_the_view_matrix :: () {
    eye := Vec3.{ 3, 2, 5 };
    target := Vec3.{ -1, 0.5, 2 };

    view := look_at_rh(Mat4, eye, target, Vec3.Y);
    turn := look_at_rh(Mat3, eye, target, Vec3.Y);

    expect(approx_equal(turn, convert(Mat3, view), 1.0e-6), "Mat3 is the rotation part of the Mat4 view");

    q := look_at_rh(Quat, eye, target, Vec3.Y);

    expect(approx_equal(q * Vec3.X, turn * Vec3.X, 1.0e-5) && approx_equal(q * Vec3.Y, turn * Vec3.Y, 1.0e-5), "Quat is the same rotation");

    ahead := normalize(target - eye);

    expect(approx_equal(turn * ahead, Vec3.NEG_Z, 1.0e-5), "the direction faced lands on -Z");

    view_lh := look_at_lh(Mat4, eye, target, Vec3.Y);

    expect(approx_equal(look_at_lh(Mat3, eye, target, Vec3.Y), convert(Mat3, view_lh), 1.0e-6), "left-handed Mat3");
    expect(approx_equal(look_at_lh(Quat, eye, target, Vec3.Y) * ahead, Vec3.Z, 1.0e-5), "left-handed Quat");
} @test

look_to_for_rotations :: () {
    d := Vec3.{ 0, 0, -3 };

    expect(approx_equal(look_to_rh(Mat3, d, Vec3.Y), Mat3.IDENTITY, 1.0e-6), "facing -Z is no turn");
    expect(approx_equal(look_to_rh(Quat, d, Vec3.Y), Quat.IDENTITY, 1.0e-6), "facing -Z is no turn, as a Quat");
    expect(approx_equal(look_to_lh(Mat3, -d, Vec3.Y), Mat3.IDENTITY, 1.0e-6), "facing +Z in a left-handed view");

    q := look_to_rh(DQuat, DVec3.{ 1, 0, 0 }, DVec3.Y);

    expect(approx_equal(q * DVec3.X, DVec3.NEG_Z, 1.0e-12), "DQuat");
    expect(is_normalized(look_to_rh(Quat, Vec3.{ 1, 1, 1 }, Vec3.Y)), "a unit quaternion");
} @test

untyped_literals_take_the_vector_type_of_the_matrix_or_quaternion :: () {
    m := translation(Mat4, Vec3.{ 1, 2, 3 });
    r := m * .{ 1, 2, 3, 1 };

    expect(type_of(r) == Vec4 && r == Vec4.{ 2, 4, 6, 1 }, "Mat4 times a literal is a Vec4");
    expect(type_of(rotation_z(Mat3, 1) * .{ 1, 0, 0 }) == Vec3, "Mat3 times a literal is a Vec3");
    expect(type_of(rotation(Mat2, 1) * .{ 1, 0 }) == Vec2, "Mat2 times a literal is a Vec2");
    expect(type_of(rotation_z(DMat3, 1) * .{ 1, 0, 0 }) == DVec3, "DMat3 times a literal is a DVec3");
    expect(m * .{ 1, 2, 3, 1 } == m * Vec4.{ 1, 2, 3, 1 }, "the same as the typed vector");

    q := rotation_y(Quat, HALF_PI);

    expect(type_of(q * .{ 0, 0, 1 }) == Vec3 && approx_equal(q * .{ 0, 0, 1 }, Vec3.X, 1.0e-6), "Quat times a literal");
    expect(type_of(rotation_y(DQuat, 1) * .{ 0, 0, 1 }) == DVec3, "DQuat times a literal is a DVec3");
    expect(type_of(rotation_z(Mat3A, 1) * .{ 1, 0, 0 }) == Vec3, "Mat3A times a literal is a Vec3");

    a := translation(Affine3, Vec3.{ 1, 2, 3 });

    expect(transform_point(a, .{ 1, 1, 1 }) == Vec3.{ 2, 3, 4 } && transform_vector(a, .{ 1, 1, 1 }) == Vec3.ONE, "affine points");
    expect(transform_point(m, .{ 1, 1, 1 }) == Vec3.{ 2, 3, 4 } && transform_vector(m, .{ 1, 1, 1 }) == Vec3.ONE, "matrix points");
    expect(transform_point(translation(Mat3, Vec2.{ 1, 2 }), .{ 1, 1 }) == Vec2.{ 2, 3 }, "2D matrix points");
    expect(approx_equal(project_point(perspective_rh_zo(Mat4, HALF_PI, 1, 1, 10), .{ 0, 0, -10 }).z, 1, 1.0e-6), "project_point");
    expect(transform_point(translation(DAffine3, DVec3.{ 1, 2, 3 }), .{ 1, 1, 1 }) == DVec3.{ 2, 3, 4 }, "float64 affine points");
} @test
