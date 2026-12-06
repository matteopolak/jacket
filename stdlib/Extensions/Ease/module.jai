// Easing curves, tweens, smoothing and springs for animation, UI and game feel.
//
// ```jai
// #import "Extensions/Ease";
//
// // Slide an object from x = 0 to x = 100 over two seconds, easing out.
// slide := make_tween(0.0, 100.0, 2.0, out_cubic);
//
// x := advance(*slide, 1.0); // one second in
// assert(x > 85 && x < 90); // out_cubic is fast at the start: 87.5 after half the time
// x = advance(*slide, 1.5); // past the end: clamped
// assert(x == 100 && finished(slide));
// ```
//
// ## The idea
//
// Animation is a value that changes over time. The simplest way to change a value from `a` to `b`
// is a straight line, `a + (b - a) * t`, where `t` is progress from 0 to 1. Straight lines look
// mechanical: things start and stop instantly. Real objects speed up and slow down.
//
// An *easing curve* reshapes progress. It is a procedure `(t: float32) -> float32` that takes the
// linear progress `t` (0 at the start, 1 at the end) and returns the eased progress. You then
// blend with the eased value instead:
//
// ```jai
// eased := in_out_cubic(0.25); // slow start: 0.0625
// position := interpolate(10.0, 20.0, eased);
// assert(eased == 0.0625 && position == 10.625);
// ```
//
// Every curve here starts at 0 and ends at 1. Some leave the 0..1 range in between on purpose:
// `back` overshoots, `elastic` wobbles and `bounce` rebounds off the end.
//
// ## Choosing a curve
//
// Each family comes in three forms: `in_` starts slowly and finishes fast (things that leave),
// `out_` starts fast and finishes slowly (things that arrive, the usual choice for UI), and
// `in_out_` does both (things that move from rest to rest).
//
// | Family | Character |
// | --- | --- |
// | `quad`, `cubic`, `quart`, `quint` | Increasingly strong acceleration, powers 2 to 5. `cubic` is a good default. |
// | `sine` | The gentlest curve. |
// | `expo` | Very sharp: almost nothing happens, then everything. |
// | `circ` | Starts or ends at a vertical tangent, like a quarter circle. |
// | `back` | Pulls back first or overshoots, like a wind-up. |
// | `elastic` | Overshoots and oscillates like a spring. |
// | `bounce` | Hits the end and rebounds, like a dropped ball. |
// | [linear] | No easing; [smoothstep] and [smootherstep] are smooth S-curves that clamp `t`. |
//
// [cubic_bezier] is the CSS `cubic-bezier(x1, y1, x2, y2)` curve, so a curve designed in a
// browser or a design tool can be used as it is. [steps] jumps in stages for sprite sheets and
// ticking effects.
//
// ## Driving a tween each frame
//
// A [Tween] holds a start, an end, a duration in seconds, an easing curve and how much time has
// passed. Each frame, call [advance] with the frame time; it returns the current value.
//
// ```jai
// Fade :: struct {
//     alpha: Tween(float32);
// }
//
// fade := Fade.{ make_tween(cast(float) 0.0, 1.0, 0.5, out_quad) };
//
// frame_time := 1.0 / 60;
// shown: float32;
//
// while !finished(fade.alpha) {
//     shown = advance(*fade.alpha, frame_time);
//     // ... draw with `shown` ...
// }
// assert(shown == 1);
// ```
//
// A tween works for floats, the color types of `Extensions/Color` and vector types of your own
// (see "Types" below). When the goal moves, call [retarget]: it restarts from wherever the value
// is now, so the motion never jumps.
//
// ## Damping and springs
//
// A tween has a fixed duration. For something that keeps following a changing target, such as a
// camera or a health bar, use one of the two follow-the-target tools instead.
//
// - [damp] moves a value toward a target by a fraction each frame, written so the result is the
//   same at any frame rate. `current = damp(current, target, 8, dt)` is the standard smoothed
//   follow. It never overshoots and slows down as it arrives. `smoothing` is a rate: about
//   2.3 / smoothing seconds to cover 90% of the remaining distance.
// - A [Spring] keeps a velocity as well as a value. It is critically damped: it reaches the
//   target as fast as it can without overshooting, and it carries momentum, so changing the target
//   mid-motion curves smoothly instead of turning on a sharp corner. [update] steps it.
//
// ```jai
// follow := make_spring(0.0, 12);
// target := 10.0;
// for 0..119 update(*follow, target, 1.0 / 60); // two seconds of frames
// assert(follow.value > 9.99 && follow.value < 10.0);
// ```
//
// ## Pitfalls
//
// - Multiply by `dt`, never by a constant per frame: a fixed `current += (target - current) * 0.1`
//   runs twice as fast at 120 fps as at 60. [damp] and [update] already account for `dt`.
// - Curves are not clamped. `in_back(-0.5)` is meaningful and `in_quad(2)` is 4. [tween] and
//   [advance] clamp progress to 0..1; the bare curves do not.
// - `elastic`, `back` and `bounce` leave the range 0..1, so an eased color or alpha can go below 0
//   or above 1. Clamp before using it.
// - Use floats. An `int` value truncates the blend; convert to a float first.
// - Curves are plain procedures with no captured state, so a [Tween] can only hold a curve with
//   fixed numbers. For a runtime-chosen [cubic_bezier] or [steps], call it yourself and pass the
//   result to [interpolate]; for compile-time numbers, bake them: `#bake_arguments steps(n = 4)`.
//
// ## Types
//
// [interpolate], [tween], [damp], [Tween] and [Spring] take any type `T` that has `+`, `-` and `*`
// by a `float32`: `float32`, `float64`, the color types of `Extensions/Color`, and any type whose
// operators are declared beside it. A vector type of your own works without this module importing
// yours.
//
// ```jai
// Point :: struct {
//     x: float32;
//     y: float32;
// }
//
// operator + :: (a: Point, b: Point) -> Point {
//     return .{ a.x + b.x, a.y + b.y };
// }
// operator - :: (a: Point, b: Point) -> Point {
//     return .{ a.x - b.x, a.y - b.y };
// }
// operator * :: (a: Point, s: float32) -> Point {
//     return .{ a.x * s, a.y * s };
// }
//
// slide := make_tween(Point.{ 0, 0 }, Point.{ 10, 20 }, 1.0, out_cubic);
// at := advance(*slide, 0.5);
// assert(at.x == 8.75 && at.y == 17.5);
// ```
//
// ## Where next
//
// [remap] and [inverse_lerp] convert between ranges (health to bar width, distance to volume).
// [tween] is the one-call version without state. `Extensions/Color` has the types to animate,
// and its mix procedures are the right way to blend colors rather than tweening bytes.
//
// Credits: the standard curves (quad to bounce) are Robert Penner's easing equations (MIT License and
// 3-Clause BSD License, Copyright (c) 2001 Robert Penner), in `LICENSE-penner` in this folder.
// [cubic_bezier] and the steps follow CSS Easing Functions (W3C). Tests translated from
// web-platform-tests carry their license in `tests/`.

