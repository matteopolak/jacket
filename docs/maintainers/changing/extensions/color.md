# Changing Color

Notes for changing the code behind [Color](../../../extensions/color.md).

## Tests

The tests are in `stdlib/Extensions/Color/tests`. Run them with `jacket test --path stdlib/Extensions/Color`.

- `transfer.jai`: round trips of all 256 bytes, known decode and encode values, rounding at the midpoints.
- `floats.jai`: the encoded and linear float forms, round trips of every byte, and `hex` constants. `compile_fail/` checks the message for text that is not a color.
- `css-color.jai`: cases translated from web-platform-tests `css/css-color` (HSL, HWB, hex and `color-mix()` results), the CSS Color Level 4 sample code translated line by line and compared over the RGB cube, and the XYZ and Oklab table from Björn Ottosson's Oklab post. The file's first lines name the sources.
- `generated.jai`: seeded colors with linear, Oklab, Oklch, HSL, HSV, luminance and contrast values from an independent implementation. Regenerate it with:

```sh
PYTHONPATH=tools python3 tools/generators/gen_color_cases.py
PYTHONPATH=tools python3 tools/generators/gen_color_cases.py --check
```

The generator uses only the Python standard library: exact fractions for the sRGB-to-XYZ matrix and 64-bit floats for the rest. It formats its output with the repository's `jaifmt`. Change `SEED` or `COUNT` in the script for other colors.
