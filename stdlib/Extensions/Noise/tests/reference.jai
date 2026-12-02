// Conformance tests for Extensions/Noise against values computed in Python by
// tools/generators/generate_noise_expected.py:
//
// - gradient noise with seed 0 against a port of Ken Perlin's improved-noise reference
//   (ImprovedNoise.java), in 3D and 2D;
// - simplex noise against a port of KdotJPG's OpenSimplex2F (CC0, ../LICENSE-opensimplex2), for several seeds;
// - seeded and tiled gradient noise, value noise, cellular noise and the hash against the
//   definitions in the module header.
//
// Regenerate tests/data/expected.jai with
// `PYTHONPATH=tools python3 tools/generators/generate_noise_expected.py`.
#import "Basic";
#import "Math";
#import "Extensions/Testing";
#import "Extensions/Linear";
#import "Extensions/Noise";
#load "data/expected.jai";

// The inputs are float32 and the module computes in float32, so results agree with the float64
// expected values to a few units of float32 precision.
GRADIENT_EPSILON :: 3.0e-6;
SIMPLEX_EPSILON :: 5.0e-5;

error_of :: (got: float32, expected: float64) -> float64 {
    return abs(cast(float64) got - expected);
}

point_of :: ($V: Type, p: [4] float64) -> V {
    v: V;
    for 0..V.N - 1 v.e[it] = cast(float32) p[it];
    return v;
}

period_of :: ($V: Type, period: [4] s32) -> V {
    v: V;
    for 0..V.N - 1 v.e[it] = period[it];
    return v;
}

gradient_3d_matches_the_published_reference :: () {
    n := make_noise(0);

    for PERLIN3_CASES {
        got := gradient_noise(*n, Vec3.{ cast(float32) it.x, cast(float32) it.y, cast(float32) it.z });
        expect(error_of(got, it.value) <= GRADIENT_EPSILON, tprint("case % at (%, %, %): % vs %", it_index, it.x, it.y, it.z, got, it.value));
    }
} @test

gradient_2d_matches_the_published_reference :: () {
    n := make_noise(0);

    for PERLIN2_CASES {
        got := gradient_noise(*n, Vec2.{ cast(float32) it.x, cast(float32) it.y });
        expect(error_of(got, it.value) <= GRADIENT_EPSILON, tprint("case % at (%, %): % vs %", it_index, it.x, it.y, got, it.value));
    }
} @test

gradient_3d_gives_the_value_of_the_reference_test_point :: () {
    n := make_noise(0);
    got := gradient_noise(*n, Vec3.{ 3.14, 42, 7 });

    expect(abs(cast(float64) got - 0.13691995878400012) <= GRADIENT_EPSILON, tprint("noise(3.14, 42, 7) = %", got));
} @test

seeded_and_tiled_gradient_noise_matches_the_definition :: () {
    for GRADIENT_CASES {
        n := make_noise(it.seed);
        tiled := it.period[0] != 0;
        got: float32;

        if it.dims == 1 {
            got = ifx tiled then gradient_noise_tiled(*n, cast(float32) it.p[0], it.period[0]) else gradient_noise(*n, cast(float32) it.p[0]);
        } else if it.dims == 2 {
            got = ifx tiled then gradient_noise_tiled(*n, point_of(Vec2, it.p), period_of(IVec2, it.period)) else gradient_noise(*n, point_of(Vec2, it.p));
        } else if it.dims == 3 {
            got = ifx tiled then gradient_noise_tiled(*n, point_of(Vec3, it.p), period_of(IVec3, it.period)) else gradient_noise(*n, point_of(Vec3, it.p));
        } else {
            got = ifx tiled then gradient_noise_tiled(*n, point_of(Vec4, it.p), period_of(IVec4, it.period)) else gradient_noise(*n, point_of(Vec4, it.p));
        }

        expect(error_of(got, it.value) <= GRADIENT_EPSILON, tprint("case % (seed %, %D, period %): % vs %", it_index, it.seed, it.dims, it.period, got, it.value));
    }
} @test

