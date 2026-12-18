// Colors for games and graphics: typed color spaces, exact sRGB conversion, perceptual mixing and
// alpha compositing.
//
// ```jai
// #import "Extensions/Color";
//
// // Hex codes are sRGB bytes. Mix them the way light mixes: convert, blend, convert back.
// sky, ok := from_hex("#87ceeb");
// assert(ok);
// sunset := from_hex(0xff8800ff);
// halfway := mix_oklab(sky, sunset, 0.5);
// assert(halfway.a == 255);
// ```
//
// ## Why there are many color types
//
// A color is three numbers, but the numbers mean different things in different spaces, and a
// program that mixes them up draws the wrong color without any error. Every space here is its own
// struct, so passing the wrong one is a compile error:
//
// | Type | Channels | What it is for |
// | --- | --- | --- |
// | [Srgb8], [Srgba8] | `u8` each | What image files, hex codes and color pickers hold. Storage and input. |
// | [Linear_Rgb], [Linear_Rgba] = [Color] | `float32`, 0..1 | Light intensity. All blending and lighting math. [Color] is the default. |
// | [Premultiplied_Rgba] | `float32`, linear | Linear color already multiplied by its alpha. Compositing and GPU blending. |
// | [Oklab], [Oklch] | `float32` | Perceptual space: equal steps look equal. Gradients, palettes, lighten and darken. |
// | [Hsv], [Hsl] | `float32`, hue in degrees | Color pickers and hand-tuned variations. |
//
// ## Linear versus sRGB
//
// The bytes in a PNG are not light intensities. They are encoded with the sRGB curve, which spends
// more codes on dark values because the eye is more sensitive there. The byte 128 is about 21%
// as bright as 255, not 50%.
//
// Averaging, scaling, blurring and blending are only correct on light intensities. Averaging
// black and white bytes gives 128, a gray that is too dark; averaging in linear light gives the
// byte 188. So the working rule is:
//
// 1. Decode with [to_linear] when a color comes in from a file, a hex code or a picker.
// 2. Do all math on [Linear_Rgb] or [Linear_Rgba].
// 3. Encode with [to_srgb8] when it goes out to an image or a hex code.
//
// If you hand floats to a GPU and your swapchain or texture format is `*_SRGB`, the hardware
// does step 3 for you; hand it linear values ([to_linear_floats]). If the format is not sRGB, as
// for a clear color on most desktop surfaces and for `Simp`, it expects the encoded values:
// [to_encoded_floats] gives the bytes over 255 and does not decode them.
//
// ```jai
// // A constant checked while compiling, then the floats a clear color wants.
// SKY :: hex(0xb3e6ffff);
// clear := to_encoded_floats(SKY); // 0.70, 0.90, 1, 1: not light intensity
// assert(clear.w == 1 && to_linear_floats(SKY).x < 0.5);
// ```
//
// ```jai
// black := to_linear(BLACK);
// white := to_linear(WHITE);
//
// naive := (BLACK.r + WHITE.r) / 2; // 127: wrong, too dark
// right := to_srgba8(mix(black, white, 0.5)).r; // 188: half the light
// assert(naive == 127 && right == 188);
// ```
//
// ## When to use Oklab
//
// Mixing in linear RGB is right for light, but it is not what people expect from a gradient: the
// middle of blue to yellow turns gray, and equal steps of "brightness" are uneven. Oklab is a
// space designed so that distance matches perceived difference. Use [mix_oklab] for gradients and
// color ramps. Use [Oklch] (lightness, chroma, hue angle) when you want to change one quality
// while keeping the others: [lighten] and [darken] move the lightness only, so a lightened red
// still looks like the same red.
//
// ## Alpha
//
// A [Linear_Rgba] has "straight" alpha: the color is the color of the surface, and alpha is how
// much of it covers what is behind. That is what files store and what artists edit. Blending
// steps are simpler and filtering is correct with premultiplied alpha, where the color has been
// multiplied by alpha already. Convert with [premultiply] and [unpremultiply]. [over] composites
// with either form. Rule of thumb: store straight, filter and blend premultiplied.
//
// ## Worked example
//
// ```jai
// // A health bar that fades from green to red, with a translucent background.
// health_color :: (fraction: float32) -> Srgba8 {
//     good := to_linear(GREEN);
//     bad := to_linear(RED);
//     return to_srgba8(mix_oklab(bad, good, fraction));
// }
//
// bar := health_color(0.25);
// panel := Srgba8.{ 0, 0, 0, 128 };
// shown := over(bar, panel); // the bar on top of the panel
// assert(shown.a == 255);
// ```
//
// ## Pitfalls
//
// - Do not add, scale or mix [Srgb8] bytes by hand. Use the mix procedures, which convert for you.
// - [Hsv] and [Hsl] are defined on encoded sRGB, so lightening in them shifts the hue you see. Use [Oklch].
// - Colors outside the sRGB gamut, such as a very chromatic [Oklch], have channels below 0 or above 1.
//   [to_srgb8] clips them; [gamut_map] keeps the lightness and hue and reduces the chroma instead.
// - Decoding is exact for all 256 bytes and encoding rounds to the nearest byte, so
//   `to_srgb8(to_linear(c)) == c` for every byte value.
// - Hue is measured in degrees, 0 to 360, in every type that has one.
// - A color with no chroma has no hue: converting to [Oklch] gives hue 0 for it.
//
// ## Where next
//
// [mix], [mix_oklab] and [lighten] for blending, [over] for layers, [luminance] and
// [contrast_ratio] for readable text, [from_hex] and [to_hex] for files and config, [hex] for color
// constants, and [to_encoded_floats] for a clear color or a drawing library. The same
// arithmetic operators exist on the float types, so `Extensions/Ease` can animate them.
//
// Credits: Oklab and Oklch are by Bjorn Ottosson (https://bottosson.github.io/posts/oklab/); his
// published code is under the MIT License, in `LICENSE-oklab` in this folder. The color spaces and
// conversions follow CSS Color Module Level 4 (W3C). Tests translated from it and from
// web-platform-tests carry their licenses in `tests/`.

M :: #import "Math";

// An sRGB color with 8 bits per channel: what image files, hex codes and color pickers hold.
//
// ```jai
// orange := Srgb8.{ 255, 136, 0 };
// assert(orange.g == 136);
// ```
Srgb8 :: struct {
    r: u8;
    g: u8;
    b: u8;
}

// An sRGB color with 8 bits per channel and straight (not premultiplied) alpha, 255 being opaque.
// Write all four channels: `Srgba8.{ 255, 0, 0, 255 }`.
//
// ```jai
// c := Srgba8.{ 255, 0, 0, 255 };
// assert(c.a == 255);
// ```
Srgba8 :: struct {
    r: u8;
    g: u8;
    b: u8;
    a: u8;
}

// Light intensity per channel, 0 to 1, with the sRGB primaries. Do blending and lighting math here.
//
// ```jai
// grey := Linear_Rgb.{ 0.5, 0.5, 0.5 };
// assert(luminance(grey) > 0.49 && luminance(grey) < 0.51);
// ```
Linear_Rgb :: struct {
    r: float32;
    g: float32;
    b: float32;
}

// [Linear_Rgb] with straight alpha: `a` is how much of the surface covers what is behind it, 1 being opaque.
//
// ```jai
// c := Linear_Rgba.{ 1, 0, 0, 1 };
// assert(c.a == 1);
// ```
Linear_Rgba :: struct {
    r: float32;
    g: float32;
    b: float32;
    a: float32;
}

