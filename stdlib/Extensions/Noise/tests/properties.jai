// Properties checked on random inputs: output ranges, determinism, repeating (tiled) noise,
// continuity and the shape of cellular noise. Points stay within +-50 so float32 keeps enough
// fraction bits for the tolerances below.
#import "Basic";
#import "Math";
#import "Extensions/Testing";
#import "Extensions/Linear";
#import "Extensions/Noise";

// A random seed and point; the tests use as many elements of `p` as the dimension needs.
Probe :: struct {
    seed: u32;
    p: Vec4;
    period: IVec4;
}

uniform :: (rng: *Rng, low: float64, high: float64) -> float32 {
    return cast(float32) (low + (high - low) * rng_unit(rng));
}

any_probe :: (rng: *Rng) -> Probe {
    seed := cast,no_check(u32) rng_u64(rng);
    p := Vec4.{ uniform(rng, -50, 50), uniform(rng, -50, 50), uniform(rng, -50, 50), uniform(rng, -50, 50) };
    period := IVec4.{ cast(s32) rng_range(rng, 1, 9), cast(s32) rng_range(rng, 1, 9), cast(s32) rng_range(rng, 1, 9), cast(s32) rng_range(rng, 1, 9) };

    return .{ seed, p, period };
}

in_unit_range :: (v: float32) -> bool {
    return v >= -1 && v <= 1;
}

// ---- Ranges ----

gradient_noise_stays_in_range :: (probe: Probe) {
    n := make_noise(probe.seed);
    p := probe.p;

    a := gradient_noise(*n, p.x);
    b := gradient_noise(*n, Vec2.{ p.x, p.y });
    c := gradient_noise(*n, Vec3.{ p.x, p.y, p.z });
    d := gradient_noise(*n, p);

    expect(in_unit_range(a) && in_unit_range(b) && in_unit_range(c) && in_unit_range(d), tprint("seed %: % % % % at %", probe.seed, a, b, c, d, p));
} @test @property(400) @generate(any_probe)

simplex_noise_stays_in_range :: (probe: Probe) {
    n := make_noise(probe.seed);
    p := probe.p;

    a := simplex_noise(*n, Vec2.{ p.x, p.y });
    b := simplex_noise(*n, Vec3.{ p.x, p.y, p.z });
    c := simplex_noise(*n, p);
    d := simplex_noise(*n, p.x);

    expect(in_unit_range(a) && in_unit_range(b) && in_unit_range(c) && in_unit_range(d), tprint("seed %: % % % % at %", probe.seed, a, b, c, d, p));
} @test @property(400) @generate(any_probe)

ORIENTATIONS_2D :: Simplex_Orientation.[.CLASSIC, .IMPROVE_X];

ORIENTATIONS_3D :: Simplex_Orientation.[.CLASSIC, .IMPROVE_XY, .IMPROVE_XZ];
ORIENTATIONS_4D :: Simplex_Orientation.[.CLASSIC, .IMPROVE_XYZ, .IMPROVE_XYZ_XY, .IMPROVE_XYZ_XZ, .IMPROVE_XY_ZW];

simplex_orientations_stay_in_range :: (probe: Probe) {
    n := make_noise(probe.seed);
    p := probe.p;
    p2 := Vec2.{ p.x, p.y };
    p3 := Vec3.{ p.x, p.y, p.z };

    for orientation: ORIENTATIONS_2D expect(in_unit_range(simplex_noise(*n, p2, orientation)), tprint("2D % at %", orientation, p2));
    for orientation: ORIENTATIONS_3D expect(in_unit_range(simplex_noise(*n, p3, orientation)), tprint("3D % at %", orientation, p3));
    for orientation: ORIENTATIONS_4D expect(in_unit_range(simplex_noise(*n, p, orientation)), tprint("4D % at %", orientation, p));
} @test @property(400) @generate(any_probe)

tiled_simplex_noise_stays_in_range :: (probe: Probe) {
    n := make_noise(probe.seed);
    p := probe.p;
    q := Vec4.{ cast(float32) probe.period.x, cast(float32) probe.period.y, cast(float32) probe.period.z, cast(float32) probe.period.w };

    a := simplex_noise_tiled(*n, p.x, q.x);
    b := simplex_noise_tiled(*n, Vec2.{ p.x, p.y }, Vec2.{ q.x, q.y });
    c := simplex_noise_tiled(*n, Vec3.{ p.x, p.y, p.z }, Vec3.{ q.x, q.y, q.z });
    d := simplex_noise_tiled(*n, p, q);

    expect(in_unit_range(a) && in_unit_range(b) && in_unit_range(c) && in_unit_range(d), tprint("seed %: % % % % at % period %", probe.seed, a, b, c, d, p, q));
} @test @property(400) @generate(any_probe)

