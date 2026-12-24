// Translated from glam's tests (github.com/bitshifter/glam-rs, MIT OR Apache-2.0; license texts in
// ../LICENSE-glam-MIT and ../LICENSE-glam-APACHE), adapted to this API.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Linear";
#import "Math";

deg :: (d: $T) -> T {
    return radians(d);
}

// glam's default approx tolerance.
QUAT_EPS :: 1.0e-6;

rotations_agree_across_constructors :: ($Q: Type, $V3: Type, $M3: Type, $M4: Type) {
    T :: Q.T;
    zero := deg(cast(T) 0);
    yaw := deg(cast(T) 30);
    pitch := deg(cast(T) 60);
    roll := deg(cast(T) 90);

    y0 := rotation_y(Q, yaw);

    expect(is_normalized(y0), "y0 normalized");
    axis, angle := to_axis_angle(y0);

    expect(approx_equal(axis, V3.Y, QUAT_EPS) && approx_equal(angle, yaw, QUAT_EPS), tprint("y0 axis angle: % %", axis, angle));
    expect(approx_equal(y0, from_euler(Q, .YXZ, yaw, zero, zero), QUAT_EPS), "y0 from_euler");
    expect(approx_equal(y0, from_axis_angle(Q, V3.Y, yaw), QUAT_EPS), "y0 from_axis_angle");
    expect(approx_equal(y0, from_mat(Q, rotation_y(M3, yaw)), QUAT_EPS), "y0 from_mat");
    expect(approx_equal(y0, from_mat(Q, from_quat(M3, y0)), QUAT_EPS), "y0 round trip");

    x0 := rotation_x(Q, pitch);

    expect(is_normalized(x0), "x0 normalized");
    axis, angle = to_axis_angle(x0);
    expect(approx_equal(axis, V3.X, QUAT_EPS) && approx_equal(angle, pitch, QUAT_EPS), tprint("x0 axis angle: % %", axis, angle));
    expect(approx_equal(x0, from_euler(Q, .YXZ, zero, pitch, zero), QUAT_EPS), "x0 from_euler");
    expect(approx_equal(x0, from_axis_angle(Q, V3.X, pitch), QUAT_EPS), "x0 from_axis_angle");
    x3 := from_mat(Q, rotation_x(M4, deg(cast(T) 180)));

    expect(is_normalized(x3) && approx_equal(rotation_x(Q, deg(cast(T) 180)), x3, QUAT_EPS), tprint("x3: %", x3));

    z0 := rotation_z(Q, roll);

    expect(is_normalized(z0), "z0 normalized");
    axis, angle = to_axis_angle(z0);
    expect(approx_equal(axis, V3.Z, QUAT_EPS) && approx_equal(angle, roll, QUAT_EPS), tprint("z0 axis angle: % %", axis, angle));
    expect(approx_equal(z0, from_euler(Q, .YXZ, zero, zero, roll), QUAT_EPS), "z0 from_euler");
    expect(approx_equal(z0, from_axis_angle(Q, V3.Z, roll), QUAT_EPS), "z0 from_axis_angle");
    expect(approx_equal(z0, from_mat(Q, rotation_z(M4, roll)), QUAT_EPS), "z0 from_mat");

    yx0 := y0 * x0;

    expect(is_normalized(yx0) && approx_equal(yx0, from_euler(Q, .YXZ, yaw, pitch, zero), QUAT_EPS), "yx");

    yxz0 := y0 * x0 * z0;

    expect(is_normalized(yxz0) && approx_equal(yxz0, from_euler(Q, .YXZ, yaw, pitch, roll), QUAT_EPS), "yxz");

    // The conjugate of z0 removes its rotation again.
    yx2 := yxz0 * conjugate(z0);

    expect(approx_equal(yx0, yx2, QUAT_EPS), "conjugate removes z0");
    expect(approx_equal(inverse(y0) * y0, Q.IDENTITY, QUAT_EPS), "inverse");

    // Matrix and quaternion composition agree.
    yxz2 := from_mat(Q, from_quat(M4, yxz0));

    expect(approx_equal(yxz0, yxz2, QUAT_EPS), "through Mat4");

    // Order matters: three non-commuting rotations.
    expect(!approx_equal(z0 * x0 * y0, yxz0, QUAT_EPS), "order matters");
}

