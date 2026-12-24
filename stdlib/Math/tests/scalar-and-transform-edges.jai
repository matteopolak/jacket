#import "Basic";
#import "Extensions/Testing";

frac_and_fmod_cycling_stay_below_their_end :: () {
    // The exact answer is closer to the end than any other number: the one just below it is the nearest that is in range.
    expect(M.frac(cast(float32) -1.0e-20) == 0h3f7fffff);
    expect(M.frac(cast(float64) -1.0e-20) == 0h3fefffff_ffffffff);
    expect(M.frac(cast(float32) -0.25) == 0.75);

    for divisor: float64.[3, 0.1, 1.0e-3, 7.3, -3, -0.1, -7.3] {
        for scale: float64.[-1.0e-30, 1.0e-30, -1.0e-17, 1.0e-17, 1, -1, 3, -3, 1234567, -1234567] {
            for step: float64.[0, 1.0e-16, -1.0e-16] {
                x := scale * (1 + step) * divisor;
                wide := M.fmod_cycling(x, divisor);
                narrow := M.fmod_cycling(cast(float) x, cast(float) divisor);

                expect(ifx divisor > 0 then wide >= 0 && wide < divisor else wide <= 0 && wide > divisor, tprint("fmod_cycling(%, %) gave %", x, divisor, wide));
                expect(ifx divisor > 0 then narrow >= 0 && narrow < cast(float) divisor else narrow <= 0 && narrow > cast(float) divisor, tprint("fmod_cycling(%, %) gave %", cast(float) x, cast(float) divisor, narrow));
            }
        }
    }

    expect(M.fmod_cycling(cast(float) -1.0e-10, 3.0) > 2.9999);
    expect(M.fmod_cycling(cast(float64) -1.0e-20, 3.0) > 2.9999);
    expect(M.fmod_cycling(cast(float64) -1, 3.0) == 2);
    expect(M.fmod_cycling(cast(float64) 1, -3.0) == -2);
} @test

frexp_and_ldexp_are_inverses_across_the_range :: () {
    values := float64.[1, -1, 0.1, 3.5, 1.0e300, -1.0e-300, 4.9e-324, 2.2250738585072014e-308, 1.7976931348623157e308];

    for values {
        fraction, power := M.frexp(it);
        expect(M.abs(fraction) >= 0.5 && M.abs(fraction) < 1);
        expect(M.ldexp(fraction, power) == it);
    }

    fraction, power := M.frexp(cast(float64) 4.9e-324);

    expect(fraction == 0.5 && power == -1073);
} @test

frexp_and_ldexp_pass_special_values_through :: () {
    zero, zero_power := M.frexp(cast(float64) 0);

    expect(zero == 0 && zero_power == 0);
    expect(M.signbit(M.frexp(cast(float64) -0.0)) == 1);
    infinity := M.ldexp(cast(float64) 1, 5000);

    expect(M.isinf(infinity));
    expect(M.ldexp(cast(float64) -1, -5000) == 0);
    expect(M.signbit(M.ldexp(cast(float64) -1, -5000)) == 1);
    expect(M.ldexp(cast(float64) 1, 0) == 1);
    expect(M.ldexp(cast(float64) 1, -1074) == 4.9e-324);
    expect(M.ldexp(cast(float64) 1, 1023) == 8.98846567431158e307);
} @test

// The wanted values come from exact rational arithmetic rounded once.
ldexp_rounds_a_subnormal_result_once :: () {
    check :: (x: float64, power: s32, wanted: float64) {
        got := M.ldexp(x, power);

        expect(got == wanted, tprint("ldexp(%, %) gave % for %", x, power, formatFloat(got, mode = .SCIENTIFIC, trailing_width = 17), formatFloat(wanted, mode = .SCIENTIFIC, trailing_width = 17)));
        expect(M.ldexp(-x, power) == -wanted);
    }

    check(0h3FECE9BD1BF65EFF, -1030, 0h00000E74DE8DFB2F);
    check(0h3FE56D1E0A6A9501, -1030, 0h00000AB68F05354B);
    check(0h3FE6205F75C9B901, -1030, 0h00000B102FBAE4DD);
    check(0h3FE00E04297DD6FF, -1030, 0h000008070214BEEB);
    check(0h3D78000000000001, -1035, 0h0000000000000001);

    // Far past both ends, in several steps.
    expect(M.ldexp(cast(float64) 1.0e308, -2100) == 0);
    expect(M.ldexp(cast(float64) 4.9e-324, 2097) == M.ldexp(cast(float64) 1, 1023));
} @test

