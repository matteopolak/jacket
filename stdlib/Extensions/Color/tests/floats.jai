// Encoded and linear float forms of byte colors, and compile-time hex constants.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Color";
#import "Extensions/Linear";

SKY :: hex(0xb3e6ffff);
ORANGE :: hex("#ff8800");
TRANSLUCENT :: hex("#00000080");
SHORT :: hex("#f80c");

Palette :: struct {
    ground: Srgba8;
    sky: Srgba8;
}

PALETTE :: Palette.{ ground = hex("#334455"), sky = SKY };

hex_constants_hold_the_bytes :: () {
    expect(SKY == Srgba8.{ 0xb3, 0xe6, 0xff, 0xff }, "packed");
    expect(ORANGE == Srgba8.{ 255, 136, 0, 255 }, "text without alpha is opaque");
    expect(TRANSLUCENT == Srgba8.{ 0, 0, 0, 128 }, "text with alpha");
    expect(SHORT == Srgba8.{ 255, 136, 0, 204 }, "short text doubles each digit");
    expect(PALETTE.ground == Srgba8.{ 0x33, 0x44, 0x55, 255 } && PALETTE.sky == SKY, "inside a struct constant");
    expect(hex(0x00000000) == TRANSPARENT && hex(0xffffffff) == WHITE, "the named constants");
    expect(hex("#abc") == from_hex(0xaabbccff) && hex("FF8800") == ORANGE, "agrees with from_hex, either case, # optional");
} @test

encoded_floats_are_bytes_over_255 :: (r: u8, g: u8, b: u8, a: u8) {
    v := to_encoded_floats(Srgba8.{ r, g, b, a });
    expect(v.x == cast(float32) r / 255 && v.y == cast(float32) g / 255 && v.z == cast(float32) b / 255 && v.w == cast(float32) a / 255, tprint("encoded floats of % % % %: %", r, g, b, a, v));

    w := to_encoded_floats(Srgb8.{ r, g, b });
    expect(w.x == v.x && w.y == v.y && w.z == v.z, "opaque form");
} @test @property(300)

encoded_floats_round_trip_every_byte :: () {
    for 0..255 {
        c := Srgba8.{ cast(u8) it, cast(u8) (255 - it), cast(u8) ((it * 7) % 256), cast(u8) ((it * 13) % 256) };
        expect(from_encoded_floats(to_encoded_floats(c)) == c, tprint("round trip of %", c));

        o := Srgb8.{ c.r, c.g, c.b };
        expect(from_encoded_floats(to_encoded_floats(o)) == o, tprint("opaque round trip of %", o));
    }
} @test

encoded_floats_known_values :: () {
    v := to_encoded_floats(Srgba8.{ 255, 0, 51, 255 });
    expect(v == Vec4.{ 1, 0, 0.2, 1 }, "255 0 51 255");
    expect(to_encoded_floats(Srgba8.{ 0, 0, 0, 0 }) == Vec4.ZERO && to_encoded_floats(WHITE) == Vec4.ONE, "ends");
    expect(to_encoded_floats(Srgb8.{ 0, 255, 0 }) == Vec3.Y, "opaque");
} @test

encoded_floats_back_to_bytes_round_and_clip :: () {
    expect(from_encoded_floats(Vec4.{ 1, 0, 0.2, 2 }) == Srgba8.{ 255, 0, 51, 255 }, "clips above 1");
    expect(from_encoded_floats(Vec4.{ -1, 0.5, 0.4999, 0 }) == Srgba8.{ 0, 128, 127, 0 }, "clips below 0 and rounds to nearest");
    expect(from_encoded_floats(Vec3.{ 0, 0.5, 1 }) == Srgb8.{ 0, 128, 255 }, "opaque");

    nan := Vec4.ZERO;
    nan.x /= nan.y;
    expect(from_encoded_floats(nan).r == 0, "NaN gives 0");
} @test

linear_floats_are_decoded_light :: (r: u8, g: u8, b: u8, a: u8) {
    c := Srgba8.{ r, g, b, a };
    v := to_linear_floats(c);
    l := to_linear(c);

    expect(v.x == l.r && v.y == l.g && v.z == l.b && v.w == l.a, tprint("linear floats of %: %", c, v));

    w := to_linear_floats(Srgb8.{ r, g, b });

    expect(w.x == v.x && w.y == v.y && w.z == v.z, "opaque form");
} @test @property(300)

linear_floats_differ_from_encoded_ones :: () {
    mid := Srgba8.{ 128, 128, 128, 128 };
    expect(to_encoded_floats(mid).x > 0.5 && to_linear_floats(mid).x < 0.22, "half of the bytes is about a fifth of the light");
    expect(to_encoded_floats(mid).w == to_linear_floats(mid).w, "alpha is never encoded");
} @test

color_is_linear_rgba :: () {
    expect(type_info(Color) == type_info(Linear_Rgba), "one type, two names");
    c: Color = to_linear(hex("#336699"));
    expect(to_srgba8(c) == hex("#336699"), "bytes survive the trip through Color");
    expect(c == Linear_Rgba.{ c.r, c.g, c.b, 1 } && !(c == LINEAR_BLACK), "== compares every channel");
} @test

linear_colors_encode_as_floats_without_rounding :: (r: u8, g: u8, b: u8, a: u8) {
    c := to_linear(Srgba8.{ r, g, b, a });
    v := to_encoded_floats(c);
    bytes := to_encoded_floats(Srgba8.{ r, g, b, a });

    close :: (x: float32, y: float32) -> bool {
        return x - y < 0.000001 && y - x < 0.000001;
    }

    expect(close(v.x, bytes.x) && close(v.y, bytes.y) && close(v.z, bytes.z) && v.w == c.a, tprint("encoded floats of %: %", c, v));
    expect(to_encoded_floats(Linear_Rgba.{ 0, 0, 0, 0.3 }).w == 0.3, "alpha is not rounded to a byte");

    w := to_linear_floats(c);

    expect(w.x == c.r && w.y == c.g && w.z == c.b && w.w == c.a, "linear floats are the channels");
} @test @property(300)
