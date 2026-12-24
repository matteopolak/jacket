// Conformance cases for Extensions/Ease, translated from web-platform-tests css/css-easing
// (BSD 3-Clause, W3C contributors; LICENSE-web-platform-tests here): step-timing-functions-output.html and
// cubic-bezier-timing-functions-output.html. Each page animates `left` from 0px to 100px with a
// keyframe easing inside an effect easing and reads the position at fixed times; the effect easing
// here is a cubic-bezier that leaves 0..1, so steps() and cubic-bezier() are also checked outside 0..1.
// The pages' reference cubic-bezier (testcommon.js, binary subdivision on x) is translated below.
#import "Basic";
#import "Math";
#import "Extensions/Testing";
#import "Extensions/Ease";

Step_Case :: struct {
    n: int;
    jump: Step_Jump;
    x1: float32;
    y1: float32;
    x2: float32;
    y2: float32;
    ms: int;
    left: float32; // pixels, for a 0px to 100px animation
}

// The animation lasts 1000ms, so the effect easing's input is ms / 1000, and the step function is
// applied to the effect easing's output. 100px is a progress of 1.
STEP_CASES :: Step_Case.[
    // step-start easing with input progress greater than 1
    .{ 1, .START, 0.0, 1.5, 1.0, 1.5, 0, 100 },
    .{ 1, .START, 0.0, 1.5, 1.0, 1.5, 230, 100 },
    .{ 1, .START, 0.0, 1.5, 1.0, 1.5, 250, 200 },
    .{ 1, .START, 0.0, 1.5, 1.0, 1.5, 1000, 100 },
    // step-start easing with input progress greater than 2
    .{ 1, .START, 0.0, 3.0, 1.0, 3.0, 0, 100 },
    .{ 1, .START, 0.0, 3.0, 1.0, 3.0, 114, 200 },
    .{ 1, .START, 0.0, 3.0, 1.0, 3.0, 500, 300 },
    .{ 1, .START, 0.0, 3.0, 1.0, 3.0, 900, 200 },
    // step-start easing with input progress less than 0
    .{ 1, .START, 0.0, -0.5, 1.0, -0.5, 0, 100 },
    .{ 1, .START, 0.0, -0.5, 1.0, -0.5, 750, 0 },
    .{ 1, .START, 0.0, -0.5, 1.0, -0.5, 800, 100 },
    .{ 1, .START, 0.0, -0.5, 1.0, -0.5, 1000, 100 },
    // step-start easing with input progress less than -1
    .{ 1, .START, 0.0, -2.0, 1.0, -2.0, 0, 100 },
    .{ 1, .START, 0.0, -2.0, 1.0, -2.0, 100, 0 },
    .{ 1, .START, 0.0, -2.0, 1.0, -2.0, 500, -100 },
    .{ 1, .START, 0.0, -2.0, 1.0, -2.0, 1000, 100 },
    // step-end easing with input progress greater than 1
    .{ 1, .END, 0.0, 1.5, 1.0, 1.5, 0, 0 },
    .{ 1, .END, 0.0, 1.5, 1.0, 1.5, 230, 0 },
    .{ 1, .END, 0.0, 1.5, 1.0, 1.5, 250, 100 },
    .{ 1, .END, 0.0, 1.5, 1.0, 1.5, 1000, 100 },
    // step-end easing with input progress greater than 2
    .{ 1, .END, 0.0, 3.0, 1.0, 3.0, 0, 0 },
    .{ 1, .END, 0.0, 3.0, 1.0, 3.0, 114, 100 },
    .{ 1, .END, 0.0, 3.0, 1.0, 3.0, 500, 200 },
    .{ 1, .END, 0.0, 3.0, 1.0, 3.0, 900, 100 },
    // step-end easing with input progress less than 0
    .{ 1, .END, 0.0, -0.5, 1.0, -0.5, 0, 0 },
    .{ 1, .END, 0.0, -0.5, 1.0, -0.5, 750, -100 },
    .{ 1, .END, 0.0, -0.5, 1.0, -0.5, 800, 0 },
    .{ 1, .END, 0.0, -0.5, 1.0, -0.5, 1000, 100 },
    // steps(1, jump-both) easing with input progress greater than 1
    .{ 1, .BOTH, 0.0, 1.5, 1.0, 1.5, 0, 50 },
    .{ 1, .BOTH, 0.0, 1.5, 1.0, 1.5, 230, 50 },
    .{ 1, .BOTH, 0.0, 1.5, 1.0, 1.5, 250, 100 },
    .{ 1, .BOTH, 0.0, 1.5, 1.0, 1.5, 1000, 100 },
    // steps(1, jump-both) easing with input progress greater than 2
    .{ 1, .BOTH, 0.0, 3.0, 1.0, 3.0, 0, 50 },
    .{ 1, .BOTH, 0.0, 3.0, 1.0, 3.0, 114, 100 },
    .{ 1, .BOTH, 0.0, 3.0, 1.0, 3.0, 500, 150 },
    .{ 1, .BOTH, 0.0, 3.0, 1.0, 3.0, 900, 100 },
    // steps(1, jump-both) easing with input progress less than 0
    .{ 1, .BOTH, 0.0, -0.5, 1.0, -0.5, 0, 50 },
    .{ 1, .BOTH, 0.0, -0.5, 1.0, -0.5, 750, 0 },
    .{ 1, .BOTH, 0.0, -0.5, 1.0, -0.5, 800, 50 },
    .{ 1, .BOTH, 0.0, -0.5, 1.0, -0.5, 1000, 100 },
    // steps(2, jump-none) easing with input progress greater than 1
    .{ 2, .NONE, 0.0, 1.5, 1.0, 1.5, 0, 0 },
    .{ 2, .NONE, 0.0, 1.5, 1.0, 1.5, 45, 100 },
    .{ 2, .NONE, 0.0, 1.5, 1.0, 1.5, 230, 100 },
    .{ 2, .NONE, 0.0, 1.5, 1.0, 1.5, 250, 200 },
    .{ 2, .NONE, 0.0, 1.5, 1.0, 1.5, 1000, 100 },
    // steps(2, jump-none) easing with input progress greater than 2
    .{ 2, .NONE, 0.0, 3.0, 1.0, 3.0, 0, 0 },
    .{ 2, .NONE, 0.0, 3.0, 1.0, 3.0, 114, 300 },
    .{ 2, .NONE, 0.0, 3.0, 1.0, 3.0, 500, 400 },
    .{ 2, .NONE, 0.0, 3.0, 1.0, 3.0, 900, 300 },
    // steps(2, jump-none) easing with input progress less than 0
    .{ 2, .NONE, 0.0, -0.5, 1.0, -0.5, 0, 0 },
    .{ 2, .NONE, 0.0, -0.5, 1.0, -0.5, 750, -100 },
    .{ 2, .NONE, 0.0, -0.5, 1.0, -0.5, 800, 0 },
    .{ 2, .NONE, 0.0, -0.5, 1.0, -0.5, 1000, 100 },
];

