// Fractal layering and domain warping.
#import "Basic";
#import "Math";
#import "Extensions/Testing";
#import "Extensions/Linear";
#import "Extensions/Noise";

Spot :: struct {
    seed: u32;
    p: Vec3;
}

between :: (rng: *Rng, low: float64, high: float64) -> float32 {
    return cast(float32) (low + (high - low) * rng_unit(rng));
}

any_spot :: (rng: *Rng) -> Spot {
    return .{ cast,no_check(u32) rng_u64(rng), .{ between(rng, -50, 50), between(rng, -50, 50), between(rng, -50, 50) } };
}

KINDS :: Noise_Kind.[.GRADIENT, .SIMPLEX, .VALUE];

a_single_octave_is_the_basic_noise :: (spot: Spot) {
    n := make_noise(spot.seed);
    p := spot.p;
    one := Fractal.{ octaves = 1 };

    expect(fbm(*n, p, one, .GRADIENT) == gradient_noise(*n, p), "gradient");
    expect(fbm(*n, p, one, .SIMPLEX) == simplex_noise(*n, p), "simplex");
    expect(fbm(*n, p, one, .VALUE) == value_noise(*n, p), "value");
    expect(sample_noise(*n, p, .SIMPLEX) == simplex_noise(*n, p), "sample_noise");
} @test @property(100) @generate(any_spot)

fbm_adds_octaves_with_decreasing_weights :: (spot: Spot) {
    n := make_noise(spot.seed);
    p := Vec2.{ spot.p.x, spot.p.y };
    f := Fractal.{ octaves = 3, lacunarity = 2, gain = 0.5 };

    a := gradient_noise(*n, p);
    b := gradient_noise(*n, p * 2);
    c := gradient_noise(*n, p * 4);
    expected := (a + 0.5 * b + 0.25 * c) / 1.75;

    expect(approx_equal(fbm(*n, p, f), expected, 1.0e-6), tprint("fbm % vs %", fbm(*n, p, f), expected));
} @test @property(100) @generate(any_spot)

fractals_stay_in_their_ranges :: (spot: Spot) {
    n := make_noise(spot.seed);
    p := spot.p;

    for kind: KINDS {
        for octaves: 1..8 {
            f := Fractal.{ octaves = cast(s32) octaves, lacunarity = 2.3, gain = 0.6 };

            v := fbm(*n, p, f, kind);
            r := ridged(*n, p, f, kind);
            t := turbulence(*n, p, f, kind);

            expect(v >= -1 && v <= 1, tprint("fbm % with % octaves: %", kind, octaves, v));
            expect(r >= 0 && r <= 1, tprint("ridged % with % octaves: %", kind, octaves, r));
            expect(t >= 0 && t <= 1, tprint("turbulence % with % octaves: %", kind, octaves, t));
        }
    }
} @test @property(60) @generate(any_spot)

fewer_than_one_octave_counts_as_one :: () {
    n := make_noise(1);
    p := Vec2.{ 0.4, 0.7 };

    expect(fbm(*n, p, .{ octaves = 0 }) == fbm(*n, p, .{ octaves = 1 }) && fbm(*n, p, .{ octaves = -3 }) == gradient_noise(*n, p), "octaves below 1");
} @test

more_gain_makes_a_rougher_surface :: () {
    // The mean change between neighbouring samples grows with the weight of the high octaves.
    n := make_noise(12);
    smooth: float64 = 0;
    rough: float64 = 0;

    for i: 0..4999 {
        p := Vec2.{ cast(float32) i * 0.0731, cast(float32) i * 0.0317 };
        q := p + Vec2.{ 0.01, 0 };

        smooth += abs(fbm(*n, q, .{ octaves = 5, gain = 0.3 }) - fbm(*n, p, .{ octaves = 5, gain = 0.3 }));
        rough += abs(fbm(*n, q, .{ octaves = 5, gain = 0.8 }) - fbm(*n, p, .{ octaves = 5, gain = 0.8 }));
    }

    expect(rough > smooth * 1.5, tprint("gain 0.8 changed by %, gain 0.3 by %", rough, smooth));
} @test

ridged_peaks_where_the_noise_crosses_zero :: () {
    n := make_noise(4);
    one := Fractal.{ octaves = 1 };

    // Along a line, ridged is 1 where the noise is 0 and drops as it moves away.
    for i: 0..999 {
        p := Vec2.{ cast(float32) i * 0.0137 + 0.05, 0.31 };
        v := gradient_noise(*n, p);
        r := ridged(*n, p, one);

        expect(approx_equal(r, (1 - abs(v)) * (1 - abs(v)), 1.0e-6), tprint("ridged % for noise %", r, v));
        expect(approx_equal(turbulence(*n, p, one), abs(v), 1.0e-6), "turbulence of one octave");
    }
} @test

warp_moves_each_axis_by_at_most_the_strength :: (spot: Spot) {
    n := make_noise(spot.seed);
    p := spot.p;
    strength: float32 = 3;

    q3 := warp(*n, p, strength);
    q2 := warp(*n, Vec2.{ p.x, p.y }, strength, .{ octaves = 3 }, .SIMPLEX);
    q4 := warp(*n, Vec4.{ p.x, p.y, p.z, 1 }, strength, .{}, .VALUE);

    expect(max_element(abs(q3 - p)) <= strength + 1.0e-5, tprint("3D moved by %", q3 - p));
    expect(max_element(abs(q2 - Vec2.{ p.x, p.y })) <= strength + 1.0e-5, tprint("2D moved by %", q2));
    expect(max_element(abs(q4 - Vec4.{ p.x, p.y, p.z, 1 })) <= strength + 1.0e-5, tprint("4D moved by %", q4));
    expect(warp(*n, p, 0) == p, "no strength, no change");
} @test @property(100) @generate(any_spot)

warp_shifts_the_axes_by_different_amounts :: () {
    n := make_noise(9);
    equal_shifts := 0;

    for i: 0..199 {
        p := Vec3.{ cast(float32) i * 0.31 + 0.1, cast(float32) i * 0.17 + 0.2, 0.4 };
        shift := warp(*n, p, 1) - p;

        if abs(shift.x - shift.y) < 1.0e-4 equal_shifts += 1;
    }

    expect(equal_shifts < 5, tprint("% of 200 samples moved x and y equally", equal_shifts));
} @test

a_warped_height_map_is_still_smooth :: () {
    // Terrain from fbm of warped coordinates: neighbouring samples stay close.
    n := make_noise(3);
    worst: float32 = 0;

    for i: 0..999 {
        p := Vec2.{ cast(float32) i * 0.0517 + 0.3, cast(float32) i * 0.0231 };
        a := fbm(*n, warp(*n, p * 0.2, 1.5) * 0.5, .{ octaves = 5 }, .SIMPLEX);
        b := fbm(*n, warp(*n, (p + Vec2.{ 0.01, 0 }) * 0.2, 1.5) * 0.5, .{ octaves = 5 }, .SIMPLEX);
        worst = max(worst, abs(a - b));
    }

    expect(worst < 0.1, tprint("largest step %", worst));
} @test