M :: #import "Math";

// An easing curve: maps linear progress `t` (0 to 1) to eased progress. It returns 0 at 0 and 1 at 1.
//
// ```jai
// curve: Easing = out_quad;
// assert(curve(1) == 1);
// ```
Easing :: #type (t: float32) -> float32;

// Where [steps] jumps. `END` holds the start value for the first step and reaches the end value
// only at the very end; `START` jumps at once. `NONE` includes both ends as steps (at least 2 steps); `BOTH` has
// a jump at each end, so neither end value is a step. These are the CSS `steps()` jump terms.
Step_Jump :: enum u8 {
    END;
    START;
    NONE;
    BOTH;
}

// Progress with no easing: returns `t`.
//
// ```jai
// assert(linear(0.3) == 0.3);
// ```
linear :: (t: float32) -> float32 {
    return t;
}

// Starts slowly, speeds up: `t^2`.
//
// ```jai
// assert(in_quad(0.5) == 0.25);
// ```
in_quad :: (t: float32) -> float32 {
    return t * t;
}

// Starts fast, slows to a stop: the mirror image of [in_quad].
//
// ```jai
// assert(out_quad(0.5) == 0.75);
// ```
out_quad :: (t: float32) -> float32 {
    return t * (2 - t);
}

// Slow at both ends, fastest in the middle.
//
// ```jai
// assert(in_out_quad(0.25) == 0.125 && in_out_quad(0.5) == 0.5);
// ```
in_out_quad :: (t: float32) -> float32 {
    if t < 0.5 return 2 * t * t;
    u := -2 * t + 2;
    return 1 - u * u / 2;
}