value_noise_matches_the_definition :: () {
    for VALUE_CASES {
        n := make_noise(it.seed);
        tiled := it.period[0] != 0;
        got: float32;

        if it.dims == 1 {
            got = ifx tiled then value_noise_tiled(*n, cast(float32) it.p[0], it.period[0]) else value_noise(*n, cast(float32) it.p[0]);
        } else if it.dims == 2 {
            got = ifx tiled then value_noise_tiled(*n, point_of(Vec2, it.p), period_of(IVec2, it.period)) else value_noise(*n, point_of(Vec2, it.p));
        } else if it.dims == 3 {
            got = ifx tiled then value_noise_tiled(*n, point_of(Vec3, it.p), period_of(IVec3, it.period)) else value_noise(*n, point_of(Vec3, it.p));
        } else {
            got = ifx tiled then value_noise_tiled(*n, point_of(Vec4, it.p), period_of(IVec4, it.period)) else value_noise(*n, point_of(Vec4, it.p));
        }

        expect(error_of(got, it.value) <= GRADIENT_EPSILON, tprint("case % (seed %, %D, period %): % vs %", it_index, it.seed, it.dims, it.period, got, it.value));
    }
} @test

simplex_noise_matches_the_published_reference :: () {
    for SIMPLEX_CASES {
        n := make_noise(it.seed);
        got: float32;

        if it.dims == 2 {
            got = simplex_noise(*n, point_of(Vec2, it.p));
        } else if it.dims == 3 {
            got = simplex_noise(*n, point_of(Vec3, it.p));
        } else {
            got = simplex_noise(*n, point_of(Vec4, it.p));
        }

        expect(error_of(got, it.value) <= SIMPLEX_EPSILON, tprint("case % (seed %, %D at %): % vs %", it_index, it.seed, it.dims, it.p, got, it.value));
    }

} @test

simplex_shuffle_matches_the_published_reference :: () {
    for c: SHUFFLE_CASES {
        n := make_noise(c.seed);
        sum: s64 = 0;

        for i: 0..2047 {
            sum += cast(s64) i * cast(s64) n.shuffle[i];
        }

        for i: 0..7 expect(n.shuffle[i] == c.first[i], tprint("seed %: entry % is % not %", c.seed, i, n.shuffle[i], c.first[i]));
        for i: 0..3 expect(n.shuffle[2044 + i] == c.last[i], tprint("seed %: entry % is % not %", c.seed, 2044 + i, n.shuffle[2044 + i], c.last[i]));

        expect(sum == c.sum, tprint("seed %: checksum % not %", c.seed, sum, c.sum));
    }
} @test

hash_matches_the_definition :: () {
    for HASH_CASES {
        expected := it.value;
        got: u32;

        if it.count == 1 {
            got = hash(cast,no_check(u32) it.cell[0], it.seed);
        } else if it.count == 2 {
            got = hash(IVec2.{ it.cell[0], it.cell[1] }, it.seed);
        } else if it.count == 3 {
            got = hash(IVec3.{ it.cell[0], it.cell[1], it.cell[2] }, it.seed);
        } else {
            got = hash(IVec4.{ it.cell[0], it.cell[1], it.cell[2], it.cell[3] }, it.seed);
        }

        expect(got == expected, tprint("case % (%, seed %): % vs %", it_index, it.cell, it.seed, got, expected));
    }
} @test

cellular_noise_matches_the_definition :: () {
    for CELLULAR_CASES {
        n := make_noise(it.seed);
        kind := cast(Cell_Distance) it.distance;
        jitter := cast(float32) it.jitter;
        tiled := it.period[0] != 0;
        got: Cellular;

        if it.dims == 2 {
            p := Vec2.{ cast(float32) it.p[0], cast(float32) it.p[1] };
            got = ifx tiled then cellular_tiled(*n, p, IVec2.{ it.period[0], it.period[1] }, kind, jitter) else cellular(*n, p, kind, jitter);
        } else {
            p := Vec3.{ cast(float32) it.p[0], cast(float32) it.p[1], cast(float32) it.p[2] };
            got = ifx tiled then cellular_tiled(*n, p, IVec3.{ it.period[0], it.period[1], it.period[2] }, kind, jitter) else cellular(*n, p, kind, jitter);
        }

        expect(error_of(got.f1, it.f1) <= 2.0e-5 && error_of(got.f2, it.f2) <= 2.0e-5, tprint("case % (seed %, %D, %): f1 % vs %, f2 % vs %", it_index, it.seed, it.dims, kind, got.f1, it.f1, got.f2, it.f2));
        expect(got.id == it.id, tprint("case %: id % vs %", it_index, got.id, it.id));
    }
} @test
