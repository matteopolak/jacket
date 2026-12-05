#import "Basic";
#import "Math";

// How `generate_color_samples` blends: the `color_space` the blend happens in (`.RGB`, `.HSV` or `.OKLAB`), the `geometry` that shapes the blend between two keys (`.LINEAR`, `.QUADRIC` for an ease in and out, `.HERMITE` for a smoothstep) and `wrapping`, which blends the last key into the first across the seam instead of holding the end colors. The default value is RGB, linear, not wrapping.
//
// ```jai
// settings := Interpolation.{ .OKLAB, .HERMITE, true };
// assert(settings.color_space == .OKLAB && settings.wrapping);
// assert(Interpolation.{}.geometry == .LINEAR && !Interpolation.{}.wrapping);
// ```
Interpolation :: struct {
    color_space: enum u8 {
        RGB :: 0;
        HSV :: 1;
        OKLAB :: 2;
    }
    geometry: enum u8 {
        LINEAR :: 0;
        QUADRIC :: 1;
        HERMITE :: 2;
    }
    wrapping := false;
}

// One key of a gradient: `color_rgb` is a red, green, blue, alpha color with channels in [0, 1] (encoded like an ordinary image color, not linear light) and `t` its position in [0, 1]. A list of keys must be sorted by `t` ascending. Two keys at the same position make a hard step. Alpha is always blended linearly, whatever the color space.
Color_Keyframe :: struct {
    color_rgb: Vector4;
    t: float;
}

// The gamma, 2.2, used to turn the encoded colors of the keys into linear light for blending in the RGB and Oklab spaces and back again. It is a power law, a little different from the piecewise sRGB curve of the `Srgb` module.
GAMMA :: 2.2;

// Raises each component of a `Vector3` to `power`: used to apply and remove `GAMMA`. A negative component with a non-whole power gives NaN.
pow :: inline (a: Vector3, power: float) -> Vector3 {
    return .{ Math.pow(a.x, power), Math.pow(a.y, power), Math.pow(a.z, power) };
}

// Interpolates from `a` to `b` along a smoothstep `3t^2 - 2t^3` of `t`, so the change starts and ends gently. Takes `float` or `Vector3`; `t` is expected in [0, 1] and is not clamped.
//
// ```jai
// assert(hermite(0.0, 10.0, 0.5) == 5);
// assert(hermite(0.0, 10.0, 0.25) == 1.5625);
// ```
hermite :: (a: float, b: float, t: float) -> float {
    return lerp(a, b, t * t * (3 - 2 * t));
}

// Interpolates from `a` to `b` along a smoothstep `3t^2 - 2t^3` of `t`, so the change starts and ends gently. Takes `float` or `Vector3`; `t` is expected in [0, 1] and is not clamped.
//
// ```jai
// assert(hermite(0.0, 10.0, 0.5) == 5);
// assert(hermite(0.0, 10.0, 0.25) == 1.5625);
// ```
hermite :: (a: Vector3, b: Vector3, t: float) -> Vector3 {
    return lerp(a, b, t * t * (3 - 2 * t));
}

// The quadratic ease in and out of `t` in [0, 1]: slow at both ends, 0.5 at the middle, 0 at 0 and 1 at 1. This is the `.QUADRIC` shape.
//
// ```jai
// assert(easeInOutQuad(0) == 0 && easeInOutQuad(1) == 1 && easeInOutQuad(0.5) == 0.5);
// assert(easeInOutQuad(0.25) == 0.125);
// ```
easeInOutQuad :: inline (t: float) -> float {
    if t < 0.5 return 2 * t * t;
    return 1 - square(-2 * t + 2) / 2;
}

// Converts hue in degrees, saturation and value (both in [0, 1]) to red, green, blue. Takes a `Vector3` and returns a `Vector3`, or takes `h, s, v` and returns `r, g, b`. The hue wraps, so -60 and 300 are the same, and a saturation of 0 gives a grey of the given value.
//
// ```jai
// #import "Math";
// assert(hsv_to_rgb(xyz(120, 1, 1)) == xyz(0, 1, 0));
// r, g, b := hsv_to_rgb(0, 0, 0.25);
// assert(r == 0.25 && g == 0.25 && b == 0.25);
// assert(hsv_to_rgb(xyz(-60, 1, 1)) == hsv_to_rgb(xyz(300, 1, 1)));
// ```
// Sources: [@jblow-stream-2022-03-12-ui-situation, 1:55:18], [@jblow-stream-2022-03-12-ui-situation, 2:07:38], [@gmoshkin/dotfiles, jai/fluid.jai:265]
hsv_to_rgb :: (hsv: Vector3) -> Vector3 {
    r, g, b := hsv_to_rgb(hsv.x, hsv.y, hsv.z);
    return .{ r, g, b };
}