// Starts slowly, speeds up: `t^3`.
//
// ```jai
// assert(in_cubic(0.5) == 0.125);
// ```
in_cubic :: (t: float32) -> float32 {
    return t * t * t;
}

// Starts fast, slows to a stop: the mirror image of [in_cubic].
//
// ```jai
// assert(out_cubic(0.5) == 0.875);
// ```
out_cubic :: (t: float32) -> float32 {
    u := 1 - t;
    return 1 - u * u * u;
}

// Slow at both ends, fastest in the middle.
//
// ```jai
// assert(in_out_cubic(0.25) == 0.0625 && in_out_cubic(0.5) == 0.5);
// ```
in_out_cubic :: (t: float32) -> float32 {
    if t < 0.5 return 4 * t * t * t;
    u := -2 * t + 2;
    return 1 - u * u * u / 2;
}

// Starts slowly, speeds up: `t^4`.
//
// ```jai
// assert(in_quart(0.5) == 0.0625);
// ```
in_quart :: (t: float32) -> float32 {
    return t * t * t * t;
}

// Starts fast, slows to a stop: the mirror image of [in_quart].
//
// ```jai
// assert(out_quart(0.5) == 0.9375);
// ```
out_quart :: (t: float32) -> float32 {
    u := 1 - t;
    return 1 - u * u * u * u;
}

// Slow at both ends, fastest in the middle.
//
// ```jai
// assert(in_out_quart(0.5) == 0.5);
// ```
in_out_quart :: (t: float32) -> float32 {
    if t < 0.5 return 8 * t * t * t * t;
    u := -2 * t + 2;
    return 1 - u * u * u * u / 2;
}

// Starts slowly, speeds up: `t^5`.
//
// ```jai
// assert(in_quint(0.5) == 0.03125);
// ```
in_quint :: (t: float32) -> float32 {
    return t * t * t * t * t;
}

// Starts fast, slows to a stop: the mirror image of [in_quint].
//
// ```jai
// assert(out_quint(0.5) == 0.96875);
// ```
out_quint :: (t: float32) -> float32 {
    u := 1 - t;
    return 1 - u * u * u * u * u;
}

// Slow at both ends, fastest in the middle.
//
// ```jai
// assert(in_out_quint(0.5) == 0.5);
// ```
in_out_quint :: (t: float32) -> float32 {
    if t < 0.5 return 16 * t * t * t * t * t;
    u := -2 * t + 2;
    return 1 - u * u * u * u * u / 2;
}

// A gentle start following a quarter of a cosine wave.
//
// ```jai
// assert(in_sine(0) == 0 && in_sine(1) > 0.9999);
// ```
in_sine :: (t: float32) -> float32 {
    return 1 - M.cos(t * (M.PI / 2));
}

// A gentle stop following a quarter of a sine wave.
//
// ```jai
// assert(out_sine(0) == 0 && out_sine(1) > 0.9999);
// ```
out_sine :: (t: float32) -> float32 {
    return M.sin(t * (M.PI / 2));
}

// A gentle start and stop following half a cosine wave.
//
// ```jai
// assert(in_out_sine(0.5) > 0.4999 && in_out_sine(0.5) < 0.5001);
// ```
in_out_sine :: (t: float32) -> float32 {
    return -(M.cos(M.PI * t) - 1) / 2;
}

// Exponential start: almost nothing happens, then everything.
//
// ```jai
// assert(in_expo(0) == 0 && in_expo(1) == 1);
// ```
in_expo :: (t: float32) -> float32 {
    if t <= 0 return 0;
    return exp2(10 * t - 10);
}

// Exponential stop: most of the motion happens at once.
//
// ```jai
// assert(out_expo(0) == 0 && out_expo(1) == 1);
// ```
out_expo :: (t: float32) -> float32 {
    if t >= 1 return 1;
    return 1 - exp2(-10 * t);
}