step_functions_match_the_output_tests :: () {
    for STEP_CASES {
        progress := cubic_bezier(it.x1, it.y1, it.x2, it.y2, cast(float32) it.ms / 1000);
        got := steps(it.n, progress, it.jump) * 100;
        expect(abs(cast(float64) got - it.left) < 0.02, tprint("steps(%, %) under cubic-bezier(%, %, %, %) at %ms: got %px, want %px", it.n, it.jump, it.x1, it.y1, it.x2, it.y2, it.ms, got, it.left));
    }
} @test

// testcommon.js: the reference cubic-bezier. Binary subdivision on x with 30 steps.
reference_bezier :: (x1: float64, y1: float64, x2: float64, y2: float64, x: float64) -> float64 {
    if x == 0 return 0;
    if x == 1 return 1;

    low := 0.0;
    high := 1.0;

    for 0..29 {
        guess := (low + high) / 2;
        u := 1 - guess;
        guess_x := 3 * u * u * guess * x1 + 3 * u * guess * guess * x2 + guess * guess * guess;

        if x < guess_x high = guess;
        else low = guess;
    }

    s := (low + high) / 2;
    u := 1 - s;

    return 3 * u * u * s * y1 + 3 * u * s * s * y2 + s * s * s;
}

within_pixels :: (got: float64, want: float64, label: string, loc := #caller_location) {
    // The pages allow 0.02 of a pixel on a 100px range.
    if abs(got - want) * 100 <= 0.02 return;
    expect(false, tprint("%: got %, want %", label, got, want), loc = loc);
}