value_noise_stays_in_range :: (probe: Probe) {
    n := make_noise(probe.seed);
    p := probe.p;

    a := value_noise(*n, p.x);
    b := value_noise(*n, Vec2.{ p.x, p.y });
    c := value_noise(*n, Vec3.{ p.x, p.y, p.z });
    d := value_noise(*n, p);

    expect(in_unit_range(a) && in_unit_range(b) && in_unit_range(c) && in_unit_range(d), tprint("seed %: % % % % at %", probe.seed, a, b, c, d, p));
} @test @property(400) @generate(any_probe)

// The documented ranges hold on a dense scan too, not only on random probes.
noise_stays_in_range_on_a_dense_scan :: () {
    n := make_noise(2024);

    // Messages are formatted only for a failure: the scan is 120,000 checks.
    for y: 0..199 {
        for x: 0..199 {
            p := Vec2.{ cast(float32) x * 0.173 - 17, cast(float32) y * 0.211 - 23 };
            q := Vec3.{ p.x, p.y, cast(float32) (x + y) * 0.05 };
            r := Vec4.{ p.x, p.y, q.z, cast(float32) (x * y % 50) * 0.1 };

            gradient_in := in_unit_range(gradient_noise(*n, p)) && in_unit_range(gradient_noise(*n, q)) && in_unit_range(gradient_noise(*n, r));

            if !gradient_in expect(false, tprint("gradient at %", r));

            simplex_in := in_unit_range(simplex_noise(*n, p)) && in_unit_range(simplex_noise(*n, q)) && in_unit_range(simplex_noise(*n, r));

            if !simplex_in expect(false, tprint("simplex at %", r));

            value_in := in_unit_range(value_noise(*n, p)) && in_unit_range(value_noise(*n, q)) && in_unit_range(value_noise(*n, r));

            if !value_in expect(false, tprint("value at %", r));
        }
    }
} @test

noise_uses_the_whole_range_and_is_centered :: () {
    n := make_noise(7);
    sum_g: float64 = 0;
    sum_s: float64 = 0;
    high_g: float32 = 0;
    high_s: float32 = 0;
    count := 40000;

    for i: 0..count - 1 {
        row := i / 200;
        p := Vec3.{ cast(float32) (i % 200) * 0.37, cast(float32) row * 0.41, 5.5 };
        g := gradient_noise(*n, p);
        s := simplex_noise(*n, p);

        sum_g += g;
        sum_s += s;
        high_g = max(high_g, abs(g));
        high_s = max(high_s, abs(s));
    }

    expect(abs(sum_g / count) < 0.05 && abs(sum_s / count) < 0.05, tprint("means % and %", sum_g / count, sum_s / count));
    expect(high_g > 0.6 && high_s > 0.6, tprint("peaks % and %", high_g, high_s));
} @test

// ---- Determinism and seeds ----

noise_is_deterministic :: (probe: Probe) {
    a := make_noise(probe.seed);
    b := make_noise(probe.seed);
    p := probe.p;

    expect(gradient_noise(*a, p) == gradient_noise(*b, p) && gradient_noise(*a, p) == gradient_noise(*a, p), "gradient");
    expect(simplex_noise(*a, p) == simplex_noise(*b, p), "simplex");
    expect(value_noise(*a, p) == value_noise(*b, p), "value");

    ca := cellular(*a, Vec3.{ p.x, p.y, p.z });
    cb := cellular(*b, Vec3.{ p.x, p.y, p.z });

    expect(ca.f1 == cb.f1 && ca.f2 == cb.f2 && ca.id == cb.id, "cellular");
    expect(fbm(*a, p) == fbm(*b, p) && warp(*a, p, 1) == warp(*b, p, 1), "fractal");
} @test @property(200) @generate(any_probe)