// Exponential start and stop.
//
// ```jai
// assert(in_out_expo(0) == 0 && in_out_expo(1) == 1 && in_out_expo(0.5) == 0.5);
// ```
in_out_expo :: (t: float32) -> float32 {
    if t <= 0 return 0;
    if t >= 1 return 1;
    if t < 0.5 return exp2(20 * t - 10) / 2;
    return (2 - exp2(-20 * t + 10)) / 2;
}

// Starts slowly, ends at a vertical tangent: the lower-left quarter of a circle.
//
// ```jai
// assert(in_circ(0) == 0 && in_circ(1) == 1);
// ```
in_circ :: (t: float32) -> float32 {
    return 1 - M.sqrt(1 - t * t);
}

// Starts at a vertical tangent, ends slowly: the upper-right quarter of a circle.
//
// ```jai
// assert(out_circ(0) == 0 && out_circ(1) == 1);
// ```
out_circ :: (t: float32) -> float32 {
    u := t - 1;
    return M.sqrt(1 - u * u);
}

// Circular start and stop.
//
// ```jai
// assert(in_out_circ(0.5) == 0.5);
// ```
in_out_circ :: (t: float32) -> float32 {
    if t < 0.5 return (1 - M.sqrt(1 - 4 * t * t)) / 2;
    u := -2 * t + 2;
    return (M.sqrt(1 - u * u) + 1) / 2;
}

// Pulls back below 0 before moving forward, like a wind-up.
//
// ```jai
// assert(in_back(0.2) < 0);
// ```
in_back :: (t: float32) -> float32 {
    return BACK_C3 * t * t * t - BACK_C1 * t * t;
}

// Overshoots above 1 and settles back.
//
// ```jai
// assert(out_back(0.8) > 1);
// ```
out_back :: (t: float32) -> float32 {
    u := t - 1;
    return 1 + BACK_C3 * u * u * u + BACK_C1 * u * u;
}

// Winds up, then overshoots.
//
// ```jai
// assert(in_out_back(0.1) < 0 && in_out_back(0.9) > 1);
// ```
in_out_back :: (t: float32) -> float32 {
    if t < 0.5 {
        u := 2 * t;
        return u * u * ((BACK_C2 + 1) * u - BACK_C2) / 2;
    }

    u := 2 * t - 2;

    return (u * u * ((BACK_C2 + 1) * u + BACK_C2) + 2) / 2;
}

// Oscillates with growing amplitude and snaps to the end, like a released rubber band.
//
// ```jai
// assert(in_elastic(0) == 0 && in_elastic(1) == 1);
// ```
in_elastic :: (t: float32) -> float32 {
    if t <= 0 return 0;
    if t >= 1 return 1;
    return -exp2(10 * t - 10) * sine64(10 * t - 10.75, ELASTIC_C4);
}

// Reaches the end at once and rings around it with decaying amplitude.
//
// ```jai
// assert(out_elastic(0) == 0 && out_elastic(1) == 1);
// ```
out_elastic :: (t: float32) -> float32 {
    if t <= 0 return 0;
    if t >= 1 return 1;
    return exp2(-10 * t) * sine64(10 * t - 0.75, ELASTIC_C4) + 1;
}

// Rings in, then rings out.
//
// ```jai
// assert(in_out_elastic(0) == 0 && in_out_elastic(1) == 1 && in_out_elastic(0.5) == 0.5);
// ```
in_out_elastic :: (t: float32) -> float32 {
    if t <= 0 return 0;
    if t >= 1 return 1;
    if t < 0.5 return -exp2(20 * t - 10) * sine64(20 * t - 11.125, ELASTIC_C5) / 2;
    return exp2(-20 * t + 10) * sine64(20 * t - 11.125, ELASTIC_C5) / 2 + 1;
}

// Starts with a series of small bounces, growing, like a ball picking up energy in reverse.
//
// ```jai
// assert(in_bounce(0) == 0 && in_bounce(1) > 0.9999);
// ```
in_bounce :: (t: float32) -> float32 {
    return 1 - out_bounce(1 - t);
}

