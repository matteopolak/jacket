// The sRGB transfer functions: exact decode and encode, byte round trips and the decode table.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Color";

decode_and_encode_agree_on_every_byte :: () {
    for 0..255 {
        byte := cast(u8) it;
        linear := srgb_decode_u8(byte);
        expect_equal(srgb_encode_u8(linear), byte, tprint("byte %", it));
        expect_equal(linear, srgb_decode(cast(float32) it / 255), tprint("table entry %", it));
    }
} @test

colors_round_trip_through_linear_light :: () {
    for 0..255 {
        c := Srgba8.{ cast(u8) it, cast(u8) (255 - it), cast(u8) ((it * 7) % 256), cast(u8) ((it * 13) % 256) };
        expect(to_srgba8(to_linear(c)) == c, tprint("color %", it));
        expect(to_srgb8(to_linear(without_alpha(c))) == without_alpha(c), tprint("rgb %", it));
    }
} @test

known_decode_values :: () {
    // IEC 61966-2-1 values, also tabulated in CSS Color 4.
    expect_near(srgb_decode(0), 0, 0);
    expect_near(srgb_decode(1), 1, 1.0e-7);
    expect_near(srgb_decode(0.04045), 0.04045 / 12.92, 1.0e-9);
    expect_near(srgb_decode(0.5), 0.21404114, 1.0e-7);
    expect_near(srgb_decode(cast(float32) 188 / 255), 0.5028865, 1.0e-6);
    expect_near(srgb_encode(0.5), 0.7353569, 1.0e-6);
    expect_near(srgb_encode(0.0031308), 0.040449936, 1.0e-6);
} @test

encode_rounds_to_nearest_and_saturates :: () {
    expect_equal(srgb_encode_u8(0.5), 188);
    expect_equal(srgb_encode_u8(-1), 0);
    expect_equal(srgb_encode_u8(2), 255);
    expect_equal(srgb_encode_u8(0), 0);
    expect_equal(srgb_encode_u8(1), 255);
    zero: float32;
    nan := zero / zero;

    expect_equal(srgb_encode_u8(nan), 0);
    // Just either side of the midpoint between two codes rounds to different bytes.
    below := srgb_decode_u8(127) + (srgb_decode_u8(128) - srgb_decode_u8(127)) * 0.49;
    above := srgb_decode_u8(127) + (srgb_decode_u8(128) - srgb_decode_u8(127)) * 0.51;

    expect_equal(srgb_encode_u8(below), 127);
    expect_equal(srgb_encode_u8(above), 128);
} @test
