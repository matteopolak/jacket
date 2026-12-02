// Properties checked on random inputs. The generators keep values in ranges where float32 stays
// accurate: elements in [-10, 10], angles in (-pi, pi), scales away from zero.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Linear";
#import "Math";

uniform :: (rng: *Rng, low: float64, high: float64) -> float64 {
    return low + (high - low) * rng_unit(rng);
}

any_vec3 :: (rng: *Rng) -> Vec3 {
    return .{ cast(float) uniform(rng, -10, 10), cast(float) uniform(rng, -10, 10), cast(float) uniform(rng, -10, 10) };
}

any_dvec3 :: (rng: *Rng) -> DVec3 {
    return .{ uniform(rng, -10, 10), uniform(rng, -10, 10), uniform(rng, -10, 10) };
}

any_quat :: (rng: *Rng) -> Quat {
    axis := normalize_or(any_vec3(rng), Vec3.Y);
    return from_axis_angle(Quat, axis, cast(float) uniform(rng, -PI, PI));
}

// A placement with scales from 0.25 to 4 in either direction, so it always has an inverse.
any_mat4 :: (rng: *Rng) -> Mat4 {
    factor :: (rng: *Rng) -> float {
        f := cast(float) uniform(rng, 0.25, 4);
        return ifx rng_chance(rng, 2) then -f else f;
    }

    s := Vec3.{ factor(rng), factor(rng), factor(rng) };

    return from_scale_rotation_translation(Mat4, s, any_quat(rng), any_vec3(rng));
}

Angles :: struct {
    order: Euler_Order;
    a: float64;
    b: float64;
    c: float64;
}

// The middle angle stays 0.1 radians clear of the gimbal lock at +-pi/2.
any_angles :: (rng: *Rng) -> Angles {
    return .{
        cast(Euler_Order) rng_below(rng, 6),
        uniform(rng, -PI64 + 0.01, PI64 - 0.01),
        uniform(rng, -PI64 / 2 + 0.1, PI64 / 2 - 0.1),
        uniform(rng, -PI64 + 0.01, PI64 - 0.01),
    };
}

a_matrix_times_its_inverse_is_the_identity :: (m: Mat4) {
    inv, ok := inverse(m);
    expect(ok, tprint("no inverse for %", m));
    expect(approx_equal(inv * m, Mat4.IDENTITY, 1.0e-4) && approx_equal(m * inv, Mat4.IDENTITY, 1.0e-4), tprint("inverse(m) * m = %", inv * m));
} @test @property(300) @generate(any_mat4) @generate(any_quat) @generate(any_vec3)

normalized_vectors_have_length_one :: (v: DVec3) {
    assume(length(v) > 1.0e-6);
    expect(approx_equal(length(normalize(v)), 1, 1.0e-12), tprint("|normalize(%)| = %", v, length(normalize(v))));
    expect(approx_equal(length(normalize(convert(Vec3, v))), 1, 1.0e-6), "float32");
} @test @property(300) @generate(any_dvec3)

a_rotation_times_its_conjugate_is_the_identity :: (q: Quat) {
    expect(approx_equal(q * conjugate(q), Quat.IDENTITY, 1.0e-6) && approx_equal(conjugate(q) * q, Quat.IDENTITY, 1.0e-6), tprint("q * conjugate(q) = %", q * conjugate(q)));
    expect(approx_equal(q * inverse(q), Quat.IDENTITY, 1.0e-6), "inverse");
} @test @property(300) @generate(any_quat) @generate(any_vec3)

euler_angles_read_back_unchanged :: (angles: Angles) {
    using angles;
    q := from_euler(DQuat, order, a, b, c);
    ra, rb, rc := to_euler(q, order);

    expect(abs(ra - a) < 1.0e-9 && abs(rb - b) < 1.0e-9 && abs(rc - c) < 1.0e-9, tprint("% (%, %, %) read back as (%, %, %)", order, a, b, c, ra, rb, rc));

    m := from_euler(DMat3, order, a, b, c);
    ma, mb, mc := to_euler(m, order);

    expect(abs(ma - a) < 1.0e-9 && abs(mb - b) < 1.0e-9 && abs(mc - c) < 1.0e-9, tprint("DMat3 % (%, %, %) read back as (%, %, %)", order, a, b, c, ma, mb, mc));
} @test @property(300) @generate(any_angles)

transform_point_matches_the_homogeneous_product :: (m: Mat4, p: Vec3) {
    expected := truncate(m * extend(p, 1));
    expect(approx_equal(transform_point(m, p), expected, 1.0e-4), tprint("transform_point % vs %", transform_point(m, p), expected));
    expect(approx_equal(transform_vector(m, p), truncate(m * extend(p, 0)), 1.0e-4), "transform_vector");
    expect(approx_equal(transform_point(convert(Affine3, m), p), expected, 1.0e-4), "Affine3");
} @test @property(300) @generate(any_mat4) @generate(any_quat) @generate(any_vec3)

slerp_stays_on_the_unit_sphere_between_its_ends :: (a: Quat, b: Quat) {
    for i: 0..10 {
        t := cast(float) i / 10;
        q := slerp(a, b, t);
        expect(is_normalized(q), tprint("slerp at % has length %", t, length(q)));
        expect(angle_between(a, q) <= angle_between(a, b) + 1.0e-3, tprint("slerp at % overshoots", t));
    }
} @test @property(100) @generate(any_quat) @generate(any_vec3)