// "cubic-bezier easing with input progress greater than 1": a keyframe cubic-bezier(0.5, 1, 0.5, 0)
// inside an effect cubic-bezier(0, 1.5, 1, 1.5), whose output exceeds 1 between about 0.234 and 1.
// The page extends the keyframe curve above 1 with its end tangent, slope 2 here.
bezier_extends_past_one :: () {
    for ms: int.[0, 230, 240, 700, 990, 1000] {
        t := cast(float32) ms / 1000;
        effect := cubic_bezier(0, 1.5, 1, 1.5, t);
        got := cubic_bezier(0.5, 1, 0.5, 0, effect);

        effect_ref := reference_bezier(0, 1.5, 1, 1.5, t);
        want: float64;

        if effect_ref > 1 want = 1 + (0.0 - 1.0) / (0.5 - 1.0) * (effect_ref - 1);
        else want = reference_bezier(0.5, 1, 0.5, 0, effect_ref);

        within_pixels(got, want, tprint("at %ms", ms));
    }
} @test

// The same where the end tangent is vertical: cubic-bezier(0, 1.5, 1, 1.5) inside itself stays at 1.
bezier_with_vertical_end_tangent_stays_at_one :: () {
    for ms: int.[0, 230, 240, 700, 990, 1000] {
        t := cast(float32) ms / 1000;
        effect := reference_bezier(0, 1.5, 1, 1.5, t);
        want: float64;

        if effect > 1 want = 1;
        else want = reference_bezier(0, 1.5, 1, 1.5, effect);

        within_pixels(cubic_bezier(0, 1.5, 1, 1.5, cubic_bezier(0, 1.5, 1, 1.5, t)), want, tprint("at %ms", ms));
    }
} @test

// "cubic-bezier easing with input progress less than 0": the effect cubic-bezier(0, -0.5, 1, -0.5) is
// negative for the first 0.766 of the time, and the keyframe curve continues below 0 with slope 1 / 0.5.
bezier_extends_below_zero :: () {
    for ms: int.[0, 10, 300, 750, 770, 1000] {
        t := cast(float32) ms / 1000;
        effect := cubic_bezier(0, -0.5, 1, -0.5, t);
        got := cubic_bezier(0.5, 1, 0.5, 0, effect);

        effect_ref := reference_bezier(0, -0.5, 1, -0.5, t);
        want: float64;

        if effect_ref < 0 want = (1 / 0.5) * effect_ref;
        else want = reference_bezier(0.5, 1, 0.5, 0, effect_ref);

        within_pixels(got, want, tprint("at %ms", ms));
    }
} @test

// The same where the start tangent is vertical: cubic-bezier(0, -0.5, 1, -0.5) inside itself stays at 0.
bezier_with_vertical_start_tangent_stays_at_zero :: () {
    for ms: int.[0, 10, 300, 750, 770, 1000] {
        t := cast(float32) ms / 1000;
        effect := reference_bezier(0, -0.5, 1, -0.5, t);
        want: float64;

        if effect < 0 want = 0;
        else want = reference_bezier(0, -0.5, 1, -0.5, effect);

        within_pixels(cubic_bezier(0, -0.5, 1, -0.5, cubic_bezier(0, -0.5, 1, -0.5, t)), want, tprint("at %ms", ms));
    }
} @test