// The default color type: straight alpha, linear float, ready for maths and GPUs. It is
// [Linear_Rgba] by another name, so the two are one type. Decode bytes, hex codes and picker
// values into it with [to_linear]; encode it with [to_srgba8] to store it.
//
// ```jai
// tint: Color = to_linear(hex("#ff8800"));
// assert(tint == Linear_Rgba.{ 1, srgb_decode_u8(0x88), 0, 1 });
// assert(to_hex(to_srgba8(tint)) == "#ff8800ff");
// ```
Color :: Linear_Rgba;

// [Linear_Rgba] whose `r`, `g` and `b` are already multiplied by `a`. Make one with [premultiply].
//
// ```jai
// c := premultiply(Linear_Rgba.{ 1, 0.5, 0, 0.5 });
// assert(c.r == 0.5 && c.g == 0.25 && c.a == 0.5);
// ```
Premultiplied_Rgba :: struct {
    r: float32;
    g: float32;
    b: float32;
    a: float32;
}

// A color in Oklab: `l` is perceived lightness (0 black, 1 white), `a` runs green to red and `b` blue
// to yellow, about -0.4 to 0.4 for colors on screen.
//
// ```jai
// white := to_oklab(LINEAR_WHITE);
// assert(white.l > 0.999 && white.l < 1.001);
// ```
Oklab :: struct {
    l: float32;
    a: float32;
    b: float32;
}

// Oklab in polar form: lightness `l`, chroma `c` (distance from gray, up to about 0.4) and hue `h`
// in degrees. Change `l` to lighten, `c` to saturate, `h` to rotate around the color wheel.
//
// ```jai
// red := to_oklch(to_linear(RED));
// assert(red.h > 28 && red.h < 30);
// ```
Oklch :: struct {
    l: float32;
    c: float32;
    h: float32;
}

// Hue, saturation and value on encoded sRGB: hue in degrees (0 to 360), saturation and value 0 to 1.
//
// ```jai
// assert(to_srgb8(Hsv.{ 120, 1, 1 }) == Srgb8.{ 0, 255, 0 });
// ```
Hsv :: struct {
    h: float32;
    s: float32;
    v: float32;
}

// Hue, saturation and lightness on encoded sRGB: hue in degrees (0 to 360), saturation and lightness 0 to 1.
//
// ```jai
// assert(to_srgb8(Hsl.{ 240, 1, 0.5 }) == Srgb8.{ 0, 0, 255 });
// ```
Hsl :: struct {
    h: float32;
    s: float32;
    l: float32;
}

// Opaque black.
BLACK :: Srgba8.{ 0, 0, 0, 255 };
// Opaque white.
WHITE :: Srgba8.{ 255, 255, 255, 255 };
// Opaque mid gray, the byte 128.
GRAY :: Srgba8.{ 128, 128, 128, 255 };
// Black with no coverage. Premultiplied or not, it contributes nothing when composited.
TRANSPARENT :: Srgba8.{ 0, 0, 0, 0 };
// Opaque sRGB red, `#ff0000`.
RED :: Srgba8.{ 255, 0, 0, 255 };
// Opaque sRGB green, `#00ff00`.
GREEN :: Srgba8.{ 0, 255, 0, 255 };
// Opaque sRGB blue, `#0000ff`.
BLUE :: Srgba8.{ 0, 0, 255, 255 };
// Opaque yellow, `#ffff00`.
YELLOW :: Srgba8.{ 255, 255, 0, 255 };
// Opaque cyan, `#00ffff`.
CYAN :: Srgba8.{ 0, 255, 255, 255 };
// Opaque magenta, `#ff00ff`.
MAGENTA :: Srgba8.{ 255, 0, 255, 255 };

// Opaque black in linear light.
LINEAR_BLACK :: Linear_Rgba.{ 0, 0, 0, 1 };
// Opaque white in linear light.
LINEAR_WHITE :: Linear_Rgba.{ 1, 1, 1, 1 };
// No color and no coverage in linear light.
LINEAR_TRANSPARENT :: Linear_Rgba.{ 0, 0, 0, 0 };

// Transfer functions

// Turns an encoded sRGB channel (0 to 1) into light intensity, with the exact piecewise sRGB curve.
//
// ```jai
// assert(srgb_decode(0) == 0 && srgb_decode(1) == 1);
// assert(srgb_decode(0.5) > 0.21 && srgb_decode(0.5) < 0.22);
// ```
srgb_decode :: (encoded: float32) -> float32 {
    if encoded <= 0.04045 return encoded / 12.92;
    return cast(float32) M.pow((cast(float64) encoded + 0.055) / 1.055, 2.4);
}

// Turns light intensity (0 to 1) into an encoded sRGB channel, the inverse of [srgb_decode].
//
// ```jai
// assert(srgb_encode(0) == 0 && srgb_encode(1) == 1);
// assert(srgb_encode(0.2140) > 0.49 && srgb_encode(0.2140) < 0.51);
// ```
srgb_encode :: (linear: float32) -> float32 {
    if linear <= 0.0031308 return linear * 12.92;
    return cast(float32) (1.055 * M.pow(cast(float64) linear, 1.0 / 2.4) - 0.055);
}

// Decodes one sRGB byte to light intensity with a 256-entry table, much cheaper than [srgb_decode].
//
// ```jai
// assert(srgb_decode_u8(0) == 0 && srgb_decode_u8(255) == 1);
// ```
srgb_decode_u8 :: inline (value: u8) -> float32 {
    return DECODE_TABLE[value];
}

// Encodes light intensity to the nearest sRGB byte. Values below 0 (and NaN) give 0, above 1 give 255.
//
// ```jai
// assert(srgb_encode_u8(0.5) == 188);
// assert(srgb_encode_u8(2) == 255 && srgb_encode_u8(-1) == 0);
// ```
srgb_encode_u8 :: (linear: float32) -> u8 {
    if M.isnan(linear) || linear <= 0 return 0;
    if linear >= 1 return 255;

    encoded: float64;
    if linear <= 0.0031308 encoded = cast(float64) linear * 12.92;
    else encoded = 1.055 * M.pow(cast(float64) linear, 1.0 / 2.4) - 0.055;

    return cast(u8) (encoded * 255 + 0.5);
}

// Conversions. `to_linear` always gives linear light; `to_srgb8` and `to_srgba8` encode with clipping.

// Decodes sRGB bytes to [Linear_Rgb].
//
// ```jai
// c := to_linear(Srgb8.{ 255, 255, 255 });
// assert(c.r == 1 && c.g == 1 && c.b == 1);
// ```
to_linear :: (c: Srgb8) -> Linear_Rgb {
    return .{ srgb_decode_u8(c.r), srgb_decode_u8(c.g), srgb_decode_u8(c.b) };
}

// Decodes sRGB bytes to [Linear_Rgba]; alpha is divided by 255 and not decoded.
//
// ```jai
// c := to_linear(Srgba8.{ 0, 0, 0, 255 });
// assert(c.a == 1);
// ```
to_linear :: (c: Srgba8) -> Linear_Rgba {
    return .{ srgb_decode_u8(c.r), srgb_decode_u8(c.g), srgb_decode_u8(c.b), cast(float32) c.a / 255 };
}

