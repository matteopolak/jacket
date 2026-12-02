// Translated from glam's tests (github.com/bitshifter/glam-rs, MIT OR Apache-2.0; license texts in
// ../LICENSE-glam-MIT and ../LICENSE-glam-APACHE), adapted to this API.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Linear";
#import "Math";

MAT_EPS :: 1.0e-6;

// The tests the float32 and float64 matrices share.
four_by_four :: ($M: Type) {
    T :: M.T;
    V4 :: Vec(4, T);
    V3 :: Vec(3, T);
    Q :: Quat_Of(T);

    deg :: (d: T) -> T {
        return radians(d);
    }

    m := from_cols(V4.{ 1, 2, 3, 4 }, V4.{ 5, 6, 7, 8 }, V4.{ 9, 10, 11, 12 }, V4.{ 13, 14, 15, 16 });
    mt := transpose(m);

    expect(mt[0] == V4.{ 1, 5, 9, 13 } && mt[1] == V4.{ 2, 6, 10, 14 } && mt[2] == V4.{ 3, 7, 11, 15 } && mt[3] == V4.{ 4, 8, 12, 16 }, tprint("transpose: %", mt));
    expect(from_rows(V4.{ 1, 5, 9, 13 }, V4.{ 2, 6, 10, 14 }, V4.{ 3, 7, 11, 15 }, V4.{ 4, 8, 12, 16 }) == m, "from_rows");
    expect(row(m, 1) == V4.{ 2, 6, 10, 14 } && m.cols[2] == V4.{ 9, 10, 11, 12 } && m.e[4] == 5, "rows and columns");

    // Determinants.
    expect(determinant(M.ZERO) == 0 && determinant(M.IDENTITY) == 1, "determinant of constants");
    expect(approx_equal(determinant(rotation_x(M, deg(90))), 1, MAT_EPS), "rotation_x determinant");
    expect(approx_equal(determinant(rotation_y(M, deg(180))), 1, MAT_EPS), "rotation_y determinant");
    expect(approx_equal(determinant(rotation_z(M, deg(270))), 1, MAT_EPS), "rotation_z determinant");
    expect(determinant(scale(M, V3.{ 2, 2, 2 })) == 8, "scale determinant");
    expect(determinant(from_cols(V4.{ 0, 0, 0, 1 }, V4.{ 1, 0, 0, 0 }, V4.{ 0, 0, 1, 0 }, V4.{ 0, 1, 0, 0 })) == 1, "permutation determinant");

    // Inverses.
    _, ok := inverse(M.ZERO);

    expect(!ok, "ZERO has no inverse");
    inv: M;
    inv, ok = inverse(M.IDENTITY);
    expect(ok && inv == M.IDENTITY, "IDENTITY inverse");

    rotz := rotation_z(M, deg(90));
    rotz_inv := inverse(rotz);

    expect(approx_equal(M.IDENTITY, rotz * rotz_inv, MAT_EPS) && approx_equal(M.IDENTITY, rotz_inv * rotz, MAT_EPS), "rotation inverse");

    trans := translation(M, V3.{ 1, 2, 3 });
    trans_inv := inverse(trans);

    expect(approx_equal(M.IDENTITY, trans * trans_inv, MAT_EPS) && approx_equal(M.IDENTITY, trans_inv * trans, MAT_EPS), "translation inverse");

    sc := scale(M, V3.{ 4, 5, 6 });
    sc_inv := inverse(sc);

    expect(approx_equal(M.IDENTITY, sc * sc_inv, MAT_EPS) && approx_equal(M.IDENTITY, sc_inv * sc, MAT_EPS), "scale inverse");

    all3 := sc * rotz * trans;
    all3_inv := inverse(all3);

    expect(approx_equal(M.IDENTITY, all3 * all3_inv, 1.0e-5) && approx_equal(M.IDENTITY, all3_inv * all3, 1.0e-5), "combined inverse");
    expect(approx_equal(all3_inv, trans_inv * rotz_inv * sc_inv, MAT_EPS), "inverse of a product");

    r := from_cols(V4.{ 1, -0.3, 1, 1 }, V4.{ 0.5, 0.6, 0.7, 0.8 }, V4.{ -0.9, -0.3, 0, 12 }, V4.{ 0.13, 0.14, 0.15, 0.16 });
    r_inv := inverse(r);

    expect(approx_equal(M.IDENTITY, r * r_inv, 1.0e-5) && approx_equal(M.IDENTITY, r_inv * r, 1.0e-5), "a general inverse");

    // A determinant too small for its reciprocal, or cofactors too large, give no inverse.
    tiny := diagonal(M, V4.{ cast(T) 1.0e-300 * cast(T) 1.0e-300, 1, 1, 1 });

    _, ok = inverse(tiny);
    expect(!ok, "subnormal determinant");
    big := sqrt(highest_float(T)) * 2;
    huge := diagonal(M, V4.{ big, big, 1 / big, 1 });

    inv, ok = inverse(huge);
    expect(!ok && inv == M.ZERO, tprint("overflowing cofactors give %", inv));

    // Rotations agree with axis-angle and quaternion forms.
    expect(approx_equal(rotation_x(M, deg(180)), from_axis_angle(M, V3.X, deg(180)), MAT_EPS), "rotation_x vs axis");
    expect(approx_equal(rotation_y(M, deg(180)), from_axis_angle(M, V3.Y, deg(180)), MAT_EPS), "rotation_y vs axis");
    expect(approx_equal(rotation_z(M, deg(180)), from_axis_angle(M, V3.Z, deg(180)), MAT_EPS), "rotation_z vs axis");
    expect(from_quat(M, Q.IDENTITY) == M.IDENTITY, "identity quaternion");

    // Transforming vectors.
    mz := from_axis_angle(M, V3.Z, deg(90));

    expect(approx_equal(V4.NEG_X, mz * V4.Y, MAT_EPS), "mul vec4");
    result3 := transform_vector(mz, V3.Y);

    expect(approx_equal(V3.{ -1, 0, 0 }, result3, MAT_EPS) && approx_equal(result3, truncate(mz * extend(V3.Y, 0)), MAT_EPS), "transform_vector");

    srt := from_scale_rotation_translation(M, V3.{ 0.5, 1.5, 2 }, rotation_x(Q, deg(90)), V3.{ 1, 2, 3 });

    result3 = transform_vector(srt, V3.Y);
    expect(approx_equal(V3.{ 0, 0, 1.5 }, result3, MAT_EPS) && approx_equal(result3, truncate(srt * extend(V3.Y, 0)), MAT_EPS), "srt transform_vector");
    result3 = transform_point(srt, V3.Y);
    expect(approx_equal(V3.{ 1, 2, 4.5 }, result3, MAT_EPS) && approx_equal(result3, truncate(srt * extend(V3.Y, 1)), MAT_EPS), "srt transform_point");

    persp := from_cols(V4.{ 8, 0, 0, 0 }, V4.{ 0, 4, 0, 0 }, V4.{ 0, 0, 2, 2 }, V4.{ 0, 0, 0, 0 });

    expect(approx_equal(project_point(persp, V3.{ 2, 2, 2 }), V3.{ 4, 2, 1 }, MAT_EPS), "project_point");

    s := scale(M, V3.{ 2, 4, 8 });

    expect(s[0] == V4.X * 2 && s[1] == V4.Y * 4 && s[2] == V4.Z * 8 && s[3] == V4.W, "scale columns");
    expect(transform_point(s, V3.ONE) == V3.{ 2, 4, 8 }, "scale point");

    // Euler angles build the same matrix as the axis products.
    yaw, pitch, roll := deg(30), deg(60), deg(90);
    y0 := rotation_y(M, yaw);
    x0 := rotation_x(M, pitch);
    z0 := rotation_z(M, roll);

    expect(approx_equal(y0, from_euler(M, .YXZ, yaw, 0, 0), MAT_EPS), "euler yaw");
    expect(approx_equal(x0, from_euler(M, .YXZ, 0, pitch, 0), MAT_EPS), "euler pitch");
    expect(approx_equal(z0, from_euler(M, .YXZ, 0, 0, roll), MAT_EPS), "euler roll");
    expect(approx_equal(y0 * x0, from_euler(M, .YXZ, yaw, pitch, 0), MAT_EPS), "euler yaw pitch");
    expect(approx_equal(y0 * x0 * z0, from_euler(M, .YXZ, yaw, pitch, roll), MAT_EPS), "euler yaw pitch roll");
}