different_seeds_give_different_noise :: () {
    a := make_noise(1);
    b := make_noise(2);
    differing := 0;

    for i: 0..99 {
        p := Vec3.{ cast(float32) i * 0.37 + 0.1, cast(float32) i * 0.11 + 0.2, 0.3 };

        if gradient_noise(*a, p) != gradient_noise(*b, p) && simplex_noise(*a, p) != simplex_noise(*b, p) && value_noise(*a, p) != value_noise(*b, p) differing += 1;
    }

    expect(differing > 95, tprint("only % of 100 samples differed between seeds", differing));
} @test

gradient_noise_is_zero_at_whole_numbers :: (probe: Probe) {
    n := make_noise(probe.seed);
    x := Math.floor(probe.p.x);
    y := Math.floor(probe.p.y);
    z := Math.floor(probe.p.z);
    w := Math.floor(probe.p.w);

    expect(gradient_noise(*n, x) == 0 && gradient_noise(*n, Vec2.{ x, y }) == 0 && gradient_noise(*n, Vec3.{ x, y, z }) == 0 && gradient_noise(*n, Vec4.{ x, y, z, w }) == 0, tprint("seed %: not zero at (%, %, %, %)", probe.seed, x, y, z, w));
} @test @property(200) @generate(any_probe)

value_noise_equals_the_cell_hash_at_whole_numbers :: (probe: Probe) {
    n := make_noise(probe.seed);
    x := Math.floor(probe.p.x);
    y := Math.floor(probe.p.y);
    cell := IVec2.{ cast(s32) x, cast(s32) y };

    expect(value_noise(*n, Vec2.{ x, y }) == signed_float(hash(cell, probe.seed)), tprint("seed %, cell %", probe.seed, cell));
} @test @property(200) @generate(any_probe)

// ---- Tiling ----

tiled_noise_repeats_along_every_axis :: (probe: Probe) {
    n := make_noise(probe.seed);
    p := probe.p;
    q := probe.period;

    p2 := Vec2.{ p.x, p.y };
    p3 := Vec3.{ p.x, p.y, p.z };
    k := cast(float32) 2;

    shift2 := Vec2.{ cast(float32) q.x, cast(float32) q.y } * k;
    shift3 := Vec3.{ cast(float32) q.x, cast(float32) q.y, cast(float32) q.z } * k;
    shift4 := Vec4.{ cast(float32) q.x, cast(float32) q.y, cast(float32) q.z, cast(float32) q.w } * k;

    expect(abs(gradient_noise_tiled(*n, p.x, q.x) - gradient_noise_tiled(*n, p.x + cast(float32) q.x * k, q.x)) < 1.0e-3, "gradient 1D");
    expect(abs(gradient_noise_tiled(*n, p2, IVec2.{ q.x, q.y }) - gradient_noise_tiled(*n, p2 + shift2, IVec2.{ q.x, q.y })) < 1.0e-3, "gradient 2D");
    expect(abs(gradient_noise_tiled(*n, p3, IVec3.{ q.x, q.y, q.z }) - gradient_noise_tiled(*n, p3 + shift3, IVec3.{ q.x, q.y, q.z })) < 1.0e-3, "gradient 3D");
    expect(abs(gradient_noise_tiled(*n, p, q) - gradient_noise_tiled(*n, p + shift4, q)) < 1.0e-3, "gradient 4D");

    expect(abs(value_noise_tiled(*n, p.x, q.x) - value_noise_tiled(*n, p.x + cast(float32) q.x * k, q.x)) < 1.0e-3, "value 1D");
    expect(abs(value_noise_tiled(*n, p2, IVec2.{ q.x, q.y }) - value_noise_tiled(*n, p2 + shift2, IVec2.{ q.x, q.y })) < 1.0e-3, "value 2D");
    expect(abs(value_noise_tiled(*n, p3, IVec3.{ q.x, q.y, q.z }) - value_noise_tiled(*n, p3 + shift3, IVec3.{ q.x, q.y, q.z })) < 1.0e-3, "value 3D");
    expect(abs(value_noise_tiled(*n, p, q) - value_noise_tiled(*n, p + shift4, q)) < 1.0e-3, "value 4D");

    a := cellular_tiled(*n, p2, IVec2.{ q.x, q.y });
    b := cellular_tiled(*n, p2 + shift2, IVec2.{ q.x, q.y });

    expect(abs(a.f1 - b.f1) < 1.0e-3 && abs(a.f2 - b.f2) < 1.0e-3, "cellular 2D");

    c := cellular_tiled(*n, p3, IVec3.{ q.x, q.y, q.z });
    d := cellular_tiled(*n, p3 + shift3, IVec3.{ q.x, q.y, q.z });

    expect(abs(c.f1 - d.f1) < 1.0e-3 && abs(c.f2 - d.f2) < 1.0e-3, "cellular 3D");

    period_f := Vec2.{ cast(float32) q.x, cast(float32) q.y };

    period3 := Vec3.{ period_f.x, period_f.y, cast(float32) q.z };
    period4 := Vec4.{ period_f.x, period_f.y, cast(float32) q.z, cast(float32) q.w };

    expect(abs(simplex_noise_tiled(*n, p.x, period_f.x) - simplex_noise_tiled(*n, p.x + period_f.x * k, period_f.x)) < 2.0e-3, "simplex 1D");
    expect(abs(simplex_noise_tiled(*n, p2, period_f) - simplex_noise_tiled(*n, p2 + shift2, period_f)) < 2.0e-3, "simplex 2D");
    expect(abs(simplex_noise_tiled(*n, p3, period3) - simplex_noise_tiled(*n, p3 + shift3, period3)) < 2.0e-3, "simplex 3D");
    expect(abs(simplex_noise_tiled(*n, p, period4) - simplex_noise_tiled(*n, p + shift4, period4)) < 2.0e-3, "simplex 4D");
} @test @property(200) @generate(any_probe)