// Converts Oklab to linear sRGB. Colors outside the sRGB gamut give channels below 0 or above 1.
//
// ```jai
// c := to_linear(Oklab.{ 1, 0, 0 });
// assert(c.r > 0.999 && c.r < 1.001);
// ```
to_linear :: (c: Oklab) -> Linear_Rgb {
    lightness := cast(float64) c.l;
    a := cast(float64) c.a;
    b := cast(float64) c.b;

    l_ := lightness + 0.3963377774 * a + 0.2158037573 * b;
    m_ := lightness - 0.1055613458 * a - 0.0638541728 * b;
    s_ := lightness - 0.0894841775 * a - 1.2914855480 * b;

    l := l_ * l_ * l_;
    m := m_ * m_ * m_;
    s := s_ * s_ * s_;

    return .{
        cast(float32) (4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s),
        cast(float32) (-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s),
        cast(float32) (-0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s),
    };
}

// Converts Oklch to linear sRGB; see the Oklab overload for out-of-gamut colors.
//
// ```jai
// c := to_linear(Oklch.{ 0.5, 0, 0 });
// assert(c.r > 0.12 && c.r < 0.13 && c.r == c.g);
// ```
to_linear :: (c: Oklch) -> Linear_Rgb {
    return to_linear(to_oklab(c));
}

// Converts HSV (on encoded sRGB) to linear sRGB.
//
// ```jai
// c := to_linear(Hsv.{ 0, 1, 1 });
// assert(c.r == 1 && c.g == 0 && c.b == 0);
// ```
to_linear :: (c: Hsv) -> Linear_Rgb {
    return decode_channels(hsv_to_encoded(c));
}

// Converts HSL (on encoded sRGB) to linear sRGB.
//
// ```jai
// c := to_linear(Hsl.{ 0, 0, 1 });
// assert(c.r == 1 && c.g == 1 && c.b == 1);
// ```
to_linear :: (c: Hsl) -> Linear_Rgb {
    return decode_channels(hsl_to_encoded(c));
}

// Encodes linear light to sRGB bytes, rounding to the nearest and clipping to 0..255.
//
// ```jai
// assert(to_srgb8(Linear_Rgb.{ 1, 0, 0 }) == Srgb8.{ 255, 0, 0 });
// ```
to_srgb8 :: (c: Linear_Rgb) -> Srgb8 {
    return .{ srgb_encode_u8(c.r), srgb_encode_u8(c.g), srgb_encode_u8(c.b) };
}

// Encodes Oklab to sRGB bytes, clipping out-of-gamut channels; see [gamut_map] to keep hue instead.
//
// ```jai
// assert(to_srgb8(Oklab.{ 1, 0, 0 }) == Srgb8.{ 255, 255, 255 });
// ```
to_srgb8 :: (c: Oklab) -> Srgb8 {
    return to_srgb8(to_linear(c));
}

// Encodes Oklch to sRGB bytes, clipping out-of-gamut channels; see [gamut_map] to keep hue instead.
//
// ```jai
// assert(to_srgb8(Oklch.{ 0, 0, 0 }) == Srgb8.{ 0, 0, 0 });
// ```
to_srgb8 :: (c: Oklch) -> Srgb8 {
    return to_srgb8(to_linear(c));
}

// Converts HSV to sRGB bytes.
//
// ```jai
// assert(to_srgb8(Hsv.{ 60, 1, 1 }) == Srgb8.{ 255, 255, 0 });
// ```
to_srgb8 :: (c: Hsv) -> Srgb8 {
    e := hsv_to_encoded(c);
    return .{ encode_byte(e[0]), encode_byte(e[1]), encode_byte(e[2]) };
}

// Converts HSL to sRGB bytes.
//
// ```jai
// assert(to_srgb8(Hsl.{ 0, 1, 0.5 }) == Srgb8.{ 255, 0, 0 });
// ```
to_srgb8 :: (c: Hsl) -> Srgb8 {
    e := hsl_to_encoded(c);
    return .{ encode_byte(e[0]), encode_byte(e[1]), encode_byte(e[2]) };
}

// Encodes [Linear_Rgba] to [Srgba8]; alpha is multiplied by 255 and not encoded.
//
// ```jai
// assert(to_srgba8(Linear_Rgba.{ 1, 1, 1, 0.5 }) == Srgba8.{ 255, 255, 255, 128 });
// ```
to_srgba8 :: (c: Linear_Rgba) -> Srgba8 {
    return .{ srgb_encode_u8(c.r), srgb_encode_u8(c.g), srgb_encode_u8(c.b), encode_alpha(c.a) };
}

// Converts linear sRGB to Oklab.
//
// ```jai
// c := to_oklab(Linear_Rgb.{ 0, 0, 0 });
// assert(c.l == 0 && c.a == 0 && c.b == 0);
// ```
to_oklab :: (c: Linear_Rgb) -> Oklab {
    r := cast(float64) c.r;
    g := cast(float64) c.g;
    b := cast(float64) c.b;

    l := cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
    m := cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
    s := cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);

    return .{
        cast(float32) (0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s),
        cast(float32) (1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s),
        cast(float32) (0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s),
    };
}

// Converts [Linear_Rgba] to Oklab and drops alpha.
//
// ```jai
// assert(to_oklab(LINEAR_WHITE).l > 0.999);
// ```
to_oklab :: (c: Linear_Rgba) -> Oklab {
    return to_oklab(without_alpha(c));
}

// Converts sRGB bytes to Oklab.
//
// ```jai
// assert(to_oklab(WHITE).l > 0.999);
// ```
to_oklab :: (c: Srgb8) -> Oklab {
    return to_oklab(to_linear(c));
}

// Converts [Srgba8] to Oklab and drops alpha.
//
// ```jai
// assert(to_oklab(BLACK).l == 0);
// ```
to_oklab :: (c: Srgba8) -> Oklab {
    return to_oklab(to_linear(without_alpha(c)));
}

// Converts Oklch to Oklab.
//
// ```jai
// c := to_oklab(Oklch.{ 0.5, 0.2, 0 });
// assert(c.l == 0.5 && c.b == 0 && c.a > 0.199 && c.a < 0.201);
// ```
to_oklab :: (c: Oklch) -> Oklab {
    radians := c.h * (M.PI / 180);
    return .{ c.l, c.c * M.cos(radians), c.c * M.sin(radians) };
}

// Converts Oklab to polar form. The hue of a color with almost no chroma is 0.
//
// ```jai
// c := to_oklch(Oklab.{ 0.5, 0, 0.2 });
// assert(c.h > 89.9 && c.h < 90.1);
// ```
to_oklch :: (c: Oklab) -> Oklch {
    chroma := M.sqrt(c.a * c.a + c.b * c.b);
    hue: float32;
    if chroma > 0.00002 hue = wrap_degrees(M.atan2(c.b, c.a) * (180 / M.PI));
    return .{ c.l, chroma, hue };
}

// Converts linear sRGB to Oklch.
//
// ```jai
// assert(to_oklch(Linear_Rgb.{ 0, 0, 0 }).l == 0);
// ```
to_oklch :: (c: Linear_Rgb) -> Oklch {
    return to_oklch(to_oklab(c));
}

// Converts [Linear_Rgba] to Oklch and drops alpha.
//
// ```jai
// assert(to_oklch(LINEAR_WHITE).l > 0.999);
// ```
to_oklch :: (c: Linear_Rgba) -> Oklch {
    return to_oklch(to_oklab(c));
}