rotations_agree_across_constructors :: () {
    rotations_agree_across_constructors(Quat, Vec3, Mat3, Mat4);
    rotations_agree_across_constructors(DQuat, DVec3, DMat3, DMat4);
} @test

lengths_dots_and_normalizing :: ($Q: Type) {
    T :: Q.T;
    q0 := from_euler(Q, .YXZ, deg(cast(T) 45), deg(cast(T) 180), deg(cast(T) 90));

    expect(is_normalized(q0), "q0 normalized");
    expect(approx_equal(length_squared(q0), 1, QUAT_EPS) && approx_equal(length(q0), 1, QUAT_EPS), "q0 length");
    expect(approx_equal(q0, normalize(q0), QUAT_EPS), "normalize keeps a unit quaternion");
    expect(approx_equal(dot(q0, q0), 1, QUAT_EPS), "dot");

    q1 := q0 * 2;

    expect(!is_normalized(q1), "q1 not normalized");
    expect(approx_equal(length_squared(q1), 4, QUAT_EPS) && approx_equal(length(q1), 2, QUAT_EPS), "q1 length");
    expect(approx_equal(q0, normalize(q1), QUAT_EPS), "normalize q1");
    expect(approx_equal(dot(q0, q1), 2, QUAT_EPS), "dot q0 q1");
}

lengths_dots_and_normalizing :: () {
    lengths_dots_and_normalizing(Quat);
    lengths_dots_and_normalizing(DQuat);
} @test

slerp_and_nlerp_hit_both_ends_and_the_middle :: ($Q: Type) {
    T :: Q.T;
    q0 := rotation_y(Q, 0);

    expect(approx_equal(q0, slerp(q0, q0, 0), QUAT_EPS) && approx_equal(q0, slerp(q0, q0, 1), QUAT_EPS), "slerp to itself");

    q1 := rotation_y(Q, deg(cast(T) 90));

    expect(approx_equal(q0, slerp(q0, q1, 0), 1.0e-3), "slerp at 0");
    expect(approx_equal(q1, slerp(q0, q1, 1), 1.0e-3), "slerp at 1");
    expect(approx_equal(rotation_y(Q, deg(cast(T) 45)), slerp(q0, q1, 0.5), 1.0e-3), "slerp at 0.5");

    expect(approx_equal(q0, nlerp(q0, q1, 0), QUAT_EPS), "nlerp at 0");
    expect(approx_equal(q1, nlerp(q0, q1, 1), QUAT_EPS), "nlerp at 1");
    expect(approx_equal(rotation_y(Q, deg(cast(T) 45)), nlerp(q0, q1, 0.5), QUAT_EPS), "nlerp at 0.5");

    // Slerp turns at a constant speed.
    s: T = 0;
    while s <= 1 {
        result := slerp(q0, q1, s);
        expect(approx_equal(rotation_y(Q, deg(s * 90)), result, 1.0e-3) && is_normalized(result), tprint("slerp at %", s));
        s += 0.01;
    }

    // Nearly equal rotations, where slerp falls back to a straight blend.
    q2 := rotation_y(Q, deg(cast(T) 0.0001));

    expect(is_normalized(slerp(q0, q2, 0.5)), "slerp of nearly equal rotations");

    // Opposite signs of the same rotation take the short way.
    expect(approx_equal(slerp(q0, -q1, 0.5) * Vec(3, T).X, slerp(q0, q1, 0.5) * Vec(3, T).X, 1.0e-3), "slerp takes the short way");
}

slerp_and_nlerp_hit_both_ends_and_the_middle :: () {
    slerp_and_nlerp_hit_both_ends_and_the_middle(Quat);
    slerp_and_nlerp_hit_both_ends_and_the_middle(DQuat);
} @test

FLOAT_VECTORS3 :: Vec3.[
    .{ 1, 0, 0 }, .{ 0, 1, 0 }, .{ 0, 0, 1 }, .{ -1, 0, 0 }, .{ 0, -1, 0 }, .{ 0, 0, -1 },
    .{ 0.1, 0.2, 0.3 }, .{ -0.4, 0.5, 0.6 }, .{ 1, 2, -3 }, .{ -4, 5, 0.0001 }, .{ 1.0e-3, 0, 0 },
    .{ 1, 1, 1 }, .{ -1, -1, 1 }, .{ 0.5, -0.5, 0.25 },
];

