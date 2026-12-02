// Property tests on generated inputs: every curve starts at 0 and ends at 1, the monotone ones never
// go backwards, the in_out forms are point symmetric and the out forms mirror the in forms, bezier and
// steps keep their shape, and damp, springs and remapping do not depend on how time is split.
#import "Basic";
#import "Math";
#import "Extensions/Testing";
#import "Extensions/Ease";

Curve :: struct {
    name: string;
    curve: Easing;
    monotone: bool;
}

// A 16-bit value as a position in 0..1, so generated integers cover the range evenly.
unit :: (n: u16) -> float32 {
    return cast(float32) n / 65535;
}

// Maps a 16-bit value to `low..high`.
spread :: (n: u16, low: float32, high: float32) -> float32 {
    return low + (high - low) * unit(n);
}

CURVES :: Curve.[
    .{ "linear", linear, true },
    .{ "in_quad", in_quad, true },
    .{ "out_quad", out_quad, true },
    .{ "in_out_quad", in_out_quad, true },
    .{ "in_cubic", in_cubic, true },
    .{ "out_cubic", out_cubic, true },
    .{ "in_out_cubic", in_out_cubic, true },
    .{ "in_quart", in_quart, true },
    .{ "out_quart", out_quart, true },
    .{ "in_out_quart", in_out_quart, true },
    .{ "in_quint", in_quint, true },
    .{ "out_quint", out_quint, true },
    .{ "in_out_quint", in_out_quint, true },
    .{ "in_sine", in_sine, true },
    .{ "out_sine", out_sine, true },
    .{ "in_out_sine", in_out_sine, true },
    .{ "in_expo", in_expo, true },
    .{ "out_expo", out_expo, true },
    .{ "in_out_expo", in_out_expo, true },
    .{ "in_circ", in_circ, true },
    .{ "out_circ", out_circ, true },
    .{ "in_out_circ", in_out_circ, true },
    .{ "in_back", in_back, false },
    .{ "out_back", out_back, false },
    .{ "in_out_back", in_out_back, false },
    .{ "in_elastic", in_elastic, false },
    .{ "out_elastic", out_elastic, false },
    .{ "in_out_elastic", in_out_elastic, false },
    .{ "in_bounce", in_bounce, false },
    .{ "out_bounce", out_bounce, false },
    .{ "in_out_bounce", in_out_bounce, false },
    .{ "smoothstep", smoothstep, true },
    .{ "smootherstep", smootherstep, true },
    .{ "css_ease", css_ease, true },
    .{ "css_ease_in", css_ease_in, true },
    .{ "css_ease_out", css_ease_out, true },
    .{ "css_ease_in_out", css_ease_in_out, true },
];

IN_OUT_CURVES :: Curve.[
    .{ "in_out_quad", in_out_quad, true },
    .{ "in_out_cubic", in_out_cubic, true },
    .{ "in_out_quart", in_out_quart, true },
    .{ "in_out_quint", in_out_quint, true },
    .{ "in_out_sine", in_out_sine, true },
    .{ "in_out_expo", in_out_expo, true },
    .{ "in_out_circ", in_out_circ, true },
    .{ "in_out_back", in_out_back, false },
    .{ "in_out_elastic", in_out_elastic, false },
    .{ "in_out_bounce", in_out_bounce, false },
    .{ "smoothstep", smoothstep, true },
    .{ "smootherstep", smootherstep, true },
    .{ "css_ease_in_out", css_ease_in_out, true },
];

Pair :: struct {
    name: string;
    in_curve: Easing;
    out_curve: Easing;
}

IN_OUT_PAIRS :: Pair.[
    .{ "quad", in_quad, out_quad },
    .{ "cubic", in_cubic, out_cubic },
    .{ "quart", in_quart, out_quart },
    .{ "quint", in_quint, out_quint },
    .{ "sine", in_sine, out_sine },
    .{ "expo", in_expo, out_expo },
    .{ "circ", in_circ, out_circ },
    .{ "back", in_back, out_back },
    .{ "elastic", in_elastic, out_elastic },
    .{ "bounce", in_bounce, out_bounce },
];