tiled_fractals_repeat :: (probe: Probe) {
    n := make_noise(probe.seed);
    p := Vec2.{ probe.p.x, probe.p.y };
    q := IVec2.{ probe.period.x, probe.period.y };
    shift := Vec2.{ cast(float32) q.x, cast(float32) q.y } * 3;
    f := Fractal.{ octaves = 4, lacunarity = 2, gain = 0.5 };

    expect(abs(fbm_tiled(*n, p, q, f) - fbm_tiled(*n, p + shift, q, f)) < 2.0e-3, "fbm gradient");
    expect(abs(fbm_tiled(*n, p, q, f, .VALUE) - fbm_tiled(*n, p + shift, q, f, .VALUE)) < 2.0e-3, "fbm value");
    expect(abs(fbm_tiled(*n, p, q, f, .SIMPLEX) - fbm_tiled(*n, p + shift, q, f, .SIMPLEX)) < 5.0e-3, "fbm simplex");
    expect(abs(ridged_tiled(*n, p, q, f) - ridged_tiled(*n, p + shift, q, f)) < 4.0e-3, "ridged");
    expect(abs(turbulence_tiled(*n, p, q, f) - turbulence_tiled(*n, p + shift, q, f)) < 2.0e-3, "turbulence");
} @test @property(100) @generate(any_probe)

// ---- Continuity ----

// A step of 0.01 along each axis changes the value by at most `slope` times the step.
continuous_to :: (a: float32, b: float32, step: float32, slope: float32) -> bool {
    return abs(a - b) <= slope * step + 1.0e-5;
}