// Converts hue in degrees, saturation and value (both in [0, 1]) to red, green, blue. Takes a `Vector3` and returns a `Vector3`, or takes `h, s, v` and returns `r, g, b`. The hue wraps, so -60 and 300 are the same, and a saturation of 0 gives a grey of the given value.
//
// ```jai
// #import "Math";
// assert(hsv_to_rgb(xyz(120, 1, 1)) == xyz(0, 1, 0));
// r, g, b := hsv_to_rgb(0, 0, 0.25);
// assert(r == 0.25 && g == 0.25 && b == 0.25);
// assert(hsv_to_rgb(xyz(-60, 1, 1)) == hsv_to_rgb(xyz(300, 1, 1)));
// ```
// Sources: [@jblow-stream-2022-03-12-ui-situation, 1:55:18], [@jblow-stream-2022-03-12-ui-situation, 2:07:38], [@gmoshkin/dotfiles, jai/fluid.jai:265]
hsv_to_rgb :: (cx: float, cy: float, cz: float) -> (r: float, g: float, b: float) {
    h := fmod_cycling(cx, 360.0) / 60;
    c := cz * cy;
    x := c * (1 - abs(fmod_cycling(h, 2.0) - 1));
    m := cz - c;

    if h < 1 return c + m, x + m, m;
    if h < 2 return x + m, c + m, m;
    if h < 3 return m, c + m, x + m;
    if h < 4 return m, x + m, c + m;
    if h < 5 return x + m, m, c + m;

    return c + m, m, x + m;
}

// Converts a red, green, blue color (channels in [0, 1]) to hue in degrees [0, 360), saturation and value in [0, 1]. Takes a `Vector3` and returns a `Vector3`, or takes `r, g, b` and returns `h, s, v`. Greys (no difference between channels) give hue 0 and black gives saturation 0.
//
// ```jai
// #import "Math";
// assert(rgb_to_hsv(xyz(1, 0, 0)) == xyz(0, 1, 1));
// h, s, v := rgb_to_hsv(0, 0, 0.5);
// assert(h == 240 && s == 1 && v == 0.5);
// assert(rgb_to_hsv(xyz(0.5, 0.5, 0.5)) == xyz(0, 0, 0.5));
// ```
// Sources: [@jblow-stream-2022-03-12-ui-situation, 1:55:18]
rgb_to_hsv :: (rgb: Vector3) -> Vector3 {
    h, s, v := rgb_to_hsv(rgb.x, rgb.y, rgb.z);
    return .{ h, s, v };
}

// Converts a red, green, blue color (channels in [0, 1]) to hue in degrees [0, 360), saturation and value in [0, 1]. Takes a `Vector3` and returns a `Vector3`, or takes `r, g, b` and returns `h, s, v`. Greys (no difference between channels) give hue 0 and black gives saturation 0.
//
// ```jai
// #import "Math";
// assert(rgb_to_hsv(xyz(1, 0, 0)) == xyz(0, 1, 1));
// h, s, v := rgb_to_hsv(0, 0, 0.5);
// assert(h == 240 && s == 1 && v == 0.5);
// assert(rgb_to_hsv(xyz(0.5, 0.5, 0.5)) == xyz(0, 0, 0.5));
// ```
// Sources: [@jblow-stream-2022-03-12-ui-situation, 1:55:18]
rgb_to_hsv :: (r: float, g: float, b: float) -> (h: float, s: float, v: float) {
    v = max(r, max(g, b));
    low := min(r, min(g, b));
    d := v - low;

    h = 0;
    s = 0;
    if v != 0 s = d / v;
    if d == 0 return h, s, v;
    // jailint: allow(float_equality): `v` is one of `r`, `g` and `b`
    if v == r h = 60 * fmod_cycling((g - b) / d, 6.0);
    else if v == g h = 60 * ((b - r) / d + 2); // jailint: allow(float_equality)
    else h = 60 * ((r - g) / d + 4);

    return h, s, v;
}