every_curve_starts_at_zero_and_ends_at_one :: () {
    for CURVES {
        expect(abs(cast(float64) it.curve(0)) < 0.000001, tprint("% at 0 is %", it.name, it.curve(0)));
        expect(abs(cast(float64) it.curve(1) - 1) < 0.000001, tprint("% at 1 is %", it.name, it.curve(1)));
    }
} @test

monotone_curves_never_go_backwards :: (a: u16, b: u16) {
    low := unit(min(a, b));
    high := unit(max(a, b));

    for CURVES {
        if !it.monotone continue;
        expect(it.curve(low) <= it.curve(high) + 0.000002, tprint("% at % and %: % then %", it.name, low, high, it.curve(low), it.curve(high)));
    }
} @test @property

in_out_curves_are_point_symmetric :: (n: u16) {
    t := unit(n);

    for IN_OUT_CURVES {
        sum := it.curve(t) + it.curve(1 - t);
        expect(abs(cast(float64) sum - 1) < 0.00002, tprint("% at %: f(t) + f(1 - t) is %", it.name, t, sum));
    }
} @test @property

out_curves_mirror_in_curves :: (n: u16) {
    t := unit(n);

    for IN_OUT_PAIRS {
        mirrored := 1 - it.in_curve(1 - t);
        expect(abs(cast(float64) it.out_curve(t) - mirrored) < 0.00002, tprint("% at %: out is %, 1 - in(1 - t) is %", it.name, t, it.out_curve(t), mirrored));
    }
} @test @property

bezier_with_control_points_on_the_diagonal_is_linear :: (n: u16, spread_a: u16, spread_b: u16) {
    t := unit(n);
    p1 := unit(spread_a);
    p2 := unit(spread_b);

    // Control points (p, p) lie on y = x, which makes the whole curve y = x.
    got := cubic_bezier(p1, p1, p2, p2, t);

    expect(abs(cast(float64) got - t) < 0.00002, tprint("cubic-bezier(%, %, %, %) at %: %", p1, p1, p2, p2, t, got));
} @test @property

bezier_with_ordered_control_points_is_monotone :: (a: u16, b: u16, c: u16, d: u16, e: u16, f: u16) {
    // y1 <= y2 inside 0..1 keeps the curve rising; sort the two so any generated pair is valid.
    x1 := unit(a);
    x2 := unit(b);
    y1 := min(unit(c), unit(d));
    y2 := max(unit(c), unit(d));
    low := unit(min(e, f));
    high := unit(max(e, f));

    expect(cubic_bezier(x1, y1, x2, y2, low) <= cubic_bezier(x1, y1, x2, y2, high) + 0.00002, tprint("cubic-bezier(%, %, %, %) at % and %", x1, y1, x2, y2, low, high));
} @test @property

bezier_stays_inside_its_control_hull :: (a: u16, b: u16, c: u16, d: u16, e: u16) {
    x1 := unit(a);
    x2 := unit(b);
    y1 := unit(c);
    y2 := unit(d);
    t := unit(e);

    // A bezier lies in the convex hull of its control points, so with y in 0..1 the result is too.
    got := cubic_bezier(x1, y1, x2, y2, t);

    expect(got >= -0.00002 && got <= 1.00002, tprint("cubic-bezier(%, %, %, %) at %: %", x1, y1, x2, y2, t, got));
} @test @property

steps_only_produces_its_levels_and_never_goes_backwards :: (a: u16, b: u16, count: u8, mode: u8) {
    n := cast(int) (count % 12) + 2;
    jump := cast(Step_Jump) (mode % 4);
    low := unit(min(a, b));
    high := unit(max(a, b));

    jumps := n;

    if jump == .NONE jumps = n - 1;
    else if jump == .BOTH jumps = n + 1;

    value_low := steps(n, low, jump);
    value_high := steps(n, high, jump);

    expect(value_low <= value_high, tprint("steps(%, %) at % and %: % then %", n, jump, low, high, value_low, value_high));
    expect(value_low >= 0 && value_high <= 1, tprint("steps(%, %) leaves 0..1: % %", n, jump, value_low, value_high));

    // Every output is a whole number of levels.
    scaled := cast(float64) value_high * jumps;

    expect(abs(scaled - floor(scaled + 0.5)) < 0.0001, tprint("steps(%, %) at %: % is not a level", n, jump, high, value_high));
} @test @property