// Hits the end and rebounds with decreasing height, like a dropped ball.
//
// ```jai
// assert(out_bounce(0) == 0 && out_bounce(1) > 0.9999);
// ```
out_bounce :: (t: float32) -> float32 {
    if t < 1 / 2.75 return 7.5625 * t * t;

    if t < 2 / 2.75 {
        u := t - 1.5 / 2.75;
        return 7.5625 * u * u + 0.75;
    }

    if t < 2.5 / 2.75 {
        u := t - 2.25 / 2.75;
        return 7.5625 * u * u + 0.9375;
    }

    u := t - 2.625 / 2.75;

    return 7.5625 * u * u + 0.984375;
}

// Bounces at both ends.
//
// ```jai
// assert(in_out_bounce(0.5) == 0.5);
// ```
in_out_bounce :: (t: float32) -> float32 {
    if t < 0.5 return (1 - out_bounce(1 - 2 * t)) / 2;
    return (1 + out_bounce(2 * t - 1)) / 2;
}

// A smooth S-curve `3t^2 - 2t^3` with zero slope at both ends. `t` is clamped to 0..1.
//
// ```jai
// assert(smoothstep(0.5) == 0.5 && smoothstep(-1) == 0 && smoothstep(2) == 1);
// ```
smoothstep :: (t: float32) -> float32 {
    u := clamp01(t);
    return u * u * (3 - 2 * u);
}

// A smoother S-curve `6t^5 - 15t^4 + 10t^3` with zero slope and curvature at both ends. `t` is clamped to 0..1.
//
// ```jai
// assert(smootherstep(0.5) == 0.5 && smootherstep(-1) == 0 && smootherstep(2) == 1);
// ```
smootherstep :: (t: float32) -> float32 {
    u := clamp01(t);
    return u * u * u * (u * (u * 6 - 15) + 10);
}

// The CSS `cubic-bezier(x1, y1, x2, y2)` timing function: a bezier curve from (0, 0) to (1, 1) with
// control points (x1, y1) and (x2, y2), solved for `y` at horizontal position `t`. `x1` and `x2` are
// clamped to 0..1 (CSS rejects values outside); `y1` and `y2` may leave the range to overshoot.
// Outside 0..1 the curve continues along its end tangent, as CSS specifies, so `t` is not clamped.
//
// ```jai
// // CSS `ease`: cubic-bezier(0.25, 0.1, 0.25, 1)
// assert(cubic_bezier(0.25, 0.1, 0.25, 1, 0) == 0);
// assert(cubic_bezier(0.25, 0.1, 0.25, 1, 1) == 1);
// // With control points on the diagonal it is a straight line.
// y := cubic_bezier(0.25, 0.25, 0.75, 0.75, 0.3);
// assert(y > 0.2999 && y < 0.3001);
//
// // Bake the numbers to get an [Easing] for a tween.
// ease :: #bake_arguments cubic_bezier(x1 = 0.25, y1 = 0.1, x2 = 0.25, y2 = 1);
// tw := make_tween(0.0, 1.0, 1.0, ease);
// assert(advance(*tw, 1.0) == 1);
// ```
cubic_bezier :: (x1: float32, y1: float32, x2: float32, y2: float32, t: float32) -> float32 {
    if t == 0 return 0;
    if t == 1 return 1;

    px1 := cast(float64) clamp01(x1);
    px2 := cast(float64) clamp01(x2);
    py1 := cast(float64) y1;
    py2 := cast(float64) y2;
    x := cast(float64) t;

    if x < 0 {
        slope: float64;
        if px1 > 0 slope = py1 / px1;
        else if py1 == 0 && px2 > 0 slope = py2 / px2;
        return cast(float32) (slope * x);
    }

    if x > 1 {
        slope: float64;
        if px2 < 1 slope = (py2 - 1) / (px2 - 1);
        else if py2 == 1 && px1 < 1 slope = (py1 - 1) / (px1 - 1);
        return cast(float32) (1 + slope * (x - 1));
    }

    ax, bx, cx := bezier_coefficients(px1, px2);
    ay, by, cy := bezier_coefficients(py1, py2);

    s := x;

    // Newton's method is fast when the slope is not flat.
    solved := false;

    for 0..7 {
        error := ((ax * s + bx) * s + cx) * s - x;
        if M.abs(error) < 0.0000001 {
            solved = true;
            break;
        }

        slope := (3 * ax * s + 2 * bx) * s + cx;
        if M.abs(slope) < 0.000001 break;

        s -= error / slope;
    }

    // Bisection always converges because x(s) is monotonic for x1 and x2 within 0..1.
    if !solved {
        low: float64 = 0;
        high: float64 = 1;

        s = x;

        for 0..59 {
            value := ((ax * s + bx) * s + cx) * s;
            if M.abs(value - x) < 0.0000001 break;
            if value < x low = s;
            else high = s;

            s = (low + high) / 2;
        }
    }

    return cast(float32) (((ay * s + by) * s + cy) * s);
}

