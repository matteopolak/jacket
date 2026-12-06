// `Mat3A` and `Affine3A`, the 16-aligned forms of `Mat3` and `Affine3`. Each operation must give the
// same elements as the packed type: the checks run it on both and compare through `convert`.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Linear";

layout_is_sixteen_byte_aligned :: () {
    expect(size_of(Mat3A) == 48 && align_of(Mat3A) == 16, "Mat3A is 48 bytes, 16-aligned");
    expect(size_of(Affine3A) == 64 && align_of(Affine3A) == 16, "Affine3A is 64 bytes, 16-aligned");
    expect(size_of(Mat3) == 36 && size_of(Affine3) == 48, "the packed forms stay packed");
    m: Mat3A;
    a: Affine3A;

    expect(m == Mat3A.IDENTITY && a == Affine3A.IDENTITY, "a new value is the identity");
    expect(Mat3A.ZERO.cols[1] == Vec3A.ZERO && m.cols[1] == Vec3A.Y, "columns are Vec3A");
    expect(type_of(a.basis) == Mat3A && type_of(a.origin) == Vec3A, "an Affine3A holds a Mat3A and a Vec3A");
} @test

array_elements_are_spaced_sixteen_bytes_apart :: () {
    items: [3] Mat3A;
    first := cast(u64) *items[0];
    second := cast(u64) *items[1];
    expect(second - first == 48 && first % 16 == 0 && second % 16 == 0, "consecutive matrices keep their alignment");
} @test

constructors_match_the_packed_matrix :: () {
    q := from_axis_angle(Quat, normalize(Vec3.{ 1, 2, 3 }), 0.7);
    angle: float = 0.9;
    axis := normalize(Vec3.{ -1, 0.5, 2 });

    expect(convert(Mat3, rotation_x(Mat3A, angle)) == rotation_x(Mat3, angle), "rotation_x");
    expect(convert(Mat3, rotation_y(Mat3A, angle)) == rotation_y(Mat3, angle), "rotation_y");
    expect(convert(Mat3, rotation_z(Mat3A, angle)) == rotation_z(Mat3, angle), "rotation_z");
    expect(convert(Mat3, from_axis_angle(Mat3A, axis, angle)) == from_axis_angle(Mat3, axis, angle), "from_axis_angle");
    expect(convert(Mat3, from_quat(Mat3A, q)) == from_quat(Mat3, q), "from_quat");
    expect(convert(Mat3, from_euler(Mat3A, .ZXY, 0.1, 0.2, 0.3)) == from_euler(Mat3, .ZXY, 0.1, 0.2, 0.3), "from_euler");
    expect(convert(Mat3, scale(Mat3A, Vec3.{ 2, 3, 4 })) == scale(Mat3, Vec3.{ 2, 3, 4 }), "scale");
    expect(convert(Mat3, diagonal(Mat3A, Vec3.{ 2, 3, 4 })) == diagonal(Mat3, Vec3.{ 2, 3, 4 }), "diagonal");
    expect(convert(Mat3, translation(Mat3A, Vec2.{ 5, 6 })) == translation(Mat3, Vec2.{ 5, 6 }), "2D translation");
    expect(convert(Mat3, rotation(Mat3A, angle)) == rotation(Mat3, angle), "2D rotation");

    c0, c1, c2 := Vec3.{ 1, 2, 3 }, Vec3.{ 4, 5, 6 }, Vec3.{ 7, 8, 10 };
    packed := from_cols(c0, c1, c2);
    padded := from_cols(convert(Vec3A, c0), convert(Vec3A, c1), convert(Vec3A, c2));

    expect(convert(Mat3, padded) == packed && type_of(padded) == Mat3A, "from_cols takes Vec3A columns");
    expect(convert(Mat3, from_rows(convert(Vec3A, c0), convert(Vec3A, c1), convert(Vec3A, c2))) == from_rows(c0, c1, c2), "from_rows");
    expect(row(padded, 1) == row(packed, 1) && padded[2] == convert(Vec3A, c2) && padded[2][1] == 8, "row and column access");
} @test