noise_is_continuous :: (probe: Probe) {
    n := make_noise(probe.seed);
    p := probe.p;
    step: float32 = 0.01;
    d := Vec4.{ step, step, step, step };
    q := p + d;

    expect(continuous_to(gradient_noise(*n, p.x), gradient_noise(*n, q.x), step, 4), "gradient 1D");
    expect(continuous_to(gradient_noise(*n, Vec2.{ p.x, p.y }), gradient_noise(*n, Vec2.{ q.x, q.y }), 2 * step, 4), "gradient 2D");
    expect(continuous_to(gradient_noise(*n, Vec3.{ p.x, p.y, p.z }), gradient_noise(*n, Vec3.{ q.x, q.y, q.z }), 3 * step, 4), "gradient 3D");
    expect(continuous_to(gradient_noise(*n, p), gradient_noise(*n, q), 4 * step, 4), "gradient 4D");

    expect(continuous_to(simplex_noise(*n, p.x), simplex_noise(*n, q.x), step, 8), "simplex 1D");
    expect(continuous_to(simplex_noise(*n, Vec2.{ p.x, p.y }), simplex_noise(*n, Vec2.{ q.x, q.y }), 2 * step, 8), "simplex 2D");

    for orientation: ORIENTATIONS_2D expect(continuous_to(simplex_noise(*n, Vec2.{ p.x, p.y }, orientation), simplex_noise(*n, Vec2.{ q.x, q.y }, orientation), 2 * step, 8), tprint("simplex 2D %", orientation));
    for orientation: ORIENTATIONS_3D expect(continuous_to(simplex_noise(*n, Vec3.{ p.x, p.y, p.z }, orientation), simplex_noise(*n, Vec3.{ q.x, q.y, q.z }, orientation), 3 * step, 8), tprint("simplex 3D %", orientation));
    for orientation: ORIENTATIONS_4D expect(continuous_to(simplex_noise(*n, p, orientation), simplex_noise(*n, q, orientation), 4 * step, 8), tprint("simplex 4D %", orientation));

    period := Vec4.{ 5, 6, 7, 8 };

    expect(continuous_to(simplex_noise_tiled(*n, Vec3.{ p.x, p.y, p.z }, Vec3.{ 5, 6, 7 }), simplex_noise_tiled(*n, Vec3.{ q.x, q.y, q.z }, Vec3.{ 5, 6, 7 }), 3 * step, 30), "tiled simplex 3D");
    expect(continuous_to(simplex_noise_tiled(*n, p, period), simplex_noise_tiled(*n, q, period), 4 * step, 30), "tiled simplex 4D");
    expect(continuous_to(simplex_noise(*n, Vec3.{ p.x, p.y, p.z }), simplex_noise(*n, Vec3.{ q.x, q.y, q.z }), 3 * step, 8), "simplex 3D");
    expect(continuous_to(simplex_noise(*n, p), simplex_noise(*n, q), 4 * step, 8), "simplex 4D");

    expect(continuous_to(value_noise(*n, Vec2.{ p.x, p.y }), value_noise(*n, Vec2.{ q.x, q.y }), 2 * step, 8), "value 2D");
    expect(continuous_to(value_noise(*n, Vec3.{ p.x, p.y, p.z }), value_noise(*n, Vec3.{ q.x, q.y, q.z }), 3 * step, 8), "value 3D");
    expect(continuous_to(value_noise(*n, p), value_noise(*n, q), 4 * step, 8), "value 4D");

    expect(continuous_to(fbm(*n, Vec2.{ p.x, p.y }), fbm(*n, Vec2.{ q.x, q.y }), 2 * step, 8), "fbm");
} @test @property(300) @generate(any_probe)

// The distance to the nearest point cannot change faster than the sample moves.
cellular_distances_are_one_lipschitz :: (probe: Probe) {
    n := make_noise(probe.seed);
    p := Vec3.{ probe.p.x, probe.p.y, probe.p.z };
    step: float32 = 0.01;
    q := p + Vec3.{ step, step, step };
    moved := step * 1.7320508; // the length of the step

    a := cellular(*n, p);
    b := cellular(*n, q);

    expect(abs(a.f1 - b.f1) <= moved + 1.0e-5, tprint("f1 % vs %", a.f1, b.f1));

    a2 := cellular(*n, Vec2.{ p.x, p.y });
    b2 := cellular(*n, Vec2.{ q.x, q.y });

    expect(abs(a2.f1 - b2.f1) <= step * SQRT2 + 1.0e-5, tprint("2D f1 % vs %", a2.f1, b2.f1));
} @test @property(300) @generate(any_probe)

// ---- Cellular noise ----

