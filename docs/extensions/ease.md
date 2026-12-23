# Ease

`Extensions/Ease` has easing curves, tweens, smoothing and springs, for animation in a UI or a game. A value that moves from `a` to `b` in a straight line, `a + (b - a) * t`, starts and stops instantly, which looks mechanical, so an easing curve reshapes the progress `t` first:

```jai
#import "Basic";
#import "Extensions/Ease";

main :: () {
    slide := make_tween(0.0, 100.0, 2.0, out_cubic);
    for 1..5 print("% ", advance(*slide, 0.5));
    print("% %\n", progress(slide), finished(slide));
}
```

```text
57.8125 87.5 98.4375 100 100 1 true
```

## Curves

An `Easing` is `(t: float32) -> float32`, 0 at 0 and 1 at 1. Curves aren't clamped, so inputs outside that range extrapolate. The families are `quad`, `cubic`, `quart` and `quint` (powers 2 to 5, `cubic` being a good default), `sine` (the gentlest), `expo` (very sharp), `circ`, `back` (pulls back or overshoots), `elastic` (overshoots and oscillates) and `bounce`, each as `in_`, `out_` and `in_out_`, so `in_out_cubic`. `in_` starts slowly, which suits things leaving, `out_` finishes slowly, the usual choice for things arriving in a UI, and `in_out_` does both. `linear` is no easing, and `smoothstep` and `smootherstep` are S-curves that clamp `t`.

`cubic_bezier(x1, y1, x2, y2, t)` is the CSS `cubic-bezier()` function, so a curve drawn in a browser or a design tool carries over. `x1` and `x2` are clamped to 0 to 1, and outside that range of `t` it continues along the end tangents, as CSS Easing Level 1 has it. `css_ease`, `css_ease_in`, `css_ease_out` and `css_ease_in_out` are the CSS keywords. `steps(n, t, jump)` is CSS `steps()`, for sprite sheets and ticking effects, where `jump` is `.END` (the default), `.START`, `.NONE` or `.BOTH`.

A curve carries no state, so a `Tween` holds a plain procedure. To get one from a bezier or a staircase, bake its numbers, as in `ease :: #bake_arguments cubic_bezier(x1 = 0.25, y1 = 0.1, x2 = 0.25, y2 = 1);`, or call it yourself and pass the result to `interpolate` when the curve is chosen at run time.

## Tweens

`make_tween(start, end, duration, easing)` returns a `Tween(T)` with `start`, `end`, `duration` in seconds, `elapsed` and `easing`. `advance(*tween, dt)` adds time, stops at the duration and returns the value, `value`, `progress` and `finished` read it, `reset` starts over and `retarget(*tween, end, duration)` aims at a new end from the current value, for a target that moves mid-flight.

`interpolate(start, end, t)` is `start + (end - start) * t` unclamped, and `tween(start, end, t, easing)` clamps `t`, applies the curve and blends. `inverse_lerp(a, b, value)` says where `value` lies between `a` and `b`, and `remap` and `remap_clamped` map it from one range to another.

## Smoothing and springs

`damp(current, target, smoothing, dt)` moves toward a target by exponential decay, and gives the same result however `dt` is split, so the frame rate doesn't change the motion. `Spring(T)` is a critically damped spring with a `value`, a `velocity` and a `frequency`, made by `make_spring(value, frequency)` and advanced by `update(*spring, target, dt)` using the exact solution, which makes any frame time stable.

`interpolate`, `tween`, `damp`, `Tween` and `Spring` take any `T` with `+`, `-` and `* float32`: `float32`, `float64`, the color types of [Color](color.md) and your own vector types with operators declared beside them.

## Credits

The standard curves are Robert Penner's easing equations (MIT and 3-Clause BSD, Copyright (c) 2001 Robert Penner), with the license in `stdlib/Extensions/Ease/LICENSE-penner`. `cubic_bezier` and `steps` follow CSS Easing Functions, and `tests/css-easing.jai` translates cases from web-platform-tests (BSD 3-Clause, `tests/LICENSE-web-platform-tests`); see [Third-party material](../third-party.md).
