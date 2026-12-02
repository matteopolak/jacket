// Normalized integers: a float in a fixed range stored as an integer, the form of 8-bit and 16-bit
// color channels, normals and texture data.
//
// - `unorm` ("unsigned normalized") maps 0 to 1 onto 0 to 255 (8 bit) or 0 to 65535 (16 bit).
// - `snorm` ("signed normalized") maps -1 to 1 onto -127 to 127 (8 bit) or -32767 to 32767 (16 bit).
//   The most negative integer, -128 or -32768, is not produced; decoding it gives -1, the same as
//   -127 or -32767, so zero is exactly representable and the range is symmetric.
//
// Packing rounds to the nearest integer (halves away from zero), clamps a value outside the range
// to the nearest end, and turns NaN into 0. Unpacking is exact division, so
// `unpack(pack(x))` is within half a step of `x`: 1/510 for 8-bit unorm, 1/254 for 8-bit snorm,
// 1/131070 for 16-bit unorm and 1/65534 for 16-bit snorm.

// ---- Scalars ----

// A float from 0 to 1 as a byte, 0 to 255. Out-of-range values clamp; NaN gives 0.
//
// ```jai
// assert(pack_unorm8(0.0) == 0 && pack_unorm8(1.0) == 255 && pack_unorm8(0.5) == 128);
// assert(pack_unorm8(-3.0) == 0 && pack_unorm8(7.0) == 255);
// ```
pack_unorm8 :: (x: float32) -> u8 {
    return cast(u8) unorm_scaled(x, 255);
}

// A byte as a float from 0 to 1.
//
// ```jai
// assert(unpack_unorm8(255) == 1.0 && unpack_unorm8(0) == 0.0);
// ```
unpack_unorm8 :: (v: u8) -> float32 {
    return cast(float32) v / 255;
}

// A float from -1 to 1 as a signed byte, -127 to 127. Out-of-range values clamp; NaN gives 0.
//
// ```jai
// assert(pack_snorm8(1.0) == 127 && pack_snorm8(-1.0) == -127 && pack_snorm8(0.0) == 0);
// assert(pack_snorm8(0.5) == 64 && pack_snorm8(-0.5) == -64); // halves round away from zero
// ```
pack_snorm8 :: (x: float32) -> s8 {
    return cast(s8) snorm_scaled(x, 127);
}

// A signed byte as a float from -1 to 1. -128 gives -1.
//
// ```jai
// assert(unpack_snorm8(127) == 1.0 && unpack_snorm8(-127) == -1.0 && unpack_snorm8(-128) == -1.0);
// ```
unpack_snorm8 :: (v: s8) -> float32 {
    return max(cast(float32) v / 127, -1);
}

// A float from 0 to 1 as a 16-bit integer, 0 to 65535. Out-of-range values clamp; NaN gives 0.
//
// ```jai
// assert(pack_unorm16(1.0) == 65535 && pack_unorm16(0.5) == 32768);
// ```
pack_unorm16 :: (x: float32) -> u16 {
    return cast(u16) unorm_scaled(x, 65535);
}

// A 16-bit integer as a float from 0 to 1.
//
// ```jai
// assert(unpack_unorm16(65535) == 1.0 && unpack_unorm16(0) == 0.0);
// ```
unpack_unorm16 :: (v: u16) -> float32 {
    return cast(float32) v / 65535;
}

// A float from -1 to 1 as a signed 16-bit integer, -32767 to 32767. Out-of-range values clamp; NaN
// gives 0.
//
// ```jai
// assert(pack_snorm16(1.0) == 32767 && pack_snorm16(-1.0) == -32767 && pack_snorm16(0.0) == 0);
// ```
pack_snorm16 :: (x: float32) -> s16 {
    return cast(s16) snorm_scaled(x, 32767);
}

// A signed 16-bit integer as a float from -1 to 1. -32768 gives -1.
//
// ```jai
// assert(unpack_snorm16(32767) == 1.0 && unpack_snorm16(-32768) == -1.0);
// ```
unpack_snorm16 :: (v: s16) -> float32 {
    return max(cast(float32) v / 32767, -1);
}

// ---- Vectors ----

// Each element of a `Vec2`, `Vec3` or `Vec4` as a byte, in a vector of `u8`.
//
// ```jai
// #import "Extensions/Linear";
// c := pack_unorm8(Vec4.{ 1, 0.5, 0, 1 });
// assert(c == Vec(4, u8).{ 255, 128, 0, 255 });
// ```
pack_unorm8 :: (v: $V/Vec) -> Vec(V.N, u8) #modify {
    return vector_is_float32(V, 2, 4);
} {
    result: Vec(V.N, u8);

    for 0..V.N - 1 {
        result.e[it] = pack_unorm8(v.e[it]);
    }

    return result;
}

