# Changing Ease

Notes for changing the code behind [Ease](../../../extensions/ease.md).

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