operations_match_the_packed_matrix :: () {
    a := from_axis_angle(Mat3A, normalize(Vec3.{ 1, 1, 0 }), 0.4) * scale(Mat3A, Vec3.{ 1, 2, 3 });
    b := from_euler(Mat3A, .XYZ, 0.2, -0.5, 1.1);
    pa, pb := convert(Mat3, a), convert(Mat3, b);
    v := Vec3.{ 0.5, -1.5, 2 };

    expect(convert(Mat3, a * b) == pa * pb, "product");
    expect(convert(Mat3, a + b) == pa + pb && convert(Mat3, a - b) == pa - pb && convert(Mat3, -a) == -pa, "sum, difference and negation");
    expect(convert(Mat3, a * 2) == pa * 2 && convert(Mat3, 2 * a) == 2 * pa && convert(Mat3, a / 2) == pa / 2, "scalar product and quotient");
    expect(a * v == pa * v && a * convert(Vec3A, v) == convert(Vec3A, pa * v), "matrix times vector, packed or padded");
    expect(a * .{ 0.5, -1.5, 2 } == pa * v, "matrix times an untyped literal");
    expect(convert(Mat3, transpose(a)) == transpose(pa), "transpose");
    expect(determinant(a) == determinant(pa), "determinant");
    expect(a == a && a != b && a == convert(Mat3A, pa), "equality");
    expect(transform_vector(a, Vec2.{ 1, 2 }) == transform_vector(pa, Vec2.{ 1, 2 }), "2D transform_vector");
    expect(transform_point(a, Vec2.{ 1, 2 }) == transform_point(pa, Vec2.{ 1, 2 }), "2D transform_point");

    inv, ok := inverse(a);
    pinv, pok := inverse(pa);

    expect(ok && pok && convert(Mat3, inv) == pinv, "inverse");
    expect(approx_equal(inv * a, Mat3A.IDENTITY, 1.0e-5), "inverse times matrix is the identity");
    _, singular := inverse(Mat3A.ZERO);

    expect(!singular, "a singular matrix has no inverse");
    expect(is_finite(a) && approx_equal(a, a, 0) && !approx_equal(a, b, 1.0e-3), "is_finite and approx_equal");

    for c: 0..2 for r : 0..2 expect(a[c][r] == pa.e[c * 3 + r], tprint("element % of column %", r, c));
} @test

euler_and_quaternion_round_trip :: () {
    m := from_euler(Mat3A, .YXZ, 0.3, 0.2, 0.1);
    a, b, c := to_euler(m, .YXZ);

    expect(approx_equal(a, 0.3, 1.0e-5) && approx_equal(b, 0.2, 1.0e-5) && approx_equal(c, 0.1, 1.0e-5), "to_euler");
    q := from_mat(Quat, m);

    expect(approx_equal(q, from_euler(Quat, .YXZ, 0.3, 0.2, 0.1), 1.0e-6), "from_mat");
    expect(approx_equal(look_at_rh(Mat3A, Vec3.{ 0, 0, 5 }, Vec3.ZERO, Vec3.Y), Mat3A.IDENTITY, 1.0e-6), "look_at_rh");
    expect(convert(Mat3, look_to_lh(Mat3A, Vec3.X, Vec3.Y)) == look_to_lh(Mat3, Vec3.X, Vec3.Y), "look_to_lh");
} @test

conversions_keep_every_element :: () {
    m3 := from_euler(Mat3, .ZYX, 0.4, 0.3, 0.2);
    m3a := convert(Mat3A, m3);

    expect(convert(Mat3, m3a) == m3 && type_of(m3a) == Mat3A, "Mat3 and Mat3A");
    m4 := translation(Mat4, Vec3.{ 1, 2, 3 }) * rotation_x(Mat4, 0.5);

    expect(convert(Mat3, convert(Mat3A, m4)) == convert(Mat3, m4), "Mat4 to Mat3A");
    expect(convert(Mat4, convert(Mat3A, m4)) == convert(Mat4, convert(Mat3, m4)), "Mat3A to Mat4");
    expect(convert(DMat3, m3a) == convert(DMat3, m3), "Mat3A to DMat3");
} @test

affine_matches_the_packed_transform :: () {
    q := from_axis_angle(Quat, normalize(Vec3.{ 1, -1, 2 }), 1.1);
    scales, shift := Vec3.{ 1, 2, 3 }, Vec3.{ 4, -5, 6 };
    a := from_scale_rotation_translation(Affine3A, scales, q, shift);
    p := from_scale_rotation_translation(Affine3, scales, q, shift);
    point := Vec3.{ 0.25, -2, 7 };

    expect(convert(Affine3, a) == p && type_of(convert(Affine3A, p)) == Affine3A, "from_scale_rotation_translation");
    expect(transform_point(a, point) == transform_point(p, point), "transform_point with a Vec3");
    expect(transform_point(a, convert(Vec3A, point)) == convert(Vec3A, transform_point(p, point)), "transform_point with a Vec3A");
    expect(transform_vector(a, point) == transform_vector(p, point), "transform_vector");
    expect(transform_point(a, .{ 0.25, -2, 7 }) == transform_point(p, point), "an untyped literal");

    other := translation(Affine3A, Vec3.{ 1, 2, 3 }) * rotation_y(Affine3A, 0.3) * scale(Affine3A, 2.0);
    pother := translation(Affine3, Vec3.{ 1, 2, 3 }) * rotation_y(Affine3, 0.3) * scale(Affine3, 2.0);

    expect(convert(Affine3, a * other) == p * pother, "composition");
    expect(a == a && a != other, "equality");

    inv, ok := inverse(a);
    pinv, pok := inverse(p);

    expect(ok && pok && convert(Affine3, inv) == pinv, "inverse");
    expect(approx_equal(transform_point(inv, transform_point(a, point)), point, 1.0e-4), "inverse undoes the transform");
    _, singular := inverse(scale(Affine3A, Vec3.{ 1, 0, 1 }));

    expect(!singular, "a flattening transform has no inverse");

    s, r, t := to_scale_rotation_translation(a);

    expect(approx_equal(s, scales, 1.0e-5) && approx_equal(t, shift, 1.0e-6) && approx_equal(r, q, 1.0e-5), "to_scale_rotation_translation");
    expect(is_finite(a) && approx_equal(a, a, 0), "is_finite and approx_equal");
} @test