// Converts a linear-light sRGB color to Oklab: `x` is lightness (0 for black, about 1 for white), `y` and `z` the green-red and blue-yellow axes. The input must be linear, not gamma-encoded; see `Srgb.srgb_to_linear`. The transform runs in `float64` and rounds to `float` at the end.
//
// ```jai
// #import "Math";
// white := linear_srgb_to_oklab(xyz(1, 1, 1));
// assert(abs(white.x - 1) < 0.001 && abs(white.y) < 0.001 && abs(white.z) < 0.001);
// ```
linear_srgb_to_oklab :: (c: Vector3) -> Vector3 {
    r := cast(float64) c.x;
    g := cast(float64) c.y;
    b := cast(float64) c.z;
    l := cube_root(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
    m := cube_root(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
    s := cube_root(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);

    // Retain coefficient precision through both transforms, rounding only the
    // public Vector3 components to their canonical binary32 storage.
    return .{ cast(float) (0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s), cast(float) (1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s), cast(float) (0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s) };
}

// Converts an Oklab color back to linear-light sRGB. Colors outside the sRGB gamut are clamped into [0, 1] per channel (a simple clip, not a gamut mapping), so a round trip of an out-of-gamut Oklab color does not return it.
//
// ```jai
// #import "Math";
// c := oklab_to_linear_srgb(linear_srgb_to_oklab(xyz(0.2, 0.5, 0.8)));
// assert(abs(c.x - 0.2) < 0.001 && abs(c.y - 0.5) < 0.001 && abs(c.z - 0.8) < 0.001);
// ```
oklab_to_linear_srgb :: (c: Vector3) -> Vector3 {
    x := cast(float64) c.x;
    y := cast(float64) c.y;
    z := cast(float64) c.z;
    l := x + 0.3963377774 * y + 0.2158037573 * z;
    l = l * l * l;
    m := x - 0.1055613458 * y - 0.0638541728 * z;
    m = m * m * m;
    s := x - 0.0894841775 * y - 1.291485548 * z;
    s = s * s * s;

    return saturate(xyz(cast(float) (4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s), cast(float) (-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s), cast(float) (-0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s)));
}

// Prepares the key colors for blending in `space`: gamma-decoded to linear light for RGB, Oklab-converted from that for Oklab, and as hue, saturation, value for HSV. Returns one `Vector3` per key (alpha is read from the keys later). The array is allocated with `context.allocator` and the caller frees it with `array_free`.
//
// `generate_color_samples` calls this for you; use it directly with `interpolate_one_sample` to compute single samples.
make_colors :: (sorted: [] *$T/Color_Keyframe, space: type_of(Interpolation.color_space)) -> [] Vector3 {
    r: [] Vector3;
    r.count = sorted.count;
    r.data = cast(*Vector3) alloc(r.count * size_of(Vector3));

    for key, i: sorted {
        c := key.color_rgb.xyz;
        if space == .HSV c = rgb_to_hsv(c);
        else {
            c = pow(c, GAMMA);
            if space == .OKLAB c = linear_srgb_to_oklab(c);
        }

        r[i] = c;
    }

    return r;
}

// Blends one sample at position `t`. `sorted` are the keys (by `t` ascending), `temp_colors` the result of `make_colors` for the same keys and space, and `i0` the index of the last key at or before `t`; use -1 for a `t` before the first key when `wrapping`. Returns the red, green, blue, alpha color, encoded again. With a single key that key's color is returned. Asserts when there are no keys or the two arrays differ in length.
//
// Keys at the same position make a step; outside the keys the nearest key's color holds, with the blend factor clamped to [0, 1].
interpolate_one_sample :: inline (i0: int, t: float, interp: Interpolation, sorted: [] *$T/Color_Keyframe, temp_colors: [] Vector3) -> (rgba: Vector4) {
    assert(sorted.count > 0 && sorted.count == temp_colors.count);

    if sorted.count == 1 {
        c := temp_colors[0];
        if interp.color_space == .HSV c = hsv_to_rgb(c);
        else {
            if interp.color_space == .OKLAB c = oklab_to_linear_srgb(c);
            c = pow(c, 1 / GAMMA);
        }

        return xyzw(c, sorted[0].color_rgb.w);
    }

    n := sorted.count;
    i1 := i0 + 1;
    first := i0;
    last := i1;

    if first < 0 first = n - 1;
    if last >= n last = 0;

    t0 := sorted[first].t;
    t1 := sorted[last].t;

    if i0 < 0 t0 -= 1;
    if i1 >= n t1 += 1;

    denominator := t1 - t0;
    if denominator == 0 denominator = 1;

    // Outside the keys the nearest key's color holds; extrapolating would leave the
    // color range and take roots of negative numbers.
    u := clamp((t - t0) / denominator, 0.0, 1.0);
    if interp.geometry == .QUADRIC u = easeInOutQuad(u);
    else if interp.geometry == .HERMITE u = u * u * (3 - 2 * u);

    a := temp_colors[first];
    b := temp_colors[last];

    if interp.color_space == .HSV {
        delta := fmod_cycling(b.x - a.x + 180, 360.0) - 180;
        b.x = a.x + delta;
    }

    c := lerp(a, b, u);
    if interp.color_space == .HSV c = hsv_to_rgb(c);
    else {
        if interp.color_space == .OKLAB c = oklab_to_linear_srgb(c);
        c = pow(c, 1 / GAMMA);
    }

    return xyzw(c, lerp(sorted[first].color_rgb.w, sorted[last].color_rgb.w, u));
}

// Fills `output_samples` with a gradient through the keys: sample `i` of `n` is at `t = i / (n - 1)`, so the first sample is at 0 and the last at 1. `sorted` must be sorted by `t` ascending. Nothing is written when there are no samples or no keys; a single sample gets the first key's color unchanged; an unsupported color space prints a message to standard error and writes nothing.
//
// The temporary colors are allocated with `context.allocator` and freed before returning; the caller owns `output_samples`.
//
// ```jai
// #import "Math";
// a := Color_Keyframe.{ .{ 1, 0, 0, 1 }, 0 };
// b := Color_Keyframe.{ .{ 0, 0, 1, 0 }, 1 };
// keys: [2] *Color_Keyframe = .[*a, *b];
// samples: [3] Vector4;
// generate_color_samples(keys, .{ .HSV, .LINEAR, false }, samples);
// assert(samples[0] == xyzw(1, 0, 0, 1)); // the key colors
// assert(abs(samples[1].w - 0.5) < 0.0001); // alpha blends linearly
// assert(samples[2].z > 0.99 && samples[2].w == 0);
// ```
generate_color_samples :: (sorted: [] *$T/Color_Keyframe, interp: Interpolation, output_samples: [] Vector4) {
    if output_samples.count == 0 || sorted.count == 0 return;

    if output_samples.count == 1 {
        output_samples[0] = sorted[0].color_rgb;
        return;
    }

    if interp.color_space != .RGB && interp.color_space != .HSV && interp.color_space != .OKLAB {
        print("unsupported color space\n", to_standard_error = true);
        return;
    }

    colors := make_colors(sorted, interp.color_space);

    defer free(colors.data);

    for *sample, i: output_samples {
        t := cast(float) i / cast(float) (output_samples.count - 1);
        sample.* = interpolate_one_sample(segment_index(sorted, t, interp.wrapping), t, interp, sorted, colors);
    }
}

#scope_module

// The `i0` [interpolate_one_sample] is given for time `t`: the last key at or before `t`. With `wrapping`, a time
// before the first key is -1 and one after the last key is the last, both of which blend toward the key on the other
// side of the wrap; without it the last segment is the one between the last two keys, so a time after them holds
// the last key's color. `sorted` is in order of increasing time and not empty.
segment_index :: (sorted: [] *$T/Color_Keyframe, t: float, wrapping: bool) -> int {
    index := 0;

    if wrapping {
        if t < sorted[0].t return -1;

        while index + 1 < sorted.count && sorted[index + 1].t <= t index += 1;
    } else {
        while index + 1 < sorted.count - 1 && sorted[index + 1].t <= t index += 1;
    }

    return index;
}

#scope_file
Math :: #import "Math";

cube_root :: (x: float64) -> float64 {
    if x == 0 return x;
    if x < 0 return -Math.pow(-x, cast(float64) (1.0 / 3.0));
    return Math.pow(x, cast(float64) (1.0 / 3.0));
}
