# Color

`Extensions/Color` has typed color spaces, exact sRGB conversion, mixing and alpha compositing. A color is a few numbers whose meaning depends on the space they're in, and mixing up two spaces draws the wrong color without an error, so here each space is its own struct and passing the wrong one doesn't compile.

The case that matters most is sRGB. The bytes in an image or a hex code are encoded with a curve that spends more codes on dark values, so they aren't light intensities, and averaging black and white as bytes gives a gray that's too dark. Blending and lighting are done on linear values, then encoded again:

```jai
#import "Basic";
#import "Extensions/Color";

SKY :: hex(0xb3e6ffff);

main :: () {
    black := to_linear(BLACK);
    white := to_linear(WHITE);
    print("% %\n", (BLACK.r + WHITE.r) / 2, to_srgba8(mix(black, white, 0.5)).r);

    sunset := from_hex(0xff8800ff);
    halfway := mix_oklab(SKY, sunset, 0.5);
    print("% %\n", to_hex(halfway), contrast_ratio(BLACK, SKY));
}
```

```text
127 188
#e2bc9eff 15.679468
```

## Spaces

`Color`, the default, is another name for `Linear_Rgba`: linear floats with straight alpha, ready for maths and GPUs. Use it for fields and parameters, decode hex codes and bytes into it with `to_linear` and encode with `to_srgba8` to store.

| Type | Channels | For |
| --- | --- | --- |
| `Srgb8`, `Srgba8` | `u8`, straight alpha in `a` | image files, hex codes, color pickers: storage and input |
| `Linear_Rgb`, `Linear_Rgba` | `float32`, 0 to 1 | light intensity: blending, lighting, averaging |
| `Premultiplied_Rgba` | `float32`, linear | color already multiplied by its alpha: compositing and filtering |
| `Oklab` | `l`, `a`, `b` | a perceptual space, where equal steps look equal |
| `Oklch` | `l`, `c`, `h` in degrees | Oklab in polar form, to lighten, saturate or rotate one quality at a time |
| `Hsv`, `Hsl` | `h` in degrees, `s`, `v` or `l` | pickers and hand-tuned variations, defined on encoded sRGB |

The structs have no default alpha, so write `Srgba8.{ 255, 0, 0, 255 }`. `BLACK`, `WHITE`, `GRAY`, `TRANSPARENT`, `RED`, `GREEN`, `BLUE`, `YELLOW`, `CYAN` and `MAGENTA` are `Srgba8` constants, and `LINEAR_BLACK`, `LINEAR_WHITE` and `LINEAR_TRANSPARENT` `Linear_Rgba` ones.

## Conversion

`to_linear` takes `Srgb8`, `Srgba8`, `Oklab`, `Oklch`, `Hsv` or `Hsl`, with alpha divided by 255 and never gamma-encoded. `to_srgb8` takes `Linear_Rgb`, `Oklab`, `Oklch`, `Hsv` or `Hsl`, `to_srgba8` takes `Linear_Rgba`, and both round and clip. `to_oklab`, `to_oklch`, `to_hsv` and `to_hsl` take linear colors, sRGB bytes and the neighbouring spaces, a gray having hue 0, and `with_alpha` and `without_alpha` move between the opaque and alpha forms.

`srgb_decode` and `srgb_encode` are the exact piecewise curves on floats. `srgb_decode_u8` reads a table of 256 entries built at compile time, and `srgb_encode_u8` rounds to the nearest byte and clips, giving 0 for NaN; all 256 bytes survive the round trip.

`to_linear(Oklch)` doesn't clamp, so a very chromatic color can have channels outside 0 to 1. `in_gamut` tests for that, `clamp_rgb` clips, and `gamut_map` keeps lightness and hue and lowers the chroma instead.

## Hex

`from_hex(text)` reads `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa`, the `#` optional, and returns `(Srgba8, bool)`. `from_hex(0xRRGGBBAA)` and `from_hex_rgb(0xRRGGBB)` unpack integers and `to_hex_value` packs them again, while `to_hex` returns text you own (`#rrggbb` for `Srgb8`, `#rrggbbaa` for `Srgba8`) from `context.allocator` or one you pass.

`hex(0xRRGGBBAA)` and `hex("#rrggbb")` make an `Srgba8` at compile time, for constants like `SKY` above, and text that isn't a color doesn't compile. The integer form always has four channels, so an opaque color ends in `ff`.

## Floats for drawing

A GPU or a drawing library wants a vector, and the conversions to `Vec3` and `Vec4` of [Linear](linear.md) come in two kinds. `to_encoded_floats` divides the bytes by 255 without decoding, for a clear color on a surface that isn't sRGB, for `Simp` and for a picker, and isn't something to blend. `to_linear_floats` gives light intensity, for lighting and for a `*_SRGB` target, which encodes again as it writes. For a `Color` the first encodes and the second copies, neither rounding. `from_encoded_floats(v)` reverses `to_encoded_floats`, rounding and clipping.

## Mixing and compositing

`mix(a, b, t)` blends in linear light for `Linear_Rgb`, `Linear_Rgba`, `Premultiplied_Rgba`, `Srgb8` and `Srgba8`, and componentwise for `Oklab` and `Oklch`. `Linear_Rgba` is blended premultiplied, so the hidden color of a transparent one doesn't tint the result, and `Oklch` takes the short way round the hue circle, a color with no chroma borrowing the other's hue. `mix_oklab(a, b, t)` blends in Oklab for `Linear_Rgb`, `Linear_Rgba`, `Srgb8` and `Srgba8`, which is the one for gradients.

`lighten` and `darken` move Oklch lightness a fraction of the way to white or black and then `gamut_map`. `premultiply` and `unpremultiply` convert between straight and premultiplied alpha, zero alpha becoming transparent black. `over(source, backdrop)` is Porter-Duff over for `Linear_Rgba`, `Premultiplied_Rgba`, `Srgba8` (composited in linear light) and `Linear_Rgba` over an opaque `Linear_Rgb`. `luminance` is WCAG relative luminance and `contrast_ratio` the WCAG 2 ratio from 1 to 21.

The linear, premultiplied and Oklab types have `+`, `-` and `* float32`, so [Ease](ease.md) can animate them, and `Srgb8`, `Srgba8` and `Linear_Rgba` have `==`.

## Credits

Oklab and Oklch are by Björn Ottosson ([A perceptual color space for image processing](https://bottosson.github.io/posts/oklab/)), whose code is under the MIT License in `stdlib/Extensions/Color/LICENSE-oklab`. The spaces and conversions follow CSS Color Module Level 4. `tests/css-color.jai` translates cases from web-platform-tests (BSD 3-Clause, `tests/LICENSE-web-platform-tests`) and the CSS Color 4 sample code (W3C Software and Document License, `tests/LICENSE-w3c-css-color`); see [Third-party material](../third-party.md).