signbit_sees_negative_zero_and_nan_sign :: () {
    expect(M.signbit(cast(float64) 0.0) == 0);
    expect(M.signbit(cast(float64) -0.0) == 1);
    expect(M.signbit(-M.FLOAT64_INFINITY) == 1);
    expect(M.signbit(M.FLOAT64_INFINITY) == 0);
} @test

nan_and_infinity_classification :: () {
    nan_float: float32 = M.FLOAT32_NAN;
    isnan, isinf := M.is_nan_is_inf(nan_float);

    expect(isnan && !isinf);
    isnan, isinf = M.is_nan_is_inf(-M.FLOAT32_INFINITY);
    expect(!isnan && isinf);
    isnan, isinf = M.is_nan_is_inf(cast(float32) 1);
    expect(!isnan && !isinf);
    isnan, isinf = M.is_nan_is_inf(M.FLOAT64_NAN);
    expect(isnan && !isinf);
    isnan, isinf = M.is_nan_is_inf(M.FLOAT64_INFINITY);
    expect(!isnan && isinf);
    isnan, isinf = M.is_nan_is_inf(cast(float64) 5.0e-324);
    expect(!isnan && !isinf);
} @test

tan_and_cot_are_reciprocal_away_from_the_poles :: () {
    for angle: float64.[0.3, 1.0, -0.7, 2.5] {
        expect(M.abs(M.tan(angle) * M.cot(angle) - 1) < 0.000001);
        expect(M.abs(M.tan(cast(float) angle) - cast(float) M.tan(angle)) < 0.0001);
    }

    expect(M.abs(M.tan(M.PI64 / 2)) > 1.0e10);
    expect(M.abs(M.cot(cast(float64) 0)) > 1.0e10 || M.isinf(M.cot(cast(float64) 0)));
    expect(M.isnan(M.tan(M.FLOAT64_INFINITY)));
} @test

clamping_in_place :: () {
    x := -5;

    M.Clamp(*x, 0, 10);
    expect_equal(x, 0);
    x = 5;
    M.Clamp(*x, 0, 10);
    expect_equal(x, 5);
    x = 10;
    M.Clamp(*x, 0, 10);
    expect_equal(x, 10);
    x = 5;
    M.Clamp(*x, 10, 0);
    expect_equal(x, 0);

    f: float = 2.5;

    M.Clamp(*f, 0, 1);
    expect(f == 1);
    nan := M.FLOAT32_NAN;

    M.Clamp(*nan, 0, 1);
    expect(M.isnan(nan));
} @test

cross_product_follows_the_right_hand_rule :: () {
    x := M.xyz(1, 0, 0);
    y := M.xyz(0, 1, 0);
    z := M.xyz(0, 0, 1);

    expect(M.cross_product(x, y) == z);
    expect(M.cross_product(y, x) == -z);
    expect(M.cross_product(y, z) == x);
    expect(M.cross_product(z, x) == y);
    expect(M.cross_product(x, x) == M.xyz(0, 0, 0));

    a := M.xyz(1, 2, 3);
    b := M.xyz(-4, 5, 0.5);
    c := M.cross_product(a, b);

    expect(M.dot(c, a) == 0 && M.dot(c, b) == 0);
    expect(M.cross_product(a, a * 2) == M.xyz(0, 0, 0));
} @test

distances_and_squared_lengths :: () {
    expect(M.distance(M.xy(1, 1), M.xy(4, 5)) == 5);
    expect(M.distance(M.xyz(1, 1, 1), M.xyz(1, 1, 1)) == 0);
    expect(M.distance(M.xyzw(0, 0, 0, 0), M.xyzw(2, 2, 2, 2)) == 4);
    expect(M.length_squared(M.xy(3, 4)) == 25);
    expect(M.length_squared(M.xyz(-1, -2, -2)) == 9);
    expect(M.length_squared(M.xyzw(1, 1, 1, 1)) == 4);
    expect(M.length_squared(M.xyz(0, 0, 0)) == 0);
} @test