// A staircase: `t` in 0..1 maps to `n` equal jumps, as CSS `steps(n, jump)`. `jump` says where the
// jumps fall (see [Step_Jump]). Between 0 and 1 the result is held to 0..1; outside it continues the
// staircase, as CSS specifies. An `n` that leaves no jump (below 1, or 1 with `.NONE`) returns `t`.
//
// ```jai
// assert(steps(4, 0.30) == 0.25); // four steps: 0, 0.25, 0.5, 0.75, then 1 at the end
// assert(steps(4, 0.30, .START) == 0.5); // the first jump is at the very start
// assert(steps(4, 0.30, .BOTH) == 0.4); // 0, 0.2 .. 1: five levels
//
// // As an easing for a tween, with the count fixed:
// snap :: #bake_arguments steps(n = 4);
// assert(snap(0.6) == 0.5);
// ```
steps :: (n: int, t: float32, jump := Step_Jump.END) -> float32 {
    jumps := n;
    if jump == .NONE jumps = n - 1;
    else if jump == .BOTH jumps = n + 1;
    if jumps < 1 return t;

    progress := cast(float64) t;
    current := cast(int) M.floor(progress * n);

    if jump == .START || jump == .BOTH current += 1;
    if progress >= 0 && current < 0 current = 0;
    if progress <= 1 && current > jumps current = jumps;

    return cast(float32) (cast(float64) current / cast(float64) jumps);
}

// The CSS `ease` curve, `cubic-bezier(0.25, 0.1, 0.25, 1)`: the default for transitions.
//
// ```jai
// assert(css_ease(0) == 0 && css_ease(1) == 1);
// ```
css_ease :: (t: float32) -> float32 {
    return cubic_bezier(0.25, 0.1, 0.25, 1, t);
}

// The CSS `ease-in` curve, `cubic-bezier(0.42, 0, 1, 1)`.
//
// ```jai
// assert(css_ease_in(0) == 0 && css_ease_in(1) == 1);
// ```
css_ease_in :: (t: float32) -> float32 {
    return cubic_bezier(0.42, 0, 1, 1, t);
}

// The CSS `ease-out` curve, `cubic-bezier(0, 0, 0.58, 1)`.
//
// ```jai
// assert(css_ease_out(0) == 0 && css_ease_out(1) == 1);
// ```
css_ease_out :: (t: float32) -> float32 {
    return cubic_bezier(0, 0, 0.58, 1, t);
}

// The CSS `ease-in-out` curve, `cubic-bezier(0.42, 0, 0.58, 1)`.
//
// ```jai
// assert(css_ease_in_out(0) == 0 && css_ease_in_out(1) == 1);
// ```
css_ease_in_out :: (t: float32) -> float32 {
    return cubic_bezier(0.42, 0, 0.58, 1, t);
}

// Interpolation

// `start + (end - start) * t`: linear blend, with no clamping of `t`. `T` is a float, a color type
// or any type with those operators (see the module overview).
//
// ```jai
// assert(interpolate(10.0, 20.0, 0.25) == 12.5);
// assert(interpolate(10.0, 20.0, 2) == 30); // extrapolates
// ```
interpolate :: (start: $T, end: T, t: float32) -> T {
    return start + (end - start) * t;
}

// Blends `start` to `end` with an easing curve applied to `t`, which is clamped to 0..1 first.
//
// ```jai
// assert(tween(0.0, 100.0, 0.5, in_quad) == 25);
// assert(tween(0.0, 100.0, 3, in_quad) == 100);
// ```
tween :: (start: $T, end: T, t: float32, easing: Easing = linear) -> T {
    return interpolate(start, end, easing(clamp01(t)));
}