// Each byte of a vector of `u8` as a float from 0 to 1.
//
// ```jai
// #import "Extensions/Linear";
// v := unpack_unorm8(Vec(3, u8).{ 255, 0, 255 });
// assert(v == Vec3.{ 1, 0, 1 });
// ```
unpack_unorm8 :: (v: $V/Vec) -> Vec(V.N, float32) #modify {
    return vector_has_elements(V, 1, false, "u8", 2, 4);
} {
    result: Vec(V.N, float32);

    for 0..V.N - 1 {
        result.e[it] = unpack_unorm8(v.e[it]);
    }

    return result;
}

// Each element of a `Vec2`, `Vec3` or `Vec4` as a signed byte, in a vector of `s8`.
//
// ```jai
// #import "Extensions/Linear";
// n := pack_snorm8(Vec3.{ 1, 0, -1 });
// assert(n == Vec(3, s8).{ 127, 0, -127 });
// ```
pack_snorm8 :: (v: $V/Vec) -> Vec(V.N, s8) #modify {
    return vector_is_float32(V, 2, 4);
} {
    result: Vec(V.N, s8);

    for 0..V.N - 1 {
        result.e[it] = pack_snorm8(v.e[it]);
    }

    return result;
}

// Each signed byte of a vector of `s8` as a float from -1 to 1.
//
// ```jai
// #import "Extensions/Linear";
// v := unpack_snorm8(Vec(2, s8).{ 127, -127 });
// assert(v == Vec2.{ 1, -1 });
// ```
unpack_snorm8 :: (v: $V/Vec) -> Vec(V.N, float32) #modify {
    return vector_has_elements(V, 1, true, "s8", 2, 4);
} {
    result: Vec(V.N, float32);

    for 0..V.N - 1 {
        result.e[it] = unpack_snorm8(v.e[it]);
    }

    return result;
}

// Each element of a `Vec2`, `Vec3` or `Vec4` as a 16-bit integer, in a vector of `u16`.
//
// ```jai
// #import "Extensions/Linear";
// uv := pack_unorm16(Vec2.{ 0, 1 });
// assert(uv == Vec(2, u16).{ 0, 65535 });
// ```
pack_unorm16 :: (v: $V/Vec) -> Vec(V.N, u16) #modify {
    return vector_is_float32(V, 2, 4);
} {
    result: Vec(V.N, u16);

    for 0..V.N - 1 {
        result.e[it] = pack_unorm16(v.e[it]);
    }

    return result;
}

// Each 16-bit integer of a vector of `u16` as a float from 0 to 1.
//
// ```jai
// #import "Extensions/Linear";
// uv := unpack_unorm16(Vec(2, u16).{ 0, 65535 });
// assert(uv == Vec2.{ 0, 1 });
// ```
unpack_unorm16 :: (v: $V/Vec) -> Vec(V.N, float32) #modify {
    return vector_has_elements(V, 2, false, "u16", 2, 4);
} {
    result: Vec(V.N, float32);

    for 0..V.N - 1 {
        result.e[it] = unpack_unorm16(v.e[it]);
    }

    return result;
}

// Each element of a `Vec2`, `Vec3` or `Vec4` as a signed 16-bit integer, in a vector of `s16`.
//
// ```jai
// #import "Extensions/Linear";
// n := pack_snorm16(Vec2.{ -1, 1 });
// assert(n == Vec(2, s16).{ -32767, 32767 });
// ```
pack_snorm16 :: (v: $V/Vec) -> Vec(V.N, s16) #modify {
    return vector_is_float32(V, 2, 4);
} {
    result: Vec(V.N, s16);

    for 0..V.N - 1 {
        result.e[it] = pack_snorm16(v.e[it]);
    }

    return result;
}

// Each signed 16-bit integer of a vector of `s16` as a float from -1 to 1.
//
// ```jai
// #import "Extensions/Linear";
// v := unpack_snorm16(Vec(2, s16).{ -32767, 32767 });
// assert(v == Vec2.{ -1, 1 });
// ```
unpack_snorm16 :: (v: $V/Vec) -> Vec(V.N, float32) #modify {
    return vector_has_elements(V, 2, true, "s16", 2, 4);
} {
    result: Vec(V.N, float32);

    for 0..V.N - 1 {
        result.e[it] = unpack_snorm16(v.e[it]);
    }

    return result;
}

// ---- Packed into one integer ----

// A `Vec4` as four bytes in a `u32`, `x` in the lowest byte: the memory order of an RGBA8 pixel on a
// little-endian machine, and GLSL's `packUnorm4x8`.
//
// ```jai
// #import "Extensions/Linear";
// rgba := pack_unorm4x8(Vec4.{ 1, 0, 0, 1 }); // opaque red
// assert(rgba == 0xff0000ff);
// ```
pack_unorm4x8 :: (v: Vec4) -> u32 {
    x: u32 = pack_unorm8(v.x);
    y: u32 = pack_unorm8(v.y);
    z: u32 = pack_unorm8(v.z);
    w: u32 = pack_unorm8(v.w);

    return x | (y << 8) | (z << 16) | (w << 24);
}