// Converts [Srgba8] to Oklch and drops alpha.
//
// ```jai
// assert(to_oklch(WHITE).c < 0.0001);
// ```
to_oklch :: (c: Srgba8) -> Oklch {
    return to_oklch(to_oklab(c));
}

// Converts sRGB bytes to Oklch.
//
// ```jai
// assert(to_oklch(Srgb8.{ 255, 255, 255 }).c < 0.0001);
// ```
to_oklch :: (c: Srgb8) -> Oklch {
    return to_oklch(to_oklab(c));
}

// Converts linear sRGB to HSV on encoded sRGB. Gray has hue 0.
//
// ```jai
// c := to_hsv(to_linear(Srgb8.{ 0, 255, 0 }));
// assert(c.h == 120 && c.s == 1 && c.v == 1);
// ```
to_hsv :: (c: Linear_Rgb) -> Hsv {
    return encoded_to_hsv(encode_channels(c));
}

// Converts sRGB bytes to HSV.
//
// ```jai
// assert(to_hsv(Srgb8.{ 255, 0, 0 }).h == 0);
// ```
to_hsv :: (c: Srgb8) -> Hsv {
    return encoded_to_hsv(.[cast(float32) c.r / 255, cast(float32) c.g / 255, cast(float32) c.b / 255]);
}

// Converts HSL to HSV.
//
// ```jai
// c := to_hsv(Hsl.{ 0, 1, 0.5 });
// assert(c.s == 1 && c.v == 1);
// ```
to_hsv :: (c: Hsl) -> Hsv {
    value := c.l + c.s * min_of(c.l, 1 - c.l);
    saturation: float32;
    if value != 0 saturation = 2 * (1 - c.l / value);
    return .{ c.h, saturation, value };
}

// Converts linear sRGB to HSL on encoded sRGB. Gray has hue 0.
//
// ```jai
// c := to_hsl(to_linear(Srgb8.{ 0, 0, 255 }));
// assert(c.h == 240 && c.s == 1 && c.l == 0.5);
// ```
to_hsl :: (c: Linear_Rgb) -> Hsl {
    return encoded_to_hsl(encode_channels(c));
}

// Converts sRGB bytes to HSL.
//
// ```jai
// assert(to_hsl(Srgb8.{ 255, 255, 255 }).l == 1);
// ```
to_hsl :: (c: Srgb8) -> Hsl {
    return encoded_to_hsl(.[cast(float32) c.r / 255, cast(float32) c.g / 255, cast(float32) c.b / 255]);
}

// Converts HSV to HSL.
//
// ```jai
// c := to_hsl(Hsv.{ 0, 1, 1 });
// assert(c.s == 1 && c.l == 0.5);
// ```
to_hsl :: (c: Hsv) -> Hsl {
    lightness := c.v * (1 - c.s / 2);
    saturation: float32;
    if lightness != 0 && lightness != 1 saturation = (c.v - lightness) / min_of(lightness, 1 - lightness);
    return .{ c.h, saturation, lightness };
}

// Adds an alpha channel; 255 (opaque) unless given.
//
// ```jai
// assert(with_alpha(Srgb8.{ 255, 0, 0 }, 128).a == 128);
// ```
with_alpha :: (c: Srgb8, alpha: u8 = 255) -> Srgba8 {
    return .{ c.r, c.g, c.b, alpha };
}

// Adds an alpha channel; 1 (opaque) unless given.
//
// ```jai
// assert(with_alpha(Linear_Rgb.{ 1, 0, 0 }, 0.5).a == 0.5);
// ```
with_alpha :: (c: Linear_Rgb, alpha: float32 = 1) -> Linear_Rgba {
    return .{ c.r, c.g, c.b, alpha };
}

// Drops the alpha channel.
//
// ```jai
// assert(without_alpha(RED) == Srgb8.{ 255, 0, 0 });
// ```
without_alpha :: (c: Srgba8) -> Srgb8 {
    return .{ c.r, c.g, c.b };
}

// Drops the alpha channel.
//
// ```jai
// assert(without_alpha(Linear_Rgba.{ 1, 0, 0, 0.5 }).r == 1);
// ```
without_alpha :: (c: Linear_Rgba) -> Linear_Rgb {
    return .{ c.r, c.g, c.b };
}

// Clips each channel to 0..1. Use it after arithmetic that can leave the range.
//
// ```jai
// c := clamp_rgb(Linear_Rgb.{ 1.5, -0.5, 0.25 });
// assert(c.r == 1 && c.g == 0 && c.b == 0.25);
// ```
clamp_rgb :: (c: Linear_Rgb) -> Linear_Rgb {
    return .{ clamp01(c.r), clamp01(c.g), clamp01(c.b) };
}

// True when every channel is within 0..1 (plus a small tolerance), so the color is displayable in sRGB.
//
// ```jai
// assert(in_gamut(to_linear(Oklch.{ 0.7, 0.1, 40 })));
// assert(!in_gamut(to_linear(Oklch.{ 0.7, 0.4, 40 })));
// ```
in_gamut :: (c: Linear_Rgb, tolerance: float32 = 0.00001) -> bool {
    return c.r >= -tolerance && c.r <= 1 + tolerance
        && c.g >= -tolerance && c.g <= 1 + tolerance
        && c.b >= -tolerance && c.b <= 1 + tolerance;
}

// Converts an Oklch color to linear sRGB that fits the screen, keeping its lightness and hue and
// reducing the chroma as far as needed. A plain clip changes the hue; this does not.
//
// ```jai
// vivid := Oklch.{ 0.7, 0.4, 40 };
// assert(in_gamut(gamut_map(vivid)));
// ```
gamut_map :: (c: Oklch) -> Linear_Rgb {
    if c.l >= 1 return .{ 1, 1, 1 };
    if c.l <= 0 return .{ 0, 0, 0 };

    inside := to_linear(c);
    if in_gamut(inside) return clamp_rgb(inside);

    low: float32 = 0;
    high := c.c;

    for 0..19 {
        middle := (low + high) / 2;
        if in_gamut(to_linear(Oklch.{ c.l, middle, c.h })) low = middle;
        else high = middle;
    }

    return clamp_rgb(to_linear(Oklch.{ c.l, low, c.h }));
}

// Hex codes

// Reads `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa` (the `#` is optional, either case of digit).
// Returns the color and whether the text was valid; without alpha digits the color is opaque.
//
// ```jai
// c, ok := from_hex("#ff8800");
// assert(ok && c == Srgba8.{ 255, 136, 0, 255 });
// short, ok_short := from_hex("#f80"); // each digit is doubled: #ff8800
// assert(ok_short && short == c);
// _, nope := from_hex("orange");
// assert(!nope);
// ```
from_hex :: (text: string) -> Srgba8, bool {
    digits := text;
    if digits.count > 0 && digits[0] == #char "#" {
        digits.data += 1;
        digits.count -= 1;
    }

    if digits.count != 3 && digits.count != 4 && digits.count != 6 && digits.count != 8 return .{}, false;

    values: [8] u8;

    for 0..digits.count - 1 {
        d := Text.hex_digit(digits[it]);
        if d < 0 return .{}, false;
        values[it] = cast(u8) d;
    }

    if digits.count <= 4 {
        alpha: u8 = 255;
        if digits.count == 4 alpha = values[3] * 17;
        return .{ values[0] * 17, values[1] * 17, values[2] * 17, alpha }, true;
    }

    alpha: u8 = 255;
    if digits.count == 8 alpha = values[6] * 16 + values[7];

    return .{ values[0] * 16 + values[1], values[2] * 16 + values[3], values[4] * 16 + values[5], alpha }, true;
}