wide_lengths_survive_values_that_overflow_float :: () {
    big := M.xyz(cast(float) 1.5e38, cast(float) 2.0e38, 0);

    expect(M.abs(M.length_wide(big) - 2.5e38) < 1.0e32);
    unit := M.unit_vector_wide(big);

    expect(M.abs(unit.x - 0.6) < 0.00001 && M.abs(unit.y - 0.8) < 0.00001);
    expect(M.unit_vector_wide(M.xyz(0, 0, 0)) == M.xyz(0, 0, 0));
} @test

make_vectors_from_parts :: () {
    expect(M.make_vector2(2) == M.xy(2, 2));
    expect(M.make_vector3(M.xy(1, 2), 3) == M.xyz(1, 2, 3));
    expect(M.make_vector3(float.[4, 5, 6]) == M.xyz(4, 5, 6));
    expect(M.make_vector4(M.xyz(1, 2, 3), 4) == M.xyzw(1, 2, 3, 4));
} @test

quaternion_rotation_roundtrips_through_a_matrix :: () {
    axis := M.unit_vector(M.xyz(1, 2, -0.5));
    q: M.Quaternion;

    M.set_from_axis_and_angle(*q, axis, 1.2);

    m := M.rotation_matrix(M.Matrix3, q);
    back := M.get_rotation(m);
    same := M.abs(M.dot_product(q, back)) > 0.99999;

    expect(same);

    v := M.xyz(0.3, -2, 5);
    rotated := M.rotate(v, q);

    expect(M.length(M.transform_vector(m, v) - rotated) < 0.0001);
    expect(M.abs(M.length(rotated) - M.length(v)) < 0.0001);

    undone := M.rotate(rotated, M.conjugate(q));

    expect(M.length(undone - v) < 0.0001);

    m4 := M.rotation_matrix(M.Matrix4, q);

    expect(M.abs(M.determinant(m4) - 1) < 0.0001);
} @test

axis_and_angle_of_the_identity_and_of_a_flipped_quaternion :: () {
    x, y, z, angle := M.get_axis_and_angle(M.Quaternion.{});

    expect(x == 1 && y == 0 && z == 0 && angle == 0);

    q: M.Quaternion;

    M.set_from_axis_and_angle(*q, M.xyz(0, 0, 1), 0.5);
    negated := M.Quaternion.{ -q.x, -q.y, -q.z, -q.w };

    x, y, z, angle = M.get_axis_and_angle(negated);
    expect(M.abs(angle - (2 * M.PI64 - 0.5)) < 0.0001);
    expect(M.abs(z + 1) < 0.0001);
} @test

slerp_takes_the_short_way_and_hits_both_ends :: () {
    a: M.Quaternion;
    b: M.Quaternion;

    M.set_from_axis_and_angle(*b, M.xyz(0, 1, 0), 2.0);

    start := M.slerp(a, b, 0);
    finish := M.slerp(a, b, 1);

    expect(M.abs(M.dot_product(start, a) - 1) < 0.0001);
    expect(M.abs(M.dot_product(finish, b) - 1) < 0.0001);

    opposite := M.Quaternion.{ -b.x, -b.y, -b.z, -b.w };
    mid_same := M.slerp(a, b, 0.5);
    mid_opposite := M.slerp(a, opposite, 0.5);

    expect(M.abs(M.dot_product(mid_same, mid_opposite)) > 0.9999);

    _, _, _, angle := M.get_axis_and_angle(mid_same);

    expect(M.abs(angle - 1.0) < 0.0001);

    equal := M.slerp(b, b, 0.3);

    expect(M.abs(M.dot_product(equal, b) - 1) < 0.0001);
    expect(M.abs(M.length(equal) - 1) < 0.0001);

    beyond := M.slerp(a, b, 2);
    _, _, _, doubled := M.get_axis_and_angle(beyond);

    expect(M.abs(doubled - 2.0) < 0.001 || M.abs(doubled - (2 * M.PI64 - 2.0)) < 0.001 || M.abs(doubled - 4.0) < 0.001);
} @test