highest_float :: ($T: Type) -> T {
    #if T == float32 return FLOAT32_MAX;
    else return FLOAT64_MAX;
}

four_by_four :: () {
    four_by_four(Mat4);
    four_by_four(DMat4);
} @test

decomposing_placements :: ($M: Type) {
    T :: M.T;
    V3 :: Vec(3, T);
    Q :: Quat_Of(T);

    s, r, t := to_scale_rotation_translation(M.IDENTITY);

    expect(approx_equal(s, V3.ONE, MAT_EPS) && approx_equal(r, Q.IDENTITY, MAT_EPS) && t == V3.ZERO, "identity");

    in_translation := V3.{ -2, 4, -0.125 };
    in_rotation := from_euler(Q, .YXZ, radians(cast(T) -45), radians(cast(T) 180), radians(cast(T) 270));

    for in_scale: V3.[V3.ONE, .{ 1, 2, 4 }, .{ -4, 1, 2 }] {
        in_mat := from_scale_rotation_translation(M, in_scale, in_rotation, in_translation);

        s, r, t = to_scale_rotation_translation(in_mat);
        // The rotation can differ when the scale is negative, but rebuilds the same matrix.
        expect(approx_equal(s, in_scale, 1.0e-5) && approx_equal(t, in_translation, MAT_EPS), tprint("scale % gives % %", in_scale, s, t));
        expect(approx_equal(in_mat, from_scale_rotation_translation(M, s, r, t), 1.0e-5), tprint("rebuilt with scale %", in_scale));
    }

    // Reflections: an odd number of negative factors moves into x, and the rest stay positive.
    for i: 0..31 {
        rotation := from_euler(Q, .XYZ, (cast(T) i - 16) * 0.13, (cast(T) i - 7) * 0.29, (cast(T) i - 23) * 0.37);

        for signs: 0..7 {
            for magnitude: T.[1.0e-3, 1, 1.0e3] {
                factors := V3.{
                    ifx signs & 1 then -magnitude else magnitude,
                    ifx signs & 2 then cast(T) -2 else 2,
                    ifx signs & 4 then -1 / magnitude else 1 / magnitude,
                };
                tr := V3.{ 0, cast(T) i, -1000 };
                matrix := from_scale_rotation_translation(M, factors, rotation, tr);

                s, r, t = to_scale_rotation_translation(matrix);
                expect(sign(s.x) == sign(determinant(matrix)) && sign(s.x) == sign(element_product(factors)), tprint("reflection sign % %", i, signs));
                expect(s.y > 0 && s.z > 0 && is_normalized(r) && t == tr, tprint("reflection % %: % % %", i, signs, s, r, t));
                rebuilt := from_scale_rotation_translation(M, s, r, t);

                for c: 0..2 {
                    tolerance := 64 * epsilon_of(T) * abs(factors.e[c]) + epsilon_of(T);
                    expect(approx_equal(rebuilt.cols[c], matrix.cols[c], tolerance), tprint("rebuilt column % of % %", c, i, signs));
                }
            }
        }
    }
}

