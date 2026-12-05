// Converts an sRGB-encoded value in [0, 1] to linear light, using the exact sRGB curve. Values outside [0, 1] are not clamped.
//
// ```jai
// #import "Math";
// assert(abs(srgb_to_linear(0.5) - 0.21404114) < 0.00001);
// assert(srgb_to_linear(0.0) == 0);
// ```
// Sources: [@breush/lava-jai, modules/Magma/common/material.jai:149], [@tsoding/jaibreak, src/game.jai:456]
srgb_to_linear :: inline (x: float) -> float {
    if x <= SRGB_LINEAR_LIMIT return x / SRGB_LINEAR_SLOPE;
    return pow((x + SRGB_OFFSET) / SRGB_SCALE, SRGB_GAMMA);
}

// Converts linear light in [0, 1] to sRGB encoding, the inverse of [srgb_to_linear]. Values outside [0, 1] are not clamped; clamp first when the result goes into 8 bits.
//
// ```jai
// #import "Math";
// assert(abs(linear_to_srgb(0.21404114) - 0.5) < 0.00001);
// assert(abs(linear_to_srgb(srgb_to_linear(0.3)) - 0.3) < 0.00001);
// ```
// Sources: [@bhattaraiashish/pixl, source/scene.jai:1802], [@tsoding/jaibreak, src/game.jai:464]
linear_to_srgb :: (x: float) -> float {
    if x <= LINEAR_SRGB_LIMIT return x * SRGB_LINEAR_SLOPE;
    return SRGB_SCALE * pow(x, 1.0 / SRGB_GAMMA) - SRGB_OFFSET;
}

// Converts the red, green and blue channels of `c`.
//
// ```jai
// #import "Math";
// linear := srgb_to_linear(xyz(0.5, 0, 1));
// assert(abs(linear.x - 0.214) < 0.001 && linear.y == 0);
// ```
// Sources: [@breush/lava-jai, modules/Magma/common/material.jai:149], [@tsoding/jaibreak, src/game.jai:456]
srgb_to_linear :: inline (c: Vector3) -> Vector3 {
    return .{ srgb_to_linear(c.x), srgb_to_linear(c.y), srgb_to_linear(c.z) };
}

// Converts the red, green and blue channels of `c`.
//
// ```jai
// #import "Math";
// encoded := linear_to_srgb(xyz(0.214, 0, 1));
// assert(abs(encoded.x - 0.5) < 0.001 && encoded.y == 0);
// ```
// Sources: [@bhattaraiashish/pixl, source/scene.jai:1802], [@tsoding/jaibreak, src/game.jai:464]
linear_to_srgb :: inline (c: Vector3) -> Vector3 {
    return .{ linear_to_srgb(c.x), linear_to_srgb(c.y), linear_to_srgb(c.z) };
}

// Converts the red, green and blue channels of `c` and leaves alpha as it is.
//
// ```jai
// #import "Math";
// linear := srgb_to_linear(xyzw(0.5, 0, 1, 0.3));
// assert(abs(linear.x - 0.214) < 0.001 && linear.w == 0.3);
// ```
// Sources: [@breush/lava-jai, modules/Magma/common/material.jai:149], [@tsoding/jaibreak, src/game.jai:456]
srgb_to_linear :: inline (c: Vector4) -> Vector4 {
    return .{ srgb_to_linear(c.x), srgb_to_linear(c.y), srgb_to_linear(c.z), c.w };
}

// Converts the red, green and blue channels of `c` and leaves alpha as it is.
//
// ```jai
// #import "Math";
// encoded := linear_to_srgb(xyzw(0.214, 0, 1, 0.3));
// assert(abs(encoded.x - 0.5) < 0.001 && encoded.w == 0.3);
// ```
// Sources: [@bhattaraiashish/pixl, source/scene.jai:1802], [@tsoding/jaibreak, src/game.jai:464]
linear_to_srgb :: inline (c: Vector4) -> Vector4 {
    return .{ linear_to_srgb(c.x), linear_to_srgb(c.y), linear_to_srgb(c.z), c.w };
}

#scope_file

// sRGB transfer curve parameters.
SRGB_LINEAR_LIMIT :: 0.04045;
LINEAR_SRGB_LIMIT :: 0.0031308;
SRGB_LINEAR_SLOPE :: 12.92;
SRGB_SCALE :: 1.055;
SRGB_OFFSET :: 0.055;
SRGB_GAMMA :: 2.4;