nlerp_endpoints_and_unit_length :: () {
    a: M.Quaternion;
    b: M.Quaternion;

    M.set_from_axis_and_angle(*b, M.xyz(1, 0, 0), 1.0);
    expect(M.nlerp(a, b, 0) == a);
    expect(M.abs(M.dot_product(M.nlerp(a, b, 1), b) - 1) < 0.0001);
    expect(M.abs(M.length(M.nlerp(a, b, 0.25)) - 1) < 0.0001);
} @test

determinant_and_inverse_of_known_matrices :: () {
    expect(M.determinant(M.Matrix4_Identity) == 1);
    expect(M.determinant(M.make_scale_matrix4(M.xyz(2, 3, 4))) == 24);
    singular := M.make_scale_matrix4(M.xyz(2, 0, 4));

    expect(M.determinant(singular) == 0);

    ok, inverse := M.inverse_lengyel(singular);

    expect(!ok);
    expect(inverse == M.Matrix4_Identity);

    tiny := M.make_scale_matrix4(M.xyz(0.01, 0.01, 0.01));

    ok, inverse = M.inverse_lengyel(tiny);
    expect(!ok);
    ok, inverse = M.inverse_lengyel(tiny, 0.0000000001);
    expect(ok);
    expect(M.abs(inverse._11 - 100) < 0.01);

    m := M.make_translation_matrix4(M.xyz(1, 2, 3)) * M.make_scale_matrix4(M.xyz(2, 4, 8));

    ok, inverse = M.inverse_lengyel(m);
    expect(ok);
    product := m * inverse;

    for 0..15 {
        wanted: float = ifx it % 5 == 0 then 1 else 0;
        expect(M.abs(product.floats[it] - wanted) < 0.0001);
    }
} @test

transposing_twice_restores_a_matrix :: () {
    m := M.Matrix3.{ 1, 2, 3, 4, 5, 6, 7, 8, 9 };
    t := M.transpose(m);

    expect(t._12 == 4 && t._21 == 2 && t._13 == 7 && t._31 == 3);
    expect(M.transpose(t) == m);

    m4: M.Matrix4;
    for 0..15 m4.floats[it] = cast(float) it;

    t4 := M.transpose(m4);

    expect(t4._12 == m4._21 && t4._14 == m4._41 && t4._43 == m4._34);
    expect(M.transpose(t4) == m4);

    in_place := m;

    M.transpose(*in_place);
    expect(in_place == t);
    expect(M.identity_of(M.Matrix3) == M.Matrix3_Identity);
    expect(M.identity_of(M.Matrix4) == M.Matrix4_Identity);
} @test

view_and_projection_matrices_map_known_points :: () {
    view := M.make_look_at_matrix(M.xyz(3, 2, 1), M.xyz(3, 2, -4), M.xyz(0, 1, 0), x_is_forward = false);
    eye := M.transform_point(view, M.xyz(3, 2, 1));

    expect(M.length(eye) < 0.0001);
    ahead := M.transform_point(view, M.xyz(3, 2, -4));

    expect(M.abs(ahead.z + 5) < 0.0001 && M.abs(ahead.x) < 0.0001 && M.abs(ahead.y) < 0.0001);

    forward := M.make_look_at_matrix(M.xyz(0, 0, 0), M.xyz(10, 0, 0), M.xyz(0, 0, 1));

    ahead = M.transform_point(forward, M.xyz(10, 0, 0));
    expect(M.abs(ahead.x - 10) < 0.0001 && M.abs(ahead.y) < 0.0001 && M.abs(ahead.z) < 0.0001);

    ortho := M.orthographic_projection_matrix(0, 10, 0, 4, 1, 3, depth_range_01 = true);
    near := ortho * M.xyzw(0, 0, -1, 1);
    far := ortho * M.xyzw(10, 4, -3, 1);

    expect(M.abs(near.x + 1) < 0.0001 && M.abs(near.y + 1) < 0.0001 && M.abs(near.z) < 0.0001);
    expect(M.abs(far.x - 1) < 0.0001 && M.abs(far.y - 1) < 0.0001 && M.abs(far.z - 1) < 0.0001);
} @test