// Where `value` lies between `a` and `b`: 0 at `a`, 1 at `b`, not clamped. Returns 0 when the range is empty.
//
// ```jai
// assert(inverse_lerp(10, 20, 15) == 0.5);
// assert(inverse_lerp(10, 20, 30) == 2);
// ```
inverse_lerp :: (a: float32, b: float32, value: float32) -> float32 {
    if M.abs(b - a) < 1.0e-30 return 0;
    return (value - a) / (b - a);
}

// Maps `value` from the range `from_lo..from_hi` to `to_lo..to_hi`, not clamped. Use it for health
// to bar width, distance to volume, and the like.
//
// ```jai
// assert(remap(5, 0, 10, 0, 100) == 50);
// assert(remap(15, 0, 10, 0, 100) == 150);
// ```
remap :: (value: float32, from_lo: float32, from_hi: float32, to_lo: float32, to_hi: float32) -> float32 {
    return interpolate(to_lo, to_hi, inverse_lerp(from_lo, from_hi, value));
}

// [remap] with the result held inside `to_lo..to_hi`, whichever way round they are.
//
// ```jai
// assert(remap_clamped(15, 0, 10, 0, 100) == 100);
// assert(remap_clamped(-5, 0, 10, 100, 0) == 100);
// ```
remap_clamped :: (value: float32, from_lo: float32, from_hi: float32, to_lo: float32, to_hi: float32) -> float32 {
    return interpolate(to_lo, to_hi, clamp01(inverse_lerp(from_lo, from_hi, value)));
}

// Moves `current` toward `target` by exponential decay, the same at any frame rate: calling it
// twice with `dt / 2` gives the same result as once with `dt`. `smoothing` is a rate in 1/seconds,
// higher is faster; the distance left shrinks by `e^-smoothing` every second. `T` is as for [interpolate].
//
// ```jai
// value := 0.0;
// for 0..59 value = damp(value, 10, 5, 1.0 / 60);
// assert(value > 9.9 && value < 10); // after one second only e^-5 of the gap is left
//
// once := damp(0.0, 10, 5, 0.5);
// twice := damp(damp(0.0, 10, 5, 0.25), 10, 5, 0.25);
// assert(once - twice < 0.0001 && twice - once < 0.0001);
// ```
damp :: (current: $T, target: T, smoothing: float32, dt: float32) -> T {
    return interpolate(current, target, 1 - exp32(-smoothing * dt));
}

// Tween

// A value moving from `start` to `end` over `duration` seconds. Make one with [make_tween], step it
// with [advance]. `T` is as for [interpolate].
//
// ```jai
// tw := make_tween(0.0, 8.0, 2.0);
// assert(advance(*tw, 0.5) == 2);
// ```
Tween :: struct(T: Type) {
    start: T;
    end: T;
    duration: float32;
    elapsed: float32;
    easing: Easing = linear;
}

// Starts a tween with no time elapsed. `easing` defaults to [linear].
//
// ```jai
// tw := make_tween(1.0, 3.0, 4.0, in_quad);
// assert(tw.elapsed == 0 && tw.end == 3);
// ```
make_tween :: (start: $T, end: T, duration: float32, easing: Easing = linear) -> Tween(T) {
    return .{ start = start, end = end, duration = duration, easing = easing };
}

// The tween's value for the time elapsed so far, without advancing it.
//
// ```jai
// tw := make_tween(0.0, 10.0, 1.0);
// assert(value(tw) == 0);
// ```
value :: (tween: Tween($T)) -> T {
    return interpolate(tween.start, tween.end, tween.easing(progress(tween)));
}

// Adds `dt` seconds (a negative `dt` rewinds, down to the start) and returns the new value.
//
// ```jai
// tw := make_tween(0.0, 10.0, 2.0);
// assert(advance(*tw, 1.0) == 5);
// assert(advance(*tw, 5.0) == 10); // never past the end
// ```
advance :: (tween: *Tween($T), dt: float32) -> T {
    tween.elapsed += dt;
    if tween.elapsed < 0 tween.elapsed = 0;
    if tween.elapsed > tween.duration tween.elapsed = tween.duration;
    return value(tween.*);
}

// How far the tween has run, 0 to 1. A tween with no duration is at 1.
//
// ```jai
// tw := make_tween(0.0, 10.0, 4.0);
// advance(*tw, 1.0);
// assert(progress(tw) == 0.25);
// ```
progress :: (tween: Tween($T)) -> float32 {
    if tween.duration <= 0 return 1;
    return clamp01(tween.elapsed / tween.duration);
}