// Unpacks `0xRRGGBBAA`.
//
// ```jai
// assert(from_hex(0xff8800ff) == Srgba8.{ 255, 136, 0, 255 });
// ```
from_hex :: (packed: u32) -> Srgba8 {
    return .{ cast,trunc(u8) (packed >> 24), cast,trunc(u8) (packed >> 16), cast,trunc(u8) (packed >> 8), cast,trunc(u8) packed };
}

// Unpacks `0xRRGGBB` as an opaque color.
//
// ```jai
// assert(from_hex_rgb(0x87ceeb) == Srgb8.{ 135, 206, 235 });
// ```
from_hex_rgb :: (packed: u32) -> Srgb8 {
    return .{ cast,trunc(u8) (packed >> 16), cast,trunc(u8) (packed >> 8), cast,trunc(u8) packed };
}

// Packs to `0xRRGGBBAA`, the inverse of the integer [from_hex].
//
// ```jai
// assert(to_hex_value(Srgba8.{ 255, 136, 0, 255 }) == 0xff8800ff);
// ```
to_hex_value :: (c: Srgba8) -> u32 {
    r: u32 = c.r;
    g: u32 = c.g;
    b: u32 = c.b;
    a: u32 = c.a;

    return (r << 24) | (g << 16) | (b << 8) | a;
}

// Returns owned lowercase text `#rrggbb`, allocated with `allocator`.
//
// ```jai
// text := to_hex(Srgb8.{ 255, 136, 0 });
// defer free(text);
// assert(text == "#ff8800");
// ```
to_hex :: (c: Srgb8, allocator := context.allocator) -> string {
    push_allocator(allocator);
    text := alloc_string(7);
    write_hex(text.data, .[c.r, c.g, c.b]);
    return text;
}

// Returns owned lowercase text `#rrggbbaa`, allocated with `allocator`. The alpha digits are always written.
//
// ```jai
// text := to_hex(Srgba8.{ 255, 136, 0, 128 });
// defer free(text);
// assert(text == "#ff880080");
// ```
to_hex :: (c: Srgba8, allocator := context.allocator) -> string {
    push_allocator(allocator);
    text := alloc_string(9);
    write_hex(text.data, .[c.r, c.g, c.b, c.a]);
    return text;
}

// A color constant written as hex and checked while compiling. The argument must be known at compile
// time, so `SKY :: hex(0xb3e6ffff);` makes a constant and a typo in the text form is a compile error.
// `0xRRGGBBAA` has all four channels, and the text forms are those of [from_hex].
//
// ```jai
// SKY :: hex(0xb3e6ffff);
// ORANGE :: hex("#ff8800");
// assert(SKY == Srgba8.{ 179, 230, 255, 255 } && ORANGE == Srgba8.{ 255, 136, 0, 255 });
// ```
hex :: ($packed: u32) -> Srgba8 {
    return from_hex(packed);
}

// [hex] from text: `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa`. Text that is not a color does not compile.
//
// ```jai
// assert(hex("#f80") == Srgba8.{ 255, 136, 0, 255 } && hex("#00000080").a == 128);
// ```
hex :: ($text: string) -> Srgba8 #modify {
    _, ok := from_hex(text);
    return ok, tprint("Color: `%` is not a hex color; write #rgb, #rgba, #rrggbb or #rrggbbaa", text);
} {
    c, _ := from_hex(text);
    return c;
}

// Floats

// The channels of `c` as floats in 0 to 1, still sRGB-encoded: each byte divided by 255. It is
// the form a clear color or a swapchain that is not sRGB expects (`Simp`, WebGPU with a `bgra8unorm`
// surface), and what a color picker shows. It is not light intensity, so do not blend or light these
// floats; for that use [to_linear_floats] or [to_linear].
//
// ```jai
// v := to_encoded_floats(Srgba8.{ 255, 0, 51, 255 });
// assert(v.x == 1 && v.y == 0 && v.z == 0.2 && v.w == 1);
// ```
to_encoded_floats :: (c: Srgba8) -> Lin.Vec4 {
    return .{ cast(float32) c.r / 255, cast(float32) c.g / 255, cast(float32) c.b / 255, cast(float32) c.a / 255 };
}

// The channels of an opaque `c` as sRGB-encoded floats in 0 to 1: each byte divided by 255.
//
// ```jai
// v := to_encoded_floats(Srgb8.{ 0, 255, 0 });
// assert(v.x == 0 && v.y == 1 && v.z == 0);
// ```
to_encoded_floats :: (c: Srgb8) -> Lin.Vec3 {
    return .{ cast(float32) c.r / 255, cast(float32) c.g / 255, cast(float32) c.b / 255 };
}

// The light intensity of `c` as floats: the color channels decoded from sRGB, alpha divided by 255.
// Hand these to a GPU whose target format is `*_SRGB`, which encodes them again on write.
//
// ```jai
// v := to_linear_floats(Srgba8.{ 255, 255, 255, 128 });
// assert(v.x == 1 && v.w > 0.5 && v.w < 0.51);
// assert(to_linear_floats(Srgba8.{ 128, 128, 128, 255 }).x < 0.22);
// ```
to_linear_floats :: (c: Srgba8) -> Lin.Vec4 {
    l := to_linear(c);
    return .{ l.r, l.g, l.b, l.a };
}

// The light intensity of an opaque `c` as floats.
//
// ```jai
// v := to_linear_floats(Srgb8.{ 255, 0, 0 });
// assert(v.x == 1 && v.y == 0 && v.z == 0);
// ```
to_linear_floats :: (c: Srgb8) -> Lin.Vec3 {
    l := to_linear(c);
    return .{ l.r, l.g, l.b };
}

// The channels of `c` sRGB-encoded, as floats: what a target that is not `*_SRGB` expects. Alpha
// is unchanged. Nothing is rounded to bytes or clipped, so values blended or filtered afterwards
// lose no precision.
//
// ```jai
// v := to_encoded_floats(Linear_Rgba.{ 1, 0.5, 0, 0.25 });
// assert(v.x == 1 && v.y > 0.73 && v.y < 0.74 && v.z == 0 && v.w == 0.25);
// ```
to_encoded_floats :: (c: Linear_Rgba) -> Lin.Vec4 {
    return .{ srgb_encode(c.r), srgb_encode(c.g), srgb_encode(c.b), c.a };
}

// The channels of `c` as floats, unchanged: what a `*_SRGB` target expects, since it encodes on write.
//
// ```jai
// v := to_linear_floats(Linear_Rgba.{ 1, 0.5, 0, 0.25 });
// assert(v.x == 1 && v.y == 0.5 && v.w == 0.25);
// ```
to_linear_floats :: (c: Linear_Rgba) -> Lin.Vec4 {
    return .{ c.r, c.g, c.b, c.a };
}