affine_and_matrix_convert_both_ways :: () {
    a := from_scale_rotation_translation(Affine3A, Vec3.ONE, rotation_z(Quat, 0.6), Vec3.{ 1, 2, 3 });
    m := convert(Mat4, a);

    expect(m == from_scale_rotation_translation(Mat4, Vec3.ONE, rotation_z(Quat, 0.6), Vec3.{ 1, 2, 3 }), "Affine3A to Mat4");
    expect(convert(Affine3A, m) == a, "Mat4 to Affine3A");
    expect(convert(Affine3, a) == convert(Affine3, m), "Affine3A to Affine3");
    expect(type_of(convert(Affine3A, convert(Affine3, a))) == Affine3A && convert(Affine3A, convert(Affine3, a)) == a, "and back");
    expect(convert(Affine3A, DAffine3.IDENTITY) == Affine3A.IDENTITY, "DAffine3 to Affine3A");
    expect(convert(DAffine3, a) == convert(DAffine3, convert(Affine3, a)), "Affine3A to DAffine3");

    view := look_at_rh(Affine3A, Vec3.{ 0, 0, 5 }, Vec3.ZERO, Vec3.Y);

    expect(approx_equal(transform_point(view, Vec3.ZERO), Vec3.{ 0, 0, -5 }, 1.0e-6), "look_at_rh");
    expect(convert(Affine3, view) == look_at_rh(Affine3, Vec3.{ 0, 0, 5 }, Vec3.ZERO, Vec3.Y), "look_at_rh matches Affine3");
} @test

// ---- Properties on random inputs ----

// A small xorshift generator, so the inputs are the same on every run.
Random :: struct {
    state: u64 = 0x2545F4914F6CDD1D;
}

next_float :: (r: *Random, low: float32, high: float32) -> float32 {
    r.state ^= r.state << 13;
    r.state ^= r.state >> 7;
    r.state ^= r.state << 17;
    unit := cast(float32) (r.state >> 40) / cast(float32) (1 << 24);

    return low + (high - low) * unit;
}

random_rotation :: (r: *Random) -> Quat {
    axis := normalize(Vec3.{ next_float(r, -1, 1) + 2, next_float(r, -1, 1), next_float(r, -1, 1) });
    return from_axis_angle(Quat, axis, next_float(r, -3, 3));
}

random_inputs_agree_with_the_packed_types :: () {
    r: Random;

    for 0..199 {
        q := random_rotation(*r);
        s := Vec3.{ next_float(*r, 0.5, 3), next_float(*r, 0.5, 3), next_float(*r, 0.5, 3) };
        t := Vec3.{ next_float(*r, -9, 9), next_float(*r, -9, 9), next_float(*r, -9, 9) };
        p := Vec3.{ next_float(*r, -9, 9), next_float(*r, -9, 9), next_float(*r, -9, 9) };

        a := from_scale_rotation_translation(Affine3A, s, q, t);
        packed := from_scale_rotation_translation(Affine3, s, q, t);
        m := from_quat(Mat3A, q) * scale(Mat3A, s);
        pm := from_quat(Mat3, q) * scale(Mat3, s);

        expect(transform_point(a, p) == transform_point(packed, p), tprint("transform_point at %", it));
        expect(m * p == pm * p, tprint("matrix times vector at %", it));
        inv, ok := inverse(a);
        pinv, pok := inverse(packed);

        expect(ok == pok && convert(Affine3, inv) == pinv, tprint("inverse at %", it));
        expect(approx_equal(inv * a, Affine3A.IDENTITY, 1.0e-4), tprint("inverse times transform at %", it));
        minv, mok := inverse(m);
        pminv, pmok := inverse(pm);

        expect(mok == pmok && convert(Mat3, minv) == pminv, tprint("matrix inverse at %", it));
    }
} @test