sign :: (x: $T) -> T #modify {
    return T == float32 || T == float64;
} {
    return ifx x < 0 then cast(T) -1 else ifx x > 0 then cast(T) 1 else cast(T) 0;
}

epsilon_of :: ($T: Type) -> T {
    #if T == float32 return 1.1920929e-7;
    else return 2.220446049250313e-16;
}

decomposing_placements :: () {
    decomposing_placements(Mat4);
    decomposing_placements(DMat4);
} @test

three_by_three_and_two_by_two :: () {
    m3 := from_cols(Vec3.{ 1, 2, 3 }, Vec3.{ 4, 5, 6 }, Vec3.{ 7, 8, 10 });

    expect(determinant(m3) == -3, tprint("Mat3 determinant %", determinant(m3)));
    inv3, ok := inverse(m3);

    expect(ok && approx_equal(inv3 * m3, Mat3.IDENTITY, 1.0e-5), "Mat3 inverse");
    expect(transpose(transpose(m3)) == m3, "Mat3 transpose");
    expect(approx_equal(rotation_z(Mat3, PI / 2) * Vec3.X, Vec3.Y, MAT_EPS), "Mat3 rotation");
    expect(approx_equal(rotation_z(Mat3, PI / 2) * Vec3A.{ 1, 0, 0 }, Vec3A.{ 0, 1, 0 }, MAT_EPS), "Mat3 times Vec3A");

    // 2D transforms in a Mat3.
    t2 := translation(Mat3, Vec2.{ 1, 2 }) * rotation(Mat3, PI / 2) * scale(Mat3, Vec2.{ 2, 3 });

    expect(approx_equal(transform_point(t2, Vec2.{ 1, 1 }), Vec2.{ -2, 4 }, 1.0e-5), tprint("2D placement: %", transform_point(t2, Vec2.{ 1, 1 })));
    expect(approx_equal(transform_vector(t2, Vec2.{ 1, 0 }), Vec2.{ 0, 2 }, 1.0e-5), "2D vector");

    m2 := from_cols(Vec2.{ 1, 2 }, Vec2.{ 3, 4 });

    expect(determinant(m2) == -2 && m2 * Vec2.{ 1, 1 } == Vec2.{ 4, 6 }, "Mat2");
    inv2: Mat2;
    inv2, ok = inverse(m2);
    expect(ok && inv2 == from_cols(Vec2.{ -2, 1 }, Vec2.{ 1.5, -0.5 }), tprint("Mat2 inverse %", inv2));
    expect(approx_equal(rotation(Mat2, PI) * Vec2.X, Vec2.NEG_X, MAT_EPS), "Mat2 rotation");
} @test