// The bytes for sRGB-encoded floats in 0 to 1, the inverse of [to_encoded_floats]. Each channel is
// rounded to the nearest byte and clipped, and NaN gives 0.
//
// ```jai
// #import "Extensions/Linear";
// assert(from_encoded_floats(Vec4.{ 1, 0, 0.2, 2 }) == Srgba8.{ 255, 0, 51, 255 });
// ```
from_encoded_floats :: (v: Lin.Vec4) -> Srgba8 {
    return .{ encode_byte(v.x), encode_byte(v.y), encode_byte(v.z), encode_byte(v.w) };
}

// The opaque bytes for sRGB-encoded floats in 0 to 1.
//
// ```jai
// #import "Extensions/Linear";
// assert(from_encoded_floats(Vec3.{ 0, 0.5, 1 }) == Srgb8.{ 0, 128, 255 });
// ```
from_encoded_floats :: (v: Lin.Vec3) -> Srgb8 {
    return .{ encode_byte(v.x), encode_byte(v.y), encode_byte(v.z) };
}

// Alpha

// Multiplies the color channels by alpha.
//
// ```jai
// c := premultiply(Linear_Rgba.{ 1, 1, 1, 0.25 });
// assert(c.r == 0.25 && c.a == 0.25);
// ```
premultiply :: (c: Linear_Rgba) -> Premultiplied_Rgba {
    return .{ c.r * c.a, c.g * c.a, c.b * c.a, c.a };
}

// Divides the color channels by alpha. Zero alpha gives transparent black, since the color is lost.
//
// ```jai
// c := unpremultiply(Premultiplied_Rgba.{ 0.25, 0.25, 0.25, 0.5 });
// assert(c.r == 0.5 && c.a == 0.5);
// ```
unpremultiply :: (c: Premultiplied_Rgba) -> Linear_Rgba {
    if c.a <= 0 return .{ 0, 0, 0, 0 };
    return .{ c.r / c.a, c.g / c.a, c.b / c.a, c.a };
}

// Puts `source` over `backdrop` (the Porter-Duff "over" operator), in linear light with straight alpha.
//
// ```jai
// half_white := Linear_Rgba.{ 1, 1, 1, 0.5 };
// c := over(half_white, LINEAR_BLACK);
// assert(c.r == 0.5 && c.a == 1);
// ```
over :: (source: Linear_Rgba, backdrop: Linear_Rgba) -> Linear_Rgba {
    return unpremultiply(over(premultiply(source), premultiply(backdrop)));
}

// Puts `source` over `backdrop`, both premultiplied. This is one multiply-add per channel.
//
// ```jai
// s := premultiply(Linear_Rgba.{ 1, 0, 0, 0.5 });
// c := over(s, premultiply(LINEAR_WHITE));
// assert(c.r == 1 && c.g == 0.5 && c.a == 1);
// ```
over :: (source: Premultiplied_Rgba, backdrop: Premultiplied_Rgba) -> Premultiplied_Rgba {
    keep := 1 - source.a;
    return .{ source.r + backdrop.r * keep, source.g + backdrop.g * keep, source.b + backdrop.b * keep, source.a + backdrop.a * keep };
}

// Puts `source` over a fully opaque backdrop, giving an opaque color.
//
// ```jai
// c := over(Linear_Rgba.{ 1, 1, 1, 0.5 }, Linear_Rgb.{ 0, 0, 0 });
// assert(c.g == 0.5);
// ```
over :: (source: Linear_Rgba, backdrop: Linear_Rgb) -> Linear_Rgb {
    keep := 1 - source.a;
    return .{ source.r * source.a + backdrop.r * keep, source.g * source.a + backdrop.g * keep, source.b * source.a + backdrop.b * keep };
}

// Composites sRGB bytes in linear light, so a 50% white over black is the byte 188, not 128.
//
// ```jai
// assert(over(Srgba8.{ 255, 255, 255, 128 }, BLACK) == Srgba8.{ 188, 188, 188, 255 });
// ```
over :: (source: Srgba8, backdrop: Srgba8) -> Srgba8 {
    return to_srgba8(over(to_linear(source), to_linear(backdrop)));
}

// Mixing

// Blends two colors in linear light, `t` 0 giving `a` and 1 giving `b`; `t` is not clamped.
//
// ```jai
// mid := mix(Linear_Rgb.{ 0, 0, 0 }, Linear_Rgb.{ 1, 1, 1 }, 0.5);
// assert(mid.r == 0.5);
// ```
mix :: (a: Linear_Rgb, b: Linear_Rgb, t: float32) -> Linear_Rgb {
    return .{ a.r + (b.r - a.r) * t, a.g + (b.g - a.g) * t, a.b + (b.b - a.b) * t };
}

// Blends two colors with straight alpha in linear light. The blend is done premultiplied, so a
// transparent color's hidden color does not tint the result.
//
// ```jai
// c := mix(LINEAR_TRANSPARENT, Linear_Rgba.{ 1, 0, 0, 1 }, 0.5);
// assert(c.r == 1 && c.a == 0.5);
// ```
mix :: (a: Linear_Rgba, b: Linear_Rgba, t: float32) -> Linear_Rgba {
    return unpremultiply(mix(premultiply(a), premultiply(b), t));
}

// Blends two premultiplied colors in linear light.
//
// ```jai
// c := mix(Premultiplied_Rgba.{}, Premultiplied_Rgba.{ 1, 1, 1, 1 }, 0.25);
// assert(c.a == 0.25);
// ```
mix :: (a: Premultiplied_Rgba, b: Premultiplied_Rgba, t: float32) -> Premultiplied_Rgba {
    return .{ a.r + (b.r - a.r) * t, a.g + (b.g - a.g) * t, a.b + (b.b - a.b) * t, a.a + (b.a - a.a) * t };
}

// Blends two sRGB colors in linear light (the physically right average) and returns bytes.
//
// ```jai
// assert(mix(Srgb8.{ 0, 0, 0 }, Srgb8.{ 255, 255, 255 }, 0.5) == Srgb8.{ 188, 188, 188 });
// ```
mix :: (a: Srgb8, b: Srgb8, t: float32) -> Srgb8 {
    return to_srgb8(mix(to_linear(a), to_linear(b), t));
}

// Blends two sRGBA colors in linear light and returns bytes; see the [Linear_Rgba] overload for alpha.
//
// ```jai
// c := mix(BLACK, WHITE, 0.5);
// assert(c == Srgba8.{ 188, 188, 188, 255 });
// ```
mix :: (a: Srgba8, b: Srgba8, t: float32) -> Srgba8 {
    return to_srgba8(mix(to_linear(a), to_linear(b), t));
}

// Blends two Oklab colors component by component.
//
// ```jai
// c := mix(Oklab.{ 0, 0, 0 }, Oklab.{ 1, 0.2, 0 }, 0.5);
// assert(c.l == 0.5 && c.a == 0.1);
// ```
mix :: (a: Oklab, b: Oklab, t: float32) -> Oklab {
    return .{ a.l + (b.l - a.l) * t, a.a + (b.a - a.a) * t, a.b + (b.b - a.b) * t };
}