// The four bytes of a `u32` as a `Vec4` from 0 to 1, the lowest byte in `x`.
//
// ```jai
// #import "Extensions/Linear";
// assert(unpack_unorm4x8(0xff0000ff) == Vec4.{ 1, 0, 0, 1 });
// ```
unpack_unorm4x8 :: (packed: u32) -> Vec4 {
    return .{ unpack_unorm8(low_byte(packed)), unpack_unorm8(low_byte(packed >> 8)), unpack_unorm8(low_byte(packed >> 16)), unpack_unorm8(low_byte(packed >> 24)) };
}

// A `Vec4` of -1 to 1 as four signed bytes in a `u32`, `x` in the lowest byte.
//
// ```jai
// #import "Extensions/Linear";
// assert(pack_snorm4x8(Vec4.{ 1, -1, 0, 0 }) == 0x0000817f);
// ```
pack_snorm4x8 :: (v: Vec4) -> u32 {
    x: u32 = byte_of(pack_snorm8(v.x));
    y: u32 = byte_of(pack_snorm8(v.y));
    z: u32 = byte_of(pack_snorm8(v.z));
    w: u32 = byte_of(pack_snorm8(v.w));

    return x | (y << 8) | (z << 16) | (w << 24);
}

// The four signed bytes of a `u32` as a `Vec4` from -1 to 1, the lowest byte in `x`.
//
// ```jai
// #import "Extensions/Linear";
// assert(unpack_snorm4x8(0x0000817f) == Vec4.{ 1, -1, 0, 0 });
// ```
unpack_snorm4x8 :: (packed: u32) -> Vec4 {
    return .{ unpack_snorm8(signed_byte(packed)), unpack_snorm8(signed_byte(packed >> 8)), unpack_snorm8(signed_byte(packed >> 16)), unpack_snorm8(signed_byte(packed >> 24)) };
}

// A `Vec2` as two 16-bit integers in a `u32`, `x` in the low half: GLSL's `packUnorm2x16`.
//
// ```jai
// #import "Extensions/Linear";
// assert(pack_unorm2x16(Vec2.{ 1, 0 }) == 0x0000ffff);
// ```
pack_unorm2x16 :: (v: Vec2) -> u32 {
    x: u32 = pack_unorm16(v.x);
    y: u32 = pack_unorm16(v.y);
    return x | (y << 16);
}

// The two halves of a `u32` as a `Vec2` from 0 to 1, the low half in `x`.
//
// ```jai
// #import "Extensions/Linear";
// assert(unpack_unorm2x16(0xffff0000) == Vec2.{ 0, 1 });
// ```
unpack_unorm2x16 :: (packed: u32) -> Vec2 {
    return .{ unpack_unorm16(low_half(packed)), unpack_unorm16(low_half(packed >> 16)) };
}

// A `Vec2` of -1 to 1 as two signed 16-bit integers in a `u32`, `x` in the low half.
//
// ```jai
// #import "Extensions/Linear";
// assert(pack_snorm2x16(Vec2.{ 1, -1 }) == 0x80017fff);
// ```
pack_snorm2x16 :: (v: Vec2) -> u32 {
    x: u32 = half_of(pack_snorm16(v.x));
    y: u32 = half_of(pack_snorm16(v.y));
    return x | (y << 16);
}

// The two halves of a `u32` as a `Vec2` from -1 to 1, the low half in `x`.
//
// ```jai
// #import "Extensions/Linear";
// assert(unpack_snorm2x16(0x80017fff) == Vec2.{ 1, -1 });
// ```
unpack_snorm2x16 :: (packed: u32) -> Vec2 {
    return .{ unpack_snorm16(signed_half(packed)), unpack_snorm16(signed_half(packed >> 16)) };
}

#scope_module

// `round(x * scale)` for x in 0 to 1, clamped; exact because float64 holds the product.
unorm_scaled :: (x: float32, scale: float64) -> u32 {
    if x <= 0 || x != x return 0;
    if x >= 1 return cast(u32) scale;

    return cast(u32) Math.floor(cast(float64) x * scale + 0.5);
}

// `round(x * scale)` for x in -1 to 1, halves away from zero, clamped.
snorm_scaled :: (x: float32, scale: float64) -> s32 {
    if x != x return 0;
    if x >= 1 return cast(s32) scale;
    if x <= -1 return -cast(s32) scale;

    magnitude := cast(s32) Math.floor(cast(float64) Math.abs(x) * scale + 0.5);

    return ifx x < 0 then -magnitude else magnitude;
}

low_byte :: inline (v: u32) -> u8 {
    return cast,trunc(u8) v;
}

low_half :: inline (v: u32) -> u16 {
    return cast,trunc(u16) v;
}

signed_byte :: inline (v: u32) -> s8 {
    return cast,force(s8) cast,trunc(u8) v;
}

signed_half :: inline (v: u32) -> s16 {
    return cast,force(s16) cast,trunc(u16) v;
}

// The two's-complement bits of a signed byte or half, as an unsigned number.
byte_of :: inline (v: s8) -> u32 {
    return cast(u32) cast,force(u8) v;
}

half_of :: inline (v: s16) -> u32 {
    return cast(u32) cast,force(u16) v;
}
