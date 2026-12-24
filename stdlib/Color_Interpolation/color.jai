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
    if v == r {
        sixth := (g - b) / d;
        if sixth < 0 sixth += 6;

        h = 60 * sixth;
    } else if v == g h = 60 * ((b - r) / d + 2); // jailint: allow(float_equality)
    else h = 60 * ((r - g) / d + 4);

    // A red a hair towards blue rounds up to a whole turn, which is hue 0.
    if h >= 360 h = 0;

    return h, s, v;
}