// Blends two Oklch colors, turning the hue the short way around the color wheel. A color with no
// chroma takes the hue of the other, so fading to gray does not swing through other hues. When
// both have none, their hues are mixed as they are.
//
// ```jai
// c := mix(Oklch.{ 0.5, 0.1, 350 }, Oklch.{ 0.5, 0.1, 10 }, 0.5);
// assert(c.h == 0); // through 0 degrees, not through 180
// ```
mix :: (a: Oklch, b: Oklch, t: float32) -> Oklch {
    hue_a := a.h;
    hue_b := b.h;
    a_gray := a.c <= 0.00002;
    b_gray := b.c <= 0.00002;

    if a_gray && !b_gray hue_a = hue_b;
    else if b_gray && !a_gray hue_b = hue_a;

    delta := wrap_degrees(hue_b - hue_a + 180) - 180;

    return .{ a.l + (b.l - a.l) * t, a.c + (b.c - a.c) * t, wrap_degrees(hue_a + delta * t) };
}

// Blends two colors in Oklab, so the middle of a gradient looks halfway between its ends.
//
// ```jai
// blue := to_linear(Srgb8.{ 0, 0, 255 });
// yellow := to_linear(Srgb8.{ 255, 255, 0 });
// mid := to_srgb8(mix_oklab(blue, yellow, 0.5));
// assert(mid.r > 100 && mid.r < 200);
// ```
mix_oklab :: (a: Linear_Rgb, b: Linear_Rgb, t: float32) -> Linear_Rgb {
    return to_linear(mix(to_oklab(a), to_oklab(b), t));
}

// Blends two colors with straight alpha in Oklab. Colors are weighted by their alpha, so a
// transparent end does not contribute its hidden color.
//
// ```jai
// c := mix_oklab(LINEAR_TRANSPARENT, Linear_Rgba.{ 1, 0, 0, 1 }, 0.5);
// assert(c.a == 0.5 && c.r > 0.99 && c.r < 1.01);
// ```
mix_oklab :: (a: Linear_Rgba, b: Linear_Rgba, t: float32) -> Linear_Rgba {
    lab_a := to_oklab(a) * a.a;
    lab_b := to_oklab(b) * b.a;
    alpha := a.a + (b.a - a.a) * t;

    if alpha <= 0 return .{ 0, 0, 0, 0 };

    lab := mix(lab_a, lab_b, t) * (1 / alpha);
    rgb := to_linear(lab);

    return .{ rgb.r, rgb.g, rgb.b, alpha };
}

// Blends two sRGB colors in Oklab and returns bytes; out-of-gamut results are clipped.
//
// ```jai
// c := mix_oklab(Srgb8.{ 0, 0, 0 }, Srgb8.{ 255, 255, 255 }, 0.5);
// assert(c.r == c.g && c.g == c.b);
// ```
mix_oklab :: (a: Srgb8, b: Srgb8, t: float32) -> Srgb8 {
    return to_srgb8(mix(to_oklab(a), to_oklab(b), t));
}

// Blends two sRGBA colors in Oklab and returns bytes.
//
// ```jai
// c := mix_oklab(RED, BLUE, 0);
// assert(c == RED);
// ```
mix_oklab :: (a: Srgba8, b: Srgba8, t: float32) -> Srgba8 {
    return to_srgba8(mix_oklab(to_linear(a), to_linear(b), t));
}

// Lightness, luminance and contrast

// Moves the Oklch lightness a fraction `amount` (0 to 1) of the way to white, keeping hue and as much
// chroma as fits the screen.
//
// ```jai
// lighter := lighten(to_linear(Srgb8.{ 200, 40, 40 }), 0.3);
// assert(to_oklab(lighter).l > to_oklab(Srgb8.{ 200, 40, 40 }).l);
// ```
lighten :: (c: Linear_Rgb, amount: float32) -> Linear_Rgb {
    lch := to_oklch(c);
    lch.l += (1 - lch.l) * amount;
    return gamut_map(lch);
}

// Moves the Oklch lightness a fraction `amount` (0 to 1) of the way to black, keeping hue and as much
// chroma as fits the screen.
//
// ```jai
// darker := darken(to_linear(Srgb8.{ 200, 40, 40 }), 0.3);
// assert(to_oklab(darker).l < to_oklab(Srgb8.{ 200, 40, 40 }).l);
// ```
darken :: (c: Linear_Rgb, amount: float32) -> Linear_Rgb {
    lch := to_oklch(c);
    lch.l *= (1 - amount);
    return gamut_map(lch);
}

// [lighten] on sRGB bytes.
//
// ```jai
// assert(lighten(Srgb8.{ 0, 0, 0 }, 1) == Srgb8.{ 255, 255, 255 });
// ```
lighten :: (c: Srgb8, amount: float32) -> Srgb8 {
    return to_srgb8(lighten(to_linear(c), amount));
}

// [darken] on sRGB bytes.
//
// ```jai
// assert(darken(Srgb8.{ 255, 255, 255 }, 1) == Srgb8.{ 0, 0, 0 });
// ```
darken :: (c: Srgb8, amount: float32) -> Srgb8 {
    return to_srgb8(darken(to_linear(c), amount));
}

// [lighten] on sRGBA bytes; alpha is kept.
//
// ```jai
// assert(lighten(Srgba8.{ 0, 0, 0, 77 }, 1).a == 77);
// ```
lighten :: (c: Srgba8, amount: float32) -> Srgba8 {
    return with_alpha(lighten(without_alpha(c), amount), c.a);
}

// [darken] on sRGBA bytes; alpha is kept.
//
// ```jai
// assert(darken(Srgba8.{ 255, 255, 255, 77 }, 1).a == 77);
// ```
darken :: (c: Srgba8, amount: float32) -> Srgba8 {
    return with_alpha(darken(without_alpha(c), amount), c.a);
}

// WCAG relative luminance: the brightness of a color as a number, 0 for black and 1 for white.
//
// ```jai
// assert(luminance(LINEAR_WHITE) == 1 && luminance(LINEAR_BLACK) == 0);
// ```
luminance :: (c: Linear_Rgb) -> float32 {
    return 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b;
}

// [luminance] of a [Linear_Rgba], ignoring alpha.
//
// ```jai
// assert(luminance(LINEAR_WHITE) == 1);
// ```
luminance :: (c: Linear_Rgba) -> float32 {
    return luminance(without_alpha(c));
}

// [luminance] of sRGB bytes.
//
// ```jai
// assert(luminance(WHITE) == 1);
// ```
luminance :: (c: Srgba8) -> float32 {
    return luminance(to_linear(without_alpha(c)));
}

// The WCAG 2 contrast ratio of two colors, from 1 (identical) to 21 (black on white). Body text
// needs at least 4.5, large text 3.
//
// ```jai
// assert(contrast_ratio(Linear_Rgb.{ 0, 0, 0 }, Linear_Rgb.{ 1, 1, 1 }) == 21);
// ```
contrast_ratio :: (a: Linear_Rgb, b: Linear_Rgb) -> float32 {
    la := cast(float64) luminance(a);
    lb := cast(float64) luminance(b);
    if la < lb return cast(float32) ((lb + 0.05) / (la + 0.05));
    return cast(float32) ((la + 0.05) / (lb + 0.05));
}

// [contrast_ratio] of sRGB bytes.
//
// ```jai
// assert(contrast_ratio(BLACK, WHITE) == 21);
// ```
contrast_ratio :: (a: Srgba8, b: Srgba8) -> float32 {
    return contrast_ratio(to_linear(without_alpha(a)), to_linear(without_alpha(b)));
}

// Operators, so colors can be scaled and added (and animated by `Extensions/Ease`).

// Channel-wise sum of linear colors, for accumulating light. The result is not clamped.
operator + :: (a: Linear_Rgb, b: Linear_Rgb) -> Linear_Rgb {
    return .{ a.r + b.r, a.g + b.g, a.b + b.b };
}