cellular_distances_are_ordered_and_bounded :: (probe: Probe) {
    n := make_noise(probe.seed);
    p2 := Vec2.{ probe.p.x, probe.p.y };
    p3 := Vec3.{ probe.p.x, probe.p.y, probe.p.z };

    // The documented bounds with jitter 1: f1 and f2 for each kind, in the order of Cell_Distance.
    bounds2 := float32.[cast(float32) (SQRT2 + 0.0001), 1.8029, 2.0001, 3.2501, 2.0001, 2.5001, 1.0001, 1.5001];
    bounds3 := float32.[1.7321, 2.0616, 3.0001, 4.2501, 3.0001, 3.5001, 1.0001, 1.5001];
    bounds4 := float32.[2.0001, 2.2914, 4.0001, 5.2502, 4.0001, 4.5001, 1.0001, 1.5001];

    for kind: 0..3 {
        distance := cast(Cell_Distance) kind;
        a := cellular(*n, p2, distance);
        b := cellular(*n, p3, distance);
        c := cellular(*n, probe.p, distance);

        expect(a.f1 >= 0 && a.f1 <= a.f2 && a.f1 <= bounds2[kind * 2] && a.f2 <= bounds2[kind * 2 + 1], tprint("2D % % %", distance, a.f1, a.f2));
        expect(b.f1 >= 0 && b.f1 <= b.f2 && b.f1 <= bounds3[kind * 2] && b.f2 <= bounds3[kind * 2 + 1], tprint("3D % % %", distance, b.f1, b.f2));
        expect(c.f1 >= 0 && c.f1 <= c.f2 && c.f1 <= bounds4[kind * 2] && c.f2 <= bounds4[kind * 2 + 1], tprint("4D % % %", distance, c.f1, c.f2));
    }
} @test @property(300) @generate(any_probe)

cellular_noise_without_jitter_is_a_regular_grid :: (probe: Probe) {
    n := make_noise(probe.seed);
    p := Vec2.{ probe.p.x, probe.p.y };
    c := cellular(*n, p, .EUCLIDEAN, 0);

    cell := IVec3.{ cast(s32) Math.floor(p.x), cast(s32) Math.floor(p.y), 0 };
    dx := p.x - Math.floor(p.x) - 0.5;
    dy := p.y - Math.floor(p.y) - 0.5;

    expect(abs(c.f1 - Math.sqrt(dx * dx + dy * dy)) < 1.0e-5, tprint("f1 % at %", c.f1, p));
    expect(c.id == hash(cell, probe.seed), tprint("id % for cell %", c.id, cell));
} @test @property(200) @generate(any_probe)

// ---- Cellular noise is exact ----

// The Murmur3 finalizer the module's feature points are made with, written out again.
mix :: (h: u32) -> u32 {
    x := h;
    x ^= x >> 16;
    x *= 0x85ebca6b;
    x ^= x >> 13;
    x *= 0xc2b2ae35;
    x ^= x >> 16;

    return x;
}

// The two nearest feature points among every cell within `reach` of the sample's own, with no early
// exit and no pruning: the definition `cellular` must agree with.
brute_cellular :: (seed: u32, at: [4] float32, lanes: s64, kind: Cell_Distance, jitter: float32, reach: s32) -> float32, float32 {
    SALTS :: u32.[0, 0x632be5ab, 0x2545f491, 0x7f4a7c15];

    cell: [4] s32;
    fraction: [4] float32;

    for 0..lanes - 1 {
        floored := Math.floor(at[it]);
        cell[it] = cast(s32) floored;
        fraction[it] = at[it] - floored;
    }

    width := 2 * reach + 1;
    count := 1;

    for 1..lanes count *= width;

    best1 := 1.0e30;
    best2 := 1.0e30;

    for index: 0..count - 1 {
        rest := index;
        offset: [4] s32;

        for axis: 0..lanes - 1 {
            offset[axis] = cast(s32) (rest % width) - reach;
            rest /= width;
        }

        id: u32;

        if lanes == 4 {
            id = hash(IVec4.{ cell[0] + offset[0], cell[1] + offset[1], cell[2] + offset[2], cell[3] + offset[3] }, seed);
        } else {
            id = hash(IVec3.{ cell[0] + offset[0], cell[1] + offset[1], cell[2] + offset[2] }, seed);
        }

        d: float32 = 0;

        for axis: 0..lanes - 1 {
            random := ifx axis == 0 then unit_float(id) else unit_float(mix(id + SALTS[axis]));
            delta := Math.abs(cast(float32) offset[axis] + 0.5 + (random - 0.5) * jitter - fraction[axis]);

            if kind == .MANHATTAN {
                d += delta;
            } else if kind == .CHEBYSHEV {
                d = max(d, delta);
            } else {
                d += delta * delta;
            }
        }

        if d < best1 {
            best2 = best1;
            best1 = d;
        } else if d < best2 {
            best2 = d;
        }
    }

    if kind == .EUCLIDEAN return Math.sqrt(best1), Math.sqrt(best2);

    return best1, best2;
}

