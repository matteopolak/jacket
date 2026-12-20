# Changing Color

Notes for changing the code behind [Color](../../../extensions/color.md).

## Tests

The tests are in `stdlib/Extensions/Color/tests`. Run them with `jacket test --path stdlib/Extensions/Color`.

- `transfer.jai`: round trips of all 256 bytes, known decode and encode values, rounding at the midpoints.
- `floats.jai`: the encoded and linear float forms, round trips of every byte, and `hex` constants. `compile_fail/` checks the message for text that is not a color.
- `css-color.jai`: cases translated from web-platform-tests `css/css-color` (HSL, HWB, hex and `color-mix()` results), the CSS Color Level 4 sample code translated line by line and compared over the RGB cube, and the XYZ and Oklab table from Björn Ottosson's Oklab post. The file's first lines name the sources.
- `reference-values.jai`: seeded colors with linear, Oklab, Oklch, HSL, HSV, luminance and contrast values from an independent implementation. The tables are not committed: `jacket test` writes them to the output directory with `tools/conformance/color/generate.py` before building. Run `python3 tools/conformance/color/generate.py` to write them by hand. The generator uses only the Python standard library: exact fractions for the sRGB-to-XYZ matrix and 64-bit floats for the rest, with powers, roots, `atan2` and `hypot` from `tools/generators/exact_math.py` (rounded once, so every machine writes the same file; the C library's `math.sin` and `**` differ in the last bit). Change `SEED` or `COUNT` in the script for other colors.
