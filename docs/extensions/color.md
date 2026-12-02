# Color

`#import "Extensions/Color"` provides typed color spaces, exact sRGB conversion, perceptual mixing and alpha compositing for games and graphics. The module's header comment is a tutorial with a worked example; this page lists what is in it and how it is tested.

```jai
#import "Extensions/Color";

sky, ok := from_hex("#87ceeb");
sunset := from_hex(0xff8800ff);
halfway := mix_oklab(sky, sunset, 0.5);   // Srgba8, blended the way light blends

SKY :: hex(0xb3e6ffff);                   // a constant, checked while compiling
clear := to_encoded_floats(SKY);          // Vec4 of bytes / 255, for a clear color
```

## Types

Each color space is its own struct, so passing the wrong one is a compile error.

| Type | Channels | Use |
| --- | --- | --- |
| `Srgb8`, `Srgba8` | `u8`, straight alpha in `a` | Image files, hex codes, color pickers: storage and input. |
| `Linear_Rgb`, `Linear_Rgba` | `float32`, 0 to 1 | Light intensity. Blending, lighting and averaging. |
| `Premultiplied_Rgba` | `float32`, linear | Linear color already multiplied by its alpha: compositing and filtering. |
| `Oklab` | `l`, `a`, `b` | Perceptual space: equal steps look equal. |
| `Oklch` | `l`, `c`, `h` in degrees | Oklab in polar form: lighten, saturate or rotate one quality at a time. |
| `Hsv`, `Hsl` | `h` in degrees, `s`, `v` or `l` | Color pickers and hand-tuned variations, defined on encoded sRGB. |

The structs have no default alpha: write `Srgba8.{ 255, 0, 0, 255 }`. Constants are `BLACK`, `WHITE`, `GRAY`, `TRANSPARENT`, `RED`, `GREEN`, `BLUE`, `YELLOW`, `CYAN` and `MAGENTA` as `Srgba8`, and `LINEAR_BLACK`, `LINEAR_WHITE` and `LINEAR_TRANSPARENT` as `Linear_Rgba`.

## Conversion

- **Transfer functions.** `srgb_decode` and `srgb_encode` are the exact piecewise sRGB curves on floats. `srgb_decode_u8` reads a 256-entry table built at compile time; it is about 40 times faster than the formula. `srgb_encode_u8` rounds to the nearest byte and clips; NaN gives 0. Decoding and encoding agree on all 256 bytes.
- **`to_linear`** takes `Srgb8`, `Srgba8`, `Oklab`, `Oklch`, `Hsv` or `Hsl`. Alpha is divided by 255 and never gamma-encoded.
- **`to_srgb8`** takes `Linear_Rgb`, `Oklab`, `Oklch`, `Hsv` or `Hsl`; `to_srgba8` takes `Linear_Rgba`. Both round and clip.
- **`to_oklab`, `to_oklch`, `to_hsv`, `to_hsl`** take linear colors, sRGB bytes and the neighbouring spaces. A gray has hue 0.
- **Out-of-gamut colors.** `to_linear(Oklch)` is unclamped, so a very chromatic color has channels outside 0 to 1. `in_gamut` tests for that, `clamp_rgb` clips, and `gamut_map` keeps lightness and hue and lowers chroma instead.
- **`with_alpha`, `without_alpha`** move between the opaque and alpha forms.

## Hex

`from_hex(text)` reads `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa` (the `#` is optional) and returns `(Srgba8, bool)`. `from_hex(0xRRGGBBAA)` and `from_hex_rgb(0xRRGGBB)` unpack integers; `to_hex_value` packs them again. `to_hex` returns owned text (`#rrggbb` for `Srgb8`, `#rrggbbaa` for `Srgba8`) from `context.allocator` or the allocator you pass.

`hex(0xRRGGBBAA)` and `hex("#rrggbb")` make an `Srgba8` from a value known at compile time, so they declare constants: `SKY :: hex(0xb3e6ffff);`, `GROUND :: hex("#334455");`. The text forms are those of `from_hex`, and text that is not a color does not compile. The integer form always has four channels, so an opaque color ends in `ff`.

## Floats

The conversions to and from `Vec3` and `Vec4` use [Linear](linear.md). Color keeps its own color types, so a vector is only the form a GPU or a drawing library wants.

- **`to_encoded_floats(c)`** gives each byte divided by 255 as a `Vec4` (`Vec3` for `Srgb8`). The values are still sRGB-encoded, not light intensity. Use them for a clear color on a surface that is not sRGB, for `Simp`, and for a color picker. Do not blend them.
- **`to_linear_floats(c)`** gives the decoded light intensity, with alpha divided by 255. Use it for lighting math and for a `*_SRGB` target, which encodes the value again when it writes.
- **`from_encoded_floats(v)`** is the inverse of `to_encoded_floats`: it rounds to the nearest byte and clips.

## Mixing and compositing

- **`mix(a, b, t)`** blends in linear light for `Linear_Rgb`, `Linear_Rgba`, `Premultiplied_Rgba`, `Srgb8` and `Srgba8`, and componentwise for `Oklab` and `Oklch`. `Linear_Rgba` colors are blended premultiplied, so a transparent color's hidden color does not tint the result. `Oklch` takes the short way around the hue circle, and a color with no chroma takes the other color's hue.
- **`mix_oklab(a, b, t)`** blends in Oklab for `Linear_Rgb`, `Linear_Rgba`, `Srgb8` and `Srgba8`. This is the one to use for gradients.
- **`lighten`, `darken`** move Oklch lightness a fraction of the way to white or black, then `gamut_map`.
- **`premultiply`, `unpremultiply`** convert straight and premultiplied alpha. Zero alpha unpremultiplies to transparent black.
- **`over(source, backdrop)`** is Porter-Duff over for `Linear_Rgba`, `Premultiplied_Rgba`, `Srgba8` (composited in linear light) and `Linear_Rgba` over an opaque `Linear_Rgb`.
- **`luminance`** is the WCAG relative luminance; **`contrast_ratio`** is the WCAG 2 ratio from 1 to 21.
- **Operators.** The linear, premultiplied and Oklab types have `+`, `-` and `* float32`, so [Ease](ease.md) can animate them. `Srgb8` and `Srgba8` have `==`.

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

## Credits

Oklab and Oklch are by Bjorn Ottosson ([A perceptual color space for image processing](https://bottosson.github.io/posts/oklab/)); his code is under the MIT License, in `stdlib/Extensions/Color/LICENSE-oklab`. The color spaces and conversions follow CSS Color Module Level 4. `tests/css-color.jai` translates cases from web-platform-tests (BSD 3-Clause, `tests/LICENSE-web-platform-tests`) and the CSS Color 4 sample code (W3C Software and Document License, `tests/LICENSE-w3c-css-color`). See [Third-party material](../third-party.md) for every credit in the repository.
