#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Geometry";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";

deterministic_trig_matches_libm :: (t: *Test) {
    x := -20.0;
    while x < 20 {
        assert(abs(dsin(cast(float) x) - sin(cast(float) x)) < 0.000002);
        assert(abs(dcos(cast(float) x) - cos(cast(float) x)) < 0.000002);
        x += 0.0137;
    }

    for i: 1..399 {
        a := cast(float) i * 0.0157 - PI;
        y := dsin(a);
        c := dcos(a);
        assert(abs(datan2(y, c) - a) < 0.00001);
    }
} @test

simd_culling_matches_scalar :: (t: *Test) {
    rng: Prng;
    spheres: Sphere_Soa;

    defer free(*spheres);
    for 0..1000 add(*spheres, Vec3.{ next_range(*rng, -50, 50), next_range(*rng, -50, 50), next_range(*rng, -50, 50) }, next_range(*rng, 0.1, 3));

    f := frustum_zo(Frustum, perspective_infinite_reverse_rh_zo(Mat4, PI / 3, 1.5, 0.1) * view_matrix(Vec3.{ 0, 0, 20 }, Quat.{}));
    a := NewArray(spheres.count, u8);
    b := NewArray(spheres.count, u8);

    defer {
        array_free(a);
        array_free(b);
    }

    n := cull_spheres(f, *spheres, a);
    m := cull_spheres_scalar(f, *spheres, b);

    assert(n == m && n > 0 && n < spheres.count);
    for a assert(it == b[it_index]);
} @test

transform_roundtrip :: (t: *Test) {
    tr := Transform.{ position = Vec3.{ 1, 2, 3 }, rotation = quat_euler(0.2, 1.1, -0.4), scale = Vec3.{ 2, 2, 2 } };
    p := Vec3.{ 0.5, -1, 4 };
    q := transform_point(tr, p);
    m := transform_matrix(tr);
    r := transform_point(m, p);

    assert(approx_equal(q, r, 0.0001));
    assert(approx_equal(transform_point(inverse(tr), q), p, 0.0001));
} @test