rotation_arcs_turn_one_direction_onto_another :: () {
    // glam uses 2 * sqrt(f32::EPSILON).
    eps :: 2 * 0.000345266983;

    for from_raw: FLOAT_VECTORS3 {
        from := normalize(from_raw);
        q := from_rotation_arc(Quat, from, from);

        expect(approx_equal(q, Quat.IDENTITY, 1.0e-5), tprint("arc to itself from %: %", from, q));

        q = from_rotation_arc(Quat, from, -from);
        expect(is_normalized(q) && length(q * from + from) < eps, tprint("arc to opposite from %: %", from, q));

        for to_raw: FLOAT_VECTORS3 {
            to := normalize(to_raw);
            q = from_rotation_arc(Quat, from, to);
            expect(is_normalized(q) && length(q * from - to) < eps, tprint("arc % to %: %", from, to, q * from));
        }
    }
} @test

angles_between_rotations :: () {
    TAU :: 2 * PI;
    eps :: 10 * 1.1920929e-7;
    q1 := from_euler(Quat, .YXZ, 0, 0, 0);
    q2 := from_euler(Quat, .YXZ, TAU * 0.25, 0, 0);
    q3 := from_euler(Quat, .YXZ, TAU * 0.5, 0, 0);
    q4 := from_euler(Quat, .YXZ, 0, 0, TAU * 0.25);
    q5 := from_axis_angle(Quat, normalize(Vec3.{ 1, 2, 3 }), TAU * 0.3718);
    q6 := from_axis_angle(Quat, normalize(Vec3.{ -1, 5, 3 }), TAU * 0.94);

    check :: (a: float, b: float, what: string) #expand {
        expect(approx_equal(a, b, eps), tprint("%: % vs %", what, a, b));
    }

    check(angle_between(q1, q2), TAU * 0.25, "q1 q2");
    check(angle_between(q1, q3), TAU * 0.5, "q1 q3");
    check(angle_between(q3, q3), 0, "q3 q3");
    check(angle_between(q3, -q3), 0, "q3 -q3");
    check(angle_between(q4 * q2 * q2, q4 * q2), TAU * 0.25, "q4 q2");
    check(angle_between(q1, q5), TAU * 0.3718, "q1 q5");
    check(angle_between(q5 * q2 * q1, q5 * q2 * q5), TAU * 0.3718, "q5 q2");
    check(angle_between(q3 * q3, q1), 0, "q3^2");
    check(angle_between(q3 * q3 * q3, q3), 0, "q3^3");
    check(angle_between(q3 * q3 * q3 * q3, q1), 0, "q3^4");
    check(angle_between(q1, q6), TAU - TAU * 0.94, "q1 q6");
    check(angle_between(q5 * q1, q5 * q6), TAU - TAU * 0.94, "q5 q6 left");
    check(angle_between(q1 * q5, q6 * q5), TAU - TAU * 0.94, "q5 q6 right");
} @test

axis_angle_round_trips :: () {
    round_trips :: (q: Quat) -> bool {
        axis, angle := to_axis_angle(q);
        q2 := from_axis_angle(Quat, axis, angle);
        return is_normalized(axis) && abs(dot(q, q2) - 1) < 1.0e-6;
    }

    expect(round_trips(.{ 5.2812478e-08, -0.005125593, 8.292661e-08, 0.9999868 }), "tiny rotation");
    expect(round_trips(Quat.IDENTITY), "identity");
    expect(round_trips(.{ 0, 1, 0, 0 }), "half turn");

    q := from_axis_angle(Quat, Vec3.Z, PI * 0.25);
    axis, angle := to_axis_angle(q);

    expect(approx_equal(axis, Vec3.Z, QUAT_EPS) && approx_equal(angle, PI * 0.25, QUAT_EPS), tprint("% %", axis, angle));
} @test