// The cells that can hold one of the two nearest points: a cell `m` cells away along some axis has
// nothing nearer than `m - 1`, and f2 is at most 1.81, 2.07 and 2.30 (Euclidean, 2D to 4D), 2.5, 3.5
// and 4.5 (Manhattan) and 1.5 (Chebyshev). One ring more than that is searched here, except in 4D.
brute_reach :: (kind: Cell_Distance, lanes: s64) -> s32 {
    exact: s32 = 2;

    if kind == .MANHATTAN {
        exact = cast(s32) lanes + 1;
    } else if kind != .CHEBYSHEV && lanes > 2 {
        exact = 3;
    }

    return ifx lanes == 4 then exact else exact + 1;
}

// f1 and f2 agree with a search over a far wider block of cells, for every distance and jitter,
// including the high jitters where a 3 by 3 search is wrong.
cellular_agrees_with_a_brute_force_search :: (probe: Probe) {
    n := make_noise(probe.seed);
    at := float32.[probe.p.x, probe.p.y, probe.p.z, probe.p.w];

    // Jitter 1 half of the time, which is where the search is widest; otherwise anything from 0 to 1.
    fraction := abs(probe.p.w) - Math.floor(abs(probe.p.w));
    jitter := ifx probe.seed & 1 == 0 then cast(float32) 1 else fraction;

    for kind: 0..3 {
        distance := cast(Cell_Distance) kind;

        for lanes: 2..4 {
            got: Cellular;

            if lanes == 2 {
                got = cellular(*n, Vec2.{ at[0], at[1] }, distance, jitter);
            } else if lanes == 3 {
                got = cellular(*n, Vec3.{ at[0], at[1], at[2] }, distance, jitter);
            } else {
                got = cellular(*n, Vec4.{ at[0], at[1], at[2], at[3] }, distance, jitter);
            }

            f1, f2 := brute_cellular(probe.seed, at, lanes, distance, jitter, brute_reach(distance, lanes));

            expect(abs(got.f1 - f1) <= 2.0e-5 && abs(got.f2 - f2) <= 2.0e-5, tprint("seed %, %D %, jitter %, at %: f1 % vs %, f2 % vs %", probe.seed, lanes, distance, jitter, probe.p, got.f1, f1, got.f2, f2));
        }
    }
} @test @property(80) @generate(any_probe)

// A 3 by 3 block of cells is not enough: now and then the second nearest point lies further out
// (about 1 sample in 1000 near the corners of a cell). This keeps the test above honest, since it
// would pass on a 3 by 3 search if no sample needed more.
cellular_second_nearest_point_can_lie_beyond_the_next_cells :: () {
    n := make_noise(8);
    rng := rng_seeded(3);
    edges := float32.[0, 0.03, 0.97, 0.999];
    beyond := 0;

    for 1..20000 {
        at := float32.[
            Math.floor(uniform(*rng, -50, 50)) + edges[rng_range(*rng, 0, 3)],
            Math.floor(uniform(*rng, -50, 50)) + edges[rng_range(*rng, 0, 3)],
            0, 0,
        ];
        _, block_f2 := brute_cellular(8, at, 2, .EUCLIDEAN, 1, 1);
        c := cellular(*n, Vec2.{ at[0], at[1] });

        expect(block_f2 >= c.f2 - 1.0e-5, tprint("block f2 % below exact %", block_f2, c.f2));
        if block_f2 > c.f2 + 1.0e-5 beyond += 1;
    }

    expect(beyond > 0, "no sample needed cells beyond the next ones");
} @test

// Improved noise is not clamped: in 3D and 4D a few points pass 1 by a little. The classic values
// stay as they are, and this holds them to the documented bound.
gradient_noise_passes_one_slightly_in_three_and_four_dimensions :: () {
    n := make_noise(0);
    peak := gradient_noise(*n, Vec3.{ 28.48199, 3.569186, 22.477966 });

    expect(abs(peak + 1.011098) < 1.0e-5, tprint("%", peak));

    rng := rng_seeded(11);

    for 1..20000 {
        p := Vec4.{ uniform(*rng, -50, 50), uniform(*rng, -50, 50), uniform(*rng, -50, 50), uniform(*rng, -50, 50) };
        a := gradient_noise(*n, Vec3.{ p.x, p.y, p.z });
        b := gradient_noise(*n, p);

        expect(abs(a) <= 1.04 && abs(b) <= 1.04, tprint("% % at %", a, b, p));
    }
} @test