polar_decomposition_of_a_singular_matrix_stays_orthogonal :: () {
    singular := M.Matrix3.{ 1, 0, 0, 0, 0, 0, 0, 0, 0 };
    q, s, det := M.polar_decomp(singular);

    expect(M.abs(det) < 0.0001);

    should_be_identity := q * M.transpose(q);

    for 0..8 {
        wanted: float = ifx it % 4 == 0 then 1 else 0;
        expect(M.abs(should_be_identity.floats[it] - wanted) < 0.001);
    }

    back := q * s;
    for 0..8 expect(M.abs(back.floats[it] - singular.floats[it]) < 0.001);

    mirror := M.Matrix3.{ -1, 0, 0, 0, 1, 0, 0, 0, 1 };

    q, s, det = M.polar_decomp(mirror);
    expect(M.abs(det + 1) < 0.0001);
} @test

polar_decomposition_is_orthogonal_for_flat_and_nearly_flat_matrices :: () {
    check :: (name: string, m: M.Matrix3) {
        q, s := M.polar_decomp(m);
        product := M.transpose(q) * q;
        back := q * s;

        for 0..8 {
            wanted: float = ifx it % 4 == 0 then 1 else 0;

            expect(M.abs(product.floats[it] - wanted) < 0.00001, tprint("%: transpose(q) * q is %", name, product));
            expect(M.abs(back.floats[it] - m.floats[it]) < 0.00001, tprint("%: q * s is %", name, back));
        }

        expect(s._12 == s._21 && s._13 == s._31 && s._23 == s._32, tprint("%: s is %", name, s));
    }

    a := M.xyz(1, 2, 3);
    b := M.xyz(0.3, -0.7, 0.2);

    check("rank one", M.make_matrix_from_rows(b * a.x, b * a.y, b * a.z, M.Matrix3));
    check("rank two", M.Matrix3.{ 1, 2, 3, 4, 5, 6, 7, 8, 9 });
    check("zero", M.Matrix3.{});

    left, right: M.Quaternion;

    M.set_from_axis_and_angle(*left, M.unit_vector(M.xyz(1, 2, 3)), 1.1);
    M.set_from_axis_and_angle(*right, M.unit_vector(M.xyz(-2, 1, 1)), 0.7);

    for thin: float.[0.001, 0.0001, 0.0000001] {
        stretch := M.Matrix3_Identity;
        stretch._22 = thin;
        stretch._33 = thin;
        check(tprint("thin %", thin), M.rotation_matrix(M.Matrix3, left) * stretch * M.rotation_matrix(M.Matrix3, right));
    }
} @test

a_tiny_rotation_still_gives_a_unit_axis :: () {
    axis := M.unit_vector(M.xyz(1, 2, 3));

    for angle: float.[1.0e-18, 1.0e-20, 1.0e-22, 1.0e-30] {
        q: M.Quaternion;

        M.set_from_axis_and_angle(*q, axis, angle);
        x, y, z, theta := M.get_axis_and_angle(q);

        expect(M.abs(x * x + y * y + z * z - 1) < 0.000001, tprint("% about %: axis % % %", angle, axis, x, y, z));
        expect(M.abs(theta - angle) <= angle * 0.001, tprint("angle % read back as %", angle, theta));
    }
} @test

planes_from_points_and_normals :: () {
    plane := M.normalized_plane_from_points(M.xyz(0, 0, 2), M.xyz(1, 0, 2), M.xyz(0, 1, 2));

    expect(plane.normal == M.xyz(0, 0, 1));
    expect(M.plane_dot(plane, M.xyz(5, 5, 5)) == 3);
    expect(M.plane_dot(plane, M.xyz(5, 5, 2)) == 0);

    flipped := M.normalized_plane_from_points(M.xyz(0, 0, 2), M.xyz(0, 1, 2), M.xyz(1, 0, 2));

    expect(flipped.normal == M.xyz(0, 0, -1));
    expect(M.get_normal(flipped) == flipped.normal);

    other := M.plane_from_point_and_normal(M.xyz(1, 1, 1), M.xyz(0, 2, 0));

    expect(other.d == -2);
    expect(M.plane_dot(M.xyz(9, 1, 9), other) == 0);
} @test

#scope_file

M :: #import "Math";
// Cites: [@apilatosba/nvidia_sadeg, modules/osor_vulkan/example/src/main.jai:225], [@dinkelspiel/lavender, src/compositor/anim.jai:26]