rotating_vectors_matches_the_matrix :: () {
    qrz := rotation_z(Quat, deg(cast(float) 90.0));

    expect(approx_equal(Vec3.Y, qrz * Vec3.X, QUAT_EPS) && approx_equal(Vec3.Y, -qrz * Vec3.X, QUAT_EPS), "qrz X");
    expect(approx_equal(Vec3.NEG_X, qrz * Vec3.Y, QUAT_EPS) && approx_equal(Vec3.NEG_X, -qrz * Vec3.Y, QUAT_EPS), "qrz Y");

    mrz := from_quat(Mat3, qrz);

    expect(approx_equal(Vec3.Y, mrz * Vec3.X, QUAT_EPS) && approx_equal(Vec3.NEG_X, mrz * Vec3.Y, QUAT_EPS), "mrz");

    qrx := rotation_x(Quat, deg(cast(float) 90.0));

    expect(approx_equal(Vec3.X, qrx * Vec3.X, QUAT_EPS) && approx_equal(Vec3.Z, qrx * Vec3.Y, QUAT_EPS), "qrx");
    mrx := from_quat(Mat3, qrx);

    expect(approx_equal(Vec3.X, mrx * Vec3.X, QUAT_EPS) && approx_equal(Vec3.Z, mrx * Vec3.Y, QUAT_EPS), "mrx");

    qrxz := qrz * qrx;

    expect(approx_equal(Vec3.Y, qrxz * Vec3.X, QUAT_EPS) && approx_equal(Vec3.Z, qrxz * Vec3.Y, QUAT_EPS), "qrxz");
    mrxz := mrz * mrx;

    expect(approx_equal(Vec3.Y, mrxz * Vec3.X, QUAT_EPS) && approx_equal(Vec3.Z, mrxz * Vec3.Y, QUAT_EPS), "mrxz");

    qrzx := qrx * qrz;

    expect(approx_equal(Vec3.Z, qrzx * Vec3.X, QUAT_EPS) && approx_equal(Vec3.NEG_X, qrzx * Vec3.Y, QUAT_EPS), "qrzx");

    // The aligned vector rotates the same way.
    expect(approx_equal(qrzx * Vec3A.{ 1, 0, 0 }, Vec3A.{ 0, 0, 1 }, QUAT_EPS), "Vec3A");
} @test

quaternion_operators :: () {
    q := Quat.{ 1, 2, 3, 4 };

    expect(q + q == Quat.{ 2, 4, 6, 8 } && q - q == Quat.{ 0, 0, 0, 0 }, "add sub");
    expect(q * 2 == Quat.{ 2, 4, 6, 8 } && 2 * q == Quat.{ 2, 4, 6, 8 } && q / 2 == Quat.{ 0.5, 1, 1.5, 2 }, "scalar");
    expect(-q == Quat.{ -1, -2, -3, -4 }, "negate");
    expect(Quat.IDENTITY == Quat.{} && Quat.IDENTITY.w == 1, "identity");
    expect(is_finite(q) && !is_finite(Quat.{ 0, 0, 0, FLOAT32_INFINITY }), "finite");
    expect(convert(Vec4, q) == Vec4.{ 1, 2, 3, 4 } && convert(Quat, Vec4.{ 1, 2, 3, 4 }) == q, "as Vec4");
    expect(convert(DQuat, q) == DQuat.{ 1, 2, 3, 4 }, "to DQuat");
    expect(size_of(Quat) == 16 && size_of(DQuat) == 32, "sizes");
} @test

rotation_arcs_reach_nearly_equal_and_nearly_opposite_directions :: () {
    for angle: float64.[1.0e-9, 1.0e-6, 0.001, 0.5, 3.1, PI64 - 1.0e-7] {
        from := normalize(DVec3.{ 1, 2, -1 });
        to := rotation_axis_angle_for_test(DQuat, DVec3.{ 2, -1, 0 }, angle) * from;
        q := from_rotation_arc(DQuat, from, to);

        expect(is_normalized(q) && length(q * from - to) < 1.0e-12, tprint("float64, %: off by %", angle, length(q * from - to)));
    }

    for angle: float32.[0.0002, 0.001, 3.1406, 3.1414] {
        from := Vec3.X;
        to := rotation_z(Quat, angle) * from;
        q := from_rotation_arc(Quat, from, to);

        expect(is_normalized(q) && length(q * from - to) < 2.0e-6, tprint("float32, %: off by %", angle, length(q * from - to)));
    }
} @test

rotation_axis_angle_for_test :: ($Q: Type, axis: Vec(3, Q.T), angle: Q.T) -> Q {
    return from_axis_angle(Q, normalize(axis), angle);
}
