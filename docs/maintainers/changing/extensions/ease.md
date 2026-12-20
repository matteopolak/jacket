# Changing Ease

Notes for changing the code behind [Ease](../../../extensions/ease.md).

## Tests

The tests are in `stdlib/Extensions/Ease/tests`. Run them with `jacket test --path stdlib/Extensions/Ease`.

- `css-easing.jai`: the web-platform-tests `css/css-easing` cases for `steps()` with every jump term and for `cubic-bezier()`, both inside and outside 0 to 1, with the pages' reference bezier translated. The file's first lines name the sources.
- `reference-values.jai`: every curve on a 21-point grid, bezier and steps tables, `damp` and spring values, from an independent implementation. The tables are not committed: `jacket test` writes them to the output directory with `tools/conformance/ease/generate.py` before building. Run `python3 tools/conformance/ease/generate.py` to write them by hand. The generator uses only the Python standard library, with `sin`, `cos`, `exp` and every power from `tools/generators/exact_math.py` (rounded once, so every machine writes the same file; the C library's differ in the last bit).
- `properties.jai`: property tests (`@property`) for curve endpoints, monotone curves never going backwards, `in_out` curves being point symmetric, `out` curves mirroring `in` curves, bezier on the diagonal being linear, `steps` levels, and `damp`, springs, `remap` and `inverse_lerp` not depending on how time is split.
- `tween.jai`: `Tween`, `Spring` and the interpolation procedures, including colors and a vector type declared in the test.