matrix_operators :: () {
    m := from_cols(Vec4.{ 1, 2, 3, 4 }, Vec4.{ 5, 6, 7, 8 }, Vec4.{ 9, 10, 11, 12 }, Vec4.{ 13, 14, 15, 16 });

    expect(m + m == m * 2 && 2 * m == m * 2, "add and scale");
    expect(m - m == Mat4.ZERO && -m + m == Mat4.ZERO, "subtract and negate");
    expect(m * Mat4.IDENTITY == m && Mat4.IDENTITY * m == m, "identity");
    expect((m * m)[0] == Vec4.{ 90, 100, 110, 120 }, tprint("product %", (m * m)[0]));

    n := m;
    n[3][0] = 50;
    n[1].y += 1;
    expect(n.cols[3].x == 50 && n.cols[1].y == 7 && n.e[12] == 50, "writes through indexing");

    expect(Mat4.{} == Mat4.IDENTITY && Mat3.{} == Mat3.IDENTITY, "a new matrix is the identity");
    expect(diagonal(Mat3, Vec3.{ 1, 2, 3 }).cols[1] == Vec3.{ 0, 2, 0 }, "diagonal");
    expect(is_finite(m) && !is_finite(diagonal(Mat2, Vec2.{ FLOAT32_INFINITY, 1 })), "finite");
    expect(size_of(Mat4) == 64 && size_of(DMat4) == 128 && size_of(Mat3) == 36 && size_of(Mat2) == 16, "sizes");

    // Converting between sizes keeps the shared corner and fills in the identity.
    expect(convert(Mat3, translation(Mat4, Vec3.{ 1, 2, 3 })) == Mat3.IDENTITY, "Mat4 to Mat3");
    expect(convert(Mat4, diagonal(Mat3, Vec3.{ 2, 3, 4 })) == diagonal(Mat4, Vec4.{ 2, 3, 4, 1 }), "Mat3 to Mat4");
    expect(convert(DMat2, m2_values()) == from_cols(DVec2.{ 1, 2 }, DVec2.{ 3, 4 }), "to float64");
} @test

m2_values :: () -> Mat2 {
    return from_cols(Vec2.{ 1, 2 }, Vec2.{ 3, 4 });
}
