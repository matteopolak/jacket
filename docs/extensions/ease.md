# Ease

`#import "Extensions/Ease"` provides easing curves, tweens, frame-rate-independent smoothing and springs. The module's header comment is a tutorial with a worked example; this page lists what is in it and how it is tested.

```jai
#import "Extensions/Ease";

slide := make_tween(0.0, 100.0, 2.0, out_cubic);
x := advance(*slide, 1.0 / 60);   // call once per frame; returns the current value
```

## Curves

An `Easing` is `(t: float32) -> float32`: it maps linear progress 0 to 1 to eased progress, 0 at 0 and 1 at 1. Curves are not clamped, so inputs outside 0 to 1 extrapolate.

- **Families.** `quad`, `cubic`, `quart`, `quint`, `sine`, `expo`, `circ`, `back`, `elastic` and `bounce`, each as `in_`, `out_` and `in_out_`, for example `in_out_cubic`.
- **No easing and smooth steps.** `linear`, `smoothstep` and `smootherstep` (the last two clamp `t`).
- **`cubic_bezier(x1, y1, x2, y2, t)`** is the CSS `cubic-bezier()` function. `x1` and `x2` are clamped to 0 to 1. Outside 0 to 1 it continues along the end tangents, as CSS Easing Level 1 defines. `css_ease`, `css_ease_in`, `css_ease_out` and `css_ease_in_out` are the CSS keywords.
- **`steps(n, t, jump)`** is the CSS `steps()` function. `jump` is a `Step_Jump`: `.END` (the default), `.START`, `.NONE` or `.BOTH`. It also continues the staircase outside 0 to 1.

Curves hold no state, so a `Tween` can hold only a plain procedure. Bake the numbers of a bezier or staircase to get one: `ease :: #bake_arguments cubic_bezier(x1 = 0.25, y1 = 0.1, x2 = 0.25, y2 = 1);`. For a curve chosen at run time, call `cubic_bezier` or `steps` yourself and pass the result to `interpolate`.

## Interpolation

- `interpolate(start, end, t)` is `start + (end - start) * t`, with no clamping.
- `tween(start, end, t, easing)` clamps `t` to 0 to 1, applies the curve and blends.
- `inverse_lerp(a, b, value)` gives where `value` lies between `a` and `b`; `remap` and `remap_clamped` map a value from one range to another.

## Tween

`Tween(T)` holds `start`, `end`, `duration` in seconds, `elapsed` and `easing`. `make_tween(start, end, duration, easing)` creates one. `advance(*tween, dt)` adds time, stops at the duration and returns the value. `value`, `progress` and `finished` read it, `reset` starts it again, and `retarget(*tween, end, duration)` aims at a new end from the current value.

## Smoothing and springs

- `damp(current, target, smoothing, dt)` moves toward the target by exponential decay. Splitting `dt` in any way gives the same result.
- `Spring(T)` is a critically damped spring with a `value`, a `velocity` and a `frequency`. `make_spring(value, frequency)` creates one and `update(*spring, target, dt)` advances it with the exact solution, so any frame time is stable.

## Types

`interpolate`, `tween`, `damp`, `Tween` and `Spring` take any `T` with `+`, `-` and `* float32`: `float32`, `float64`, the color types of [Color](color.md), and a vector type of your own whose operators are declared beside it. `Ease` does not need to import the module that declares the type.

## Tests

The tests are in `stdlib/Extensions/Ease/tests`. Run them with `jacket test --path stdlib/Extensions/Ease`.

- `css-easing.jai`: the web-platform-tests `css/css-easing` cases for `steps()` with every jump term and for `cubic-bezier()`, both inside and outside 0 to 1, with the pages' reference bezier translated. The file's first lines name the sources.
- `generated.jai`: every curve on a 21-point grid, bezier and steps tables, `damp` and spring values, from an independent implementation. Regenerate it with:

```sh
PYTHONPATH=tools python3 tools/generators/gen_ease_cases.py
PYTHONPATH=tools python3 tools/generators/gen_ease_cases.py --check
```

The generator uses only the Python standard library and formats its output with the repository's `jaifmt`.
- `properties.jai`: property tests (`@property`) for curve endpoints, monotone curves never going backwards, `in_out` curves being point symmetric, `out` curves mirroring `in` curves, bezier on the diagonal being linear, `steps` levels, and `damp`, springs, `remap` and `inverse_lerp` not depending on how time is split.
- `tween.jai`: `Tween`, `Spring` and the interpolation procedures, including colors and a vector type declared in the test.

## Credits

The standard curves are Robert Penner's easing equations (MIT License and 3-Clause BSD License, Copyright (c) 2001 Robert Penner); the license is `stdlib/Extensions/Ease/LICENSE-penner`. `cubic_bezier` and `steps` follow CSS Easing Functions. `tests/css-easing.jai` translates cases from web-platform-tests (BSD 3-Clause, `tests/LICENSE-web-platform-tests`). See [Third-party material](../third-party.md) for every credit in the repository.