// Channel-wise difference of linear colors.
operator - :: (a: Linear_Rgb, b: Linear_Rgb) -> Linear_Rgb {
    return .{ a.r - b.r, a.g - b.g, a.b - b.b };
}

// Scales a linear color's channels, like dimming a light.
operator * :: (a: Linear_Rgb, s: float32) -> Linear_Rgb #symmetric {
    return .{ a.r * s, a.g * s, a.b * s };
}

// Channel-wise sum of straight-alpha colors, alpha included.
operator + :: (a: Linear_Rgba, b: Linear_Rgba) -> Linear_Rgba {
    return .{ a.r + b.r, a.g + b.g, a.b + b.b, a.a + b.a };
}

// Channel-wise difference of straight-alpha colors, alpha included.
operator - :: (a: Linear_Rgba, b: Linear_Rgba) -> Linear_Rgba {
    return .{ a.r - b.r, a.g - b.g, a.b - b.b, a.a - b.a };
}

// Scales every channel, alpha included.
operator * :: (a: Linear_Rgba, s: float32) -> Linear_Rgba #symmetric {
    return .{ a.r * s, a.g * s, a.b * s, a.a * s };
}

// Channel-wise sum of premultiplied colors.
operator + :: (a: Premultiplied_Rgba, b: Premultiplied_Rgba) -> Premultiplied_Rgba {
    return .{ a.r + b.r, a.g + b.g, a.b + b.b, a.a + b.a };
}

// Channel-wise difference of premultiplied colors.
operator - :: (a: Premultiplied_Rgba, b: Premultiplied_Rgba) -> Premultiplied_Rgba {
    return .{ a.r - b.r, a.g - b.g, a.b - b.b, a.a - b.a };
}

// Scales every channel of a premultiplied color; the result stays premultiplied.
operator * :: (a: Premultiplied_Rgba, s: float32) -> Premultiplied_Rgba #symmetric {
    return .{ a.r * s, a.g * s, a.b * s, a.a * s };
}

// Component-wise sum of Oklab colors.
operator + :: (a: Oklab, b: Oklab) -> Oklab {
    return .{ a.l + b.l, a.a + b.a, a.b + b.b };
}

// Component-wise difference of Oklab colors.
operator - :: (a: Oklab, b: Oklab) -> Oklab {
    return .{ a.l - b.l, a.a - b.a, a.b - b.b };
}

// Scales every component of an Oklab color.
operator * :: (a: Oklab, s: float32) -> Oklab #symmetric {
    return .{ a.l * s, a.a * s, a.b * s };
}

// Compares all three bytes.
operator == :: (a: Srgb8, b: Srgb8) -> bool {
    return a.r == b.r && a.g == b.g && a.b == b.b;
}

// Compares all four bytes.
operator == :: (a: Srgba8, b: Srgba8) -> bool {
    return a.r == b.r && a.g == b.g && a.b == b.b && a.a == b.a;
}

// Compares all four channels exactly.
operator == :: (a: Linear_Rgba, b: Linear_Rgba) -> bool {
    return a.r == b.r && a.g == b.g && a.b == b.b && a.a == b.a;
}

#scope_module
#import "Basic";
Text :: #import "Extensions/Text";
Lin :: #import "Extensions/Linear";

DECODE_TABLE :: #run make_decode_table();

make_decode_table :: () -> [256] float32 {
    table: [256] float32;
    for 0..255 table[it] = srgb_decode(cast(float32) it / 255);
    return table;
}

clamp01 :: (x: float32) -> float32 {
    if M.isnan(x) return 0;
    return clamp(x, 0, 1);
}

min_of :: (a: float32, b: float32) -> float32 {
    if a < b return a;
    return b;
}

max_of :: (a: float32, b: float32) -> float32 {
    if a > b return a;
    return b;
}

// The cube root, for negative numbers too.
cbrt :: (x: float64) -> float64 {
    if x == 0 return 0;
    magnitude := M.pow(M.abs(x), 1.0 / 3.0);
    if x < 0 return -magnitude;
    return magnitude;
}

wrap_degrees :: (h: float32) -> float32 {
    wrapped := h - 360 * M.floor(h / 360);
    if wrapped >= 360 return 0;
    return wrapped;
}

encode_byte :: (x: float32) -> u8 {
    return cast(u8) (clamp01(x) * 255 + 0.5);
}

encode_alpha :: (a: float32) -> u8 {
    return encode_byte(a);
}

decode_channels :: (e: [3] float32) -> Linear_Rgb {
    return .{ srgb_decode(e[0]), srgb_decode(e[1]), srgb_decode(e[2]) };
}

encode_channels :: (c: Linear_Rgb) -> [3] float32 {
    return .[srgb_encode(clamp01(c.r)), srgb_encode(clamp01(c.g)), srgb_encode(clamp01(c.b))];
}

hsv_to_encoded :: (c: Hsv) -> [3] float32 {
    result: [3] float32;

    for n: 0..2 {
        k := wrap_sextant(cast(float32) (5 - n * 2) + c.h / 60);
        result[n] = c.v - c.v * c.s * clamp(min_of(k, 4 - k), 0, 1);
    }

    return result;
}

hsl_to_encoded :: (c: Hsl) -> [3] float32 {
    result: [3] float32;
    chroma := c.s * min_of(c.l, 1 - c.l);

    for n: 0..2 {
        k := wrap_twelfth(cast(float32) HSL_PHASE[n] + c.h / 30);
        result[n] = c.l - chroma * clamp(min_of(k - 3, 9 - k), -1, 1);
    }

    return result;
}

HSL_PHASE :: int.[0, 8, 4];

wrap_sextant :: (k: float32) -> float32 {
    return k - 6 * M.floor(k / 6);
}

wrap_twelfth :: (k: float32) -> float32 {
    return k - 12 * M.floor(k / 12);
}

encoded_to_hsv :: (e: [3] float32) -> Hsv {
    high := max_of(e[0], max_of(e[1], e[2]));
    low := min_of(e[0], min_of(e[1], e[2]));
    delta := high - low;
    saturation: float32;

    if high != 0 saturation = delta / high;

    return .{ hue_of(e, delta), saturation, high };
}

encoded_to_hsl :: (e: [3] float32) -> Hsl {
    high := max_of(e[0], max_of(e[1], e[2]));
    low := min_of(e[0], min_of(e[1], e[2]));
    delta := high - low;
    lightness := (high + low) / 2;
    saturation: float32;

    if lightness != 0 && lightness != 1 saturation = (high - lightness) / min_of(lightness, 1 - lightness);

    return .{ hue_of(e, delta), saturation, lightness };
}

hue_of :: (e: [3] float32, delta: float32) -> float32 {
    if delta <= 0 return 0;

    hue: float32;
    if e[0] >= e[1] && e[0] >= e[2] hue = (e[1] - e[2]) / delta;
    else if e[1] >= e[2] hue = (e[2] - e[0]) / delta + 2;
    else hue = (e[0] - e[1]) / delta + 4;

    return wrap_degrees(hue * 60);
}

write_hex :: (out: *u8, bytes: [] u8) {
    digits := "0123456789abcdef";

    out[0] = #char "#";

    for bytes {
        out[1 + it_index * 2] = digits[it >> 4];
        out[2 + it_index * 2] = digits[it & 15];
    }
}