damp_does_not_depend_on_how_time_is_split :: (start: u16, goal: u16, rate: u16, dt: u16, parts: u8) {
    from := spread(start, -100, 100);
    to := spread(goal, -100, 100);
    k := spread(rate, 0.1, 30);
    total := spread(dt, 0.001, 1);
    count := cast(int) (parts % 8) + 1;

    once := damp(from, to, k, total);

    split := from;

    for 1..count split = damp(split, to, k, total / count);

    expect(abs(cast(float64) once - split) < 0.001, tprint("damp from % to % rate % over %: whole %, in % parts %", from, to, k, total, once, count, split));
} @test @property

damp_moves_toward_the_target_without_overshooting :: (start: u16, goal: u16, rate: u16, dt: u16) {
    from := spread(start, -100, 100);
    to := spread(goal, -100, 100);
    got := damp(from, to, spread(rate, 0.1, 30), spread(dt, 0, 1));

    low := min(from, to) - 0.0001;
    high := max(from, to) + 0.0001;

    expect(got >= low && got <= high, tprint("damp from % to % gave %", from, to, got));
} @test @property

spring_does_not_depend_on_how_time_is_split :: (start: u16, speed: u16, goal: u16, frequency: u16, dt: u16, parts: u8) {
    count := cast(int) (parts % 8) + 1;
    total := spread(dt, 0.001, 0.5);
    target := spread(goal, -20, 20);

    whole := make_spring(spread(start, -20, 20), spread(frequency, 1, 30));
    whole.velocity = spread(speed, -30, 30);
    split := whole;

    update(*whole, target, total);
    for 1..count update(*split, target, total / count);

    expect(abs(cast(float64) whole.value - split.value) < 0.001, tprint("value over %: whole %, in % parts %", total, whole.value, count, split.value));
    expect(abs(cast(float64) whole.velocity - split.velocity) < 0.01, tprint("velocity over %: whole %, in % parts %", total, whole.velocity, count, split.velocity));
} @test @property

spring_never_overshoots_when_it_starts_at_rest :: (start: u16, goal: u16, frequency: u16, dt: u16) {
    from := spread(start, -20, 20);
    target := spread(goal, -20, 20);

    spring := make_spring(from, spread(frequency, 1, 30));
    value := update(*spring, target, spread(dt, 0, 2));

    low := min(from, target) - 0.001;
    high := max(from, target) + 0.001;

    expect(value >= low && value <= high, tprint("spring from % to % gave %", from, target, value));
} @test @property

inverse_lerp_undoes_interpolate :: (a: u16, b: u16, n: u16) {
    start := spread(a, -50, 50);
    end := spread(b, -50, 50);
    t := spread(n, -1, 2);

    // A tiny range makes the division lose precision, so only compare ranges that are wide enough.
    if abs(cast(float64) end - start) < 1 return;

    value := interpolate(start, end, t);

    expect(abs(cast(float64) inverse_lerp(start, end, value) - t) < 0.0005, tprint("range % to %, t %", start, end, t));
} @test @property

remap_maps_the_ends_of_the_ranges :: (a: u16, b: u16, c: u16, d: u16) {
    from_lo := spread(a, -50, 50);
    from_hi := from_lo + 1 + spread(b, 0, 50);
    to_lo := spread(c, -50, 50);
    to_hi := spread(d, -50, 50);

    expect(abs(cast(float64) remap(from_lo, from_lo, from_hi, to_lo, to_hi) - to_lo) < 0.0001, "start of the range");
    expect(abs(cast(float64) remap(from_hi, from_lo, from_hi, to_lo, to_hi) - to_hi) < 0.0001, "end of the range");

    middle := remap_clamped(from_hi + 100, from_lo, from_hi, to_lo, to_hi);

    expect(abs(cast(float64) middle - to_hi) < 0.0001, "clamped above the range");
} @test @property

tween_stays_between_its_ends_for_monotone_curves :: (a: u16, b: u16, n: u16) {
    start := spread(a, -100, 100);
    end := spread(b, -100, 100);
    t := spread(n, -0.5, 1.5);

    for CURVES {
        if !it.monotone continue;
        got := tween(start, end, t, it.curve);
        expect(got >= min(start, end) - 0.001 && got <= max(start, end) + 0.001, tprint("% from % to % at %: %", it.name, start, end, t, got));
    }
} @test @property