// True once the full duration has elapsed.
//
// ```jai
// tw := make_tween(0.0, 10.0, 1.0);
// assert(!finished(tw));
// advance(*tw, 1.0);
// assert(finished(tw));
// ```
finished :: (tween: Tween($T)) -> bool {
    return tween.elapsed >= tween.duration;
}

// Goes back to the start, keeping the end, duration and curve.
//
// ```jai
// tw := make_tween(0.0, 10.0, 1.0);
// advance(*tw, 1.0);
// reset(*tw);
// assert(!finished(tw) && value(tw) == 0);
// ```
reset :: (tween: *Tween($T)) {
    tween.elapsed = 0;
}

// Aims at a new `end` from where the value is now, taking `duration` seconds (unchanged if not given),
// so the value does not jump.
//
// ```jai
// tw := make_tween(0.0, 10.0, 1.0);
// advance(*tw, 0.5);
// retarget(*tw, 0.0);
// assert(tw.start == 5 && tw.end == 0 && tw.elapsed == 0);
// ```
retarget :: (tween: *Tween($T), end: T, duration: float = -1.0) {
    tween.start = value(tween.*);
    tween.end = end;
    tween.elapsed = 0;
    if duration >= 0 tween.duration = duration;
}

// Spring

// A value chasing a target with momentum: a critically damped spring. It reaches the target as
// quickly as it can without overshooting, and its `velocity` carries over when the target changes.
// `frequency` is the stiffness in 1/seconds: higher is snappier, and the spring is within 1% of a
// still target after about `6.6 / frequency` seconds. `T` is as for [interpolate].
//
// ```jai
// s := make_spring(cast(float) 0.0, 10);
// update(*s, 1.0, 1.0 / 60);
// assert(s.value > 0 && s.velocity > 0);
// ```
Spring :: struct(T: Type) {
    value: T;
    velocity: T;
    frequency: float32 = 10;
}

// A spring at rest at `value`.
//
// ```jai
// s := make_spring(3.0, 8);
// assert(s.value == 3 && s.velocity == 0 && s.frequency == 8);
// ```
make_spring :: (value: $T, frequency: float32 = 10) -> Spring(T) {
    spring: Spring(T);
    spring.value = value;
    spring.frequency = frequency;
    return spring;
}

// Advances the spring `dt` seconds toward `target` and returns the new value. The step is the
// exact solution, so it is stable at any `dt` and gives the same motion at any frame rate.
//
// ```jai
// s := make_spring(cast(float) 0.0, 10);
// value: float32;
// for 0..119 value = update(*s, 5.0, 1.0 / 60);
// assert(value > 4.99 && value < 5);
// ```
update :: (spring: *Spring($T), target: T, dt: float32) -> T {
    w := spring.frequency;
    decay := exp32(-w * dt);

    offset := spring.value - target;
    carry := spring.velocity + offset * w;

    spring.value = target + (offset + carry * dt) * decay;
    spring.velocity = (spring.velocity - carry * (w * dt)) * decay;

    return spring.value;
}

#scope_module
#import "Basic";

BACK_C1 :: 1.70158;
BACK_C2 :: BACK_C1 * 1.525;
BACK_C3 :: BACK_C1 + 1;
ELASTIC_C4 :: 2 * 3.14159265358979323846 / 3;
ELASTIC_C5 :: 2 * 3.14159265358979323846 / 4.5;

clamp01 :: (x: float32) -> float32 {
    if M.isnan(x) return 0;
    return clamp(x, 0, 1);
}

exp2 :: (x: float32) -> float32 {
    return cast(float32) M.pow(2.0, cast(float64) x);
}

exp32 :: (x: float32) -> float32 {
    return cast(float32) M.exp(cast(float64) x);
}

sine64 :: (x: float32, scale: float64) -> float32 {
    return cast(float32) M.sin(cast(float64) x * scale);
}

bezier_coefficients :: (p1: float64, p2: float64) -> float64, float64, float64 {
    c := 3 * p1;
    b := 3 * (p2 - p1) - c;
    a := 1 - c - b;
    return a, b, c;
}
