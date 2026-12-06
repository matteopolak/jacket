// GPU texture and vertex formats that fit a color or direction into one 32-bit word. The layouts
// are the ones of Vulkan's `A2B10G10R10_UNORM_PACK32`, `B10G11R11_UFLOAT_PACK32` and
// `E5B9G9R9_UFLOAT_PACK32` (the same bits as OpenGL's `GL_UNSIGNED_INT_2_10_10_10_REV`,
// `GL_R11F_G11F_B10F` and `GL_RGB9_E5` and Direct3D's R10G10B10A2, R11G11B10_FLOAT and
// R9G9B9E5_SHAREDEXP), so the word can be uploaded as it is.

// ---- RGB10A2 ----

// A `Vec4` of red, green, blue and alpha, each 0 to 1, as one word: red in bits 0 to 9, green in 10
// to 19, blue in 20 to 29 (10 bits each, 0 to 1023) and alpha in bits 30 and 31 (2 bits, 0 to 3).
// It keeps more color precision than RGBA8 and is the usual format for HDR-ish render targets and
// packed normals. Out-of-range values clamp and NaN gives 0.
//
// Each channel follows the float-to-unsigned-normalized rule of Vulkan ("Conversion from
// Floating-Point to Normalized Fixed-Point"): clamp to [0, 1], multiply by 1023 (3 for alpha) and
// take the nearest whole number, which is exact for 0 and 1. Halves round up. The rule names no
// result for NaN; it gives 0 here.
//
// ```jai
// #import "Extensions/Linear";
// assert(pack_rgb10a2(Vec4.{ 1, 0, 0, 1 }) == 0xc00003ff); // opaque red
// assert(pack_rgb10a2(Vec4.{ 0, 1, 0, 0 }) == 0x000ffc00);
// ```
pack_rgb10a2 :: (v: Vec4) -> u32 {
    r := unorm_scaled(v.x, 1023);
    g := unorm_scaled(v.y, 1023);
    b := unorm_scaled(v.z, 1023);
    a := unorm_scaled(v.w, 3);

    return r | (g << 10) | (b << 20) | (a << 30);
}

// The four channels of a word made by [pack_rgb10a2], each from 0 to 1.
//
// ```jai
// #import "Extensions/Linear";
// c := unpack_rgb10a2(0xc00003ff);
// assert(c == Vec4.{ 1, 0, 0, 1 });
// ```
unpack_rgb10a2 :: (packed: u32) -> Vec4 {
    return .{
        cast(float32) (packed & 1023) / 1023,
        cast(float32) ((packed >> 10) & 1023) / 1023,
        cast(float32) ((packed >> 20) & 1023) / 1023,
        cast(float32) (packed >> 30) / 3,
    };
}

// ---- R11G11B10F ----

// The largest finite value of the 11-bit (red and green) channels of [pack_r11g11b10f], 65024.
R11_MAX :: 65024.0;

// The largest finite value of the 10-bit (blue) channel of [pack_r11g11b10f], 64512.
B10_MAX :: 64512.0;

// A `Vec3` of non-negative floats as one word of three small floats with no sign bit: red and green
// are 11 bits (5 exponent, 6 mantissa) and blue is 10 bits (5 exponent, 5 mantissa), red in bits 0
// to 10, green in 11 to 21 and blue in 22 to 31. The range is as wide as a half's, up to 65024
// for red and green and 64512 for blue, with 2 to 3 decimal digits, in half the space of 3 halves.
// It is the usual format for HDR color buffers that do not need alpha.
//
// - Negative values, negative zero and negative infinity become 0: the format has no sign.
// - Finite values above the largest, 65024 for red and green and 64512 for blue, become that
//   largest value, not infinity. Positive infinity stays infinity.
// - NaN, of either sign, becomes a NaN.
// - Values below the smallest normal, 2^-14, become subnormals (a multiple of 2^-20 for red and green,
//   2^-19 for blue) or 0 when below half the smallest one.
// - Rounding is to nearest, ties to even, and the largest value above applies after rounding.
//
// The rules follow `EXT_packed_float` (the OpenGL extension that defines GL_R11F_G11F_B10F), sections
// 2.1.A and 2.1.B for the 11-bit and 10-bit floats: "negative values are converted to zero",
// positive infinity "is converted to positive infinity", both NaNs "are converted to positive NaN",
// and "finite positive values above the maximum are clamped". The value of every code is in section
// 10.2 and 10.3 of the Khronos Data Format Specification, which the Vulkan sections "Unsigned 11-Bit
// Floating-Point Numbers" and "Unsigned 10-Bit Floating-Point Numbers" point to. Vulkan's "Floating-Point
// Format Conversions" leaves the choice between the largest finite value and infinity for finite
// overflow open, rounds negatives to zero in unsigned formats, and converts any NaN to a NaN.
//
// ```jai
// #import "Extensions/Linear";
// assert(pack_r11g11b10f(Vec3.{ 1, 1, 1 }) == 0x781e03c0); // exponent 15 in each field
// assert(pack_r11g11b10f(Vec3.{ 0, 0, 0 }) == 0);
// ```
pack_r11g11b10f :: (v: Vec3) -> u32 {
    r := pack_unsigned_float(v.x, 6);
    g := pack_unsigned_float(v.y, 6);
    b := pack_unsigned_float(v.z, 5);

    return r | (g << 11) | (b << 22);
}

// The three floats of a word made by [pack_r11g11b10f]. Exact.
//
// ```jai
// #import "Extensions/Linear";
// v := unpack_r11g11b10f(pack_r11g11b10f(Vec3.{ 0.5, 2, 100 }));
// assert(v == Vec3.{ 0.5, 2, 100 });
// ```
unpack_r11g11b10f :: (packed: u32) -> Vec3 {
    return .{
        unpack_unsigned_float(packed & 0x7ff, 6),
        unpack_unsigned_float((packed >> 11) & 0x7ff, 6),
        unpack_unsigned_float(packed >> 22, 5),
    };
}

// ---- RGB9E5 ----

// The largest value [pack_rgb9e5] stores, 65408.
RGB9E5_MAX :: 65408.0;

// A `Vec3` of non-negative floats as one word with a shared exponent: three 9-bit mantissas and one
// 5-bit exponent, red in bits 0 to 8, green in 9 to 17, blue in 18 to 26 and the exponent in 27 to
// 31. The exponent is chosen for the largest channel, so the others keep 9 bits relative to it and
// small channels beside a large one lose precision. It suits HDR environment maps and light
// colors, where one channel usually dominates or all are similar.
//
// - Negative values and NaN become 0, and values above 65408, infinity included, clamp to it.
// - The mantissas round to nearest (halves up).
//
// The algorithm is the one of `EXT_texture_shared_exponent` (which defines GL_RGB9_E5) in its
// section 3.8.1, with N = 9 mantissa bits, bias B = 15 and Emax = 31: each channel is clamped to
// [0, 65408], the exponent is `max(-B-1, floor(log2(largest))) + 1 + B`, raised by one if the
// largest mantissa `floor(largest / 2^(exponent-B-N) + 0.5)` rounds up to 2^N, and each mantissa is
// `floor(channel / 2^(exponent-B-N) + 0.5)`. The extension maps NaN to zero. Vulkan's
// `E5B9G9R9_UFLOAT_PACK32` stores the same word.
//
// ```jai
// #import "Extensions/Linear";
// assert(pack_rgb9e5(Vec3.{ 1, 1, 1 }) == 0x84020100); // mantissas 256, exponent 16
// assert(unpack_rgb9e5(pack_rgb9e5(Vec3.{ 0.5, 0.25, 0.125 })) == Vec3.{ 0.5, 0.25, 0.125 });
// ```
pack_rgb9e5 :: (v: Vec3) -> u32 {
    r := clamp_rgb9e5(v.x);
    g := clamp_rgb9e5(v.y);
    b := clamp_rgb9e5(v.z);
    largest := max(r, max(g, b));

    // The exponent of the largest channel, at least -16, biased by 15 and moved up by one so its
    // mantissa fits in 9 bits.
    exponent := max(-16, floor_log2(largest)) + 1 + 15;
    scale := power_of_two(cast(s32) (exponent - 15 - 9));
    largest_mantissa := Math.floor(largest / scale + 0.5);

    // Rounding the largest channel up to 512 needs one more exponent step.
    if largest_mantissa == 512 {
        scale *= 2;
        exponent += 1;
    }

    mr := cast(u32) Math.floor(r / scale + 0.5);
    mg := cast(u32) Math.floor(g / scale + 0.5);
    mb := cast(u32) Math.floor(b / scale + 0.5);

    return mr | (mg << 9) | (mb << 18) | ((cast(u32) exponent) << 27);
}

// The three floats of a word made by [pack_rgb9e5]: each mantissa times `2^(exponent - 24)`.
// Exact.
//
// ```jai
// #import "Extensions/Linear";
// // Mantissas 256, 128 and 64 with exponent 15: 256 * 2^-9 = 0.5 and so on.
// word: u32 = 256 | (128 << 9) | (64 << 18) | (15 << 27);
// assert(unpack_rgb9e5(word) == Vec3.{ 0.5, 0.25, 0.125 });
// ```
unpack_rgb9e5 :: (packed: u32) -> Vec3 {
    scale := cast(float32) power_of_two(cast(s32) (packed >> 27) - 15 - 9);

    return .{
        cast(float32) (packed & 0x1ff) * scale,
        cast(float32) ((packed >> 9) & 0x1ff) * scale,
        cast(float32) ((packed >> 18) & 0x1ff) * scale,
    };
}

#scope_module

// An unsigned float of 5 exponent bits and `mantissa_bits` mantissa bits for `x`.
pack_unsigned_float :: (x: float32, mantissa_bits: u32) -> u32 {
    bits := cast,force(u32) x;

    if (bits & 0x7fffffff) > 0x7f800000 {
        // NaN: exponent all ones with the top mantissa bit set.
        exponent_ones: u32 = 31;
        top_bit: u32 = 1;
        return (exponent_ones << mantissa_bits) | (top_bit << (mantissa_bits - 1));
    }

    // Negative values, negative zero and negative infinity have no representation.
    if (bits & 0x80000000) != 0 return 0;

    one: u32 = 1;
    infinity := (one * 31) << mantissa_bits;

    if bits == 0x7f800000 return infinity;

    // A finite value that rounds up to infinity is clamped to the largest finite code instead.
    return min(encode_small_float(bits, mantissa_bits), infinity - 1);
}

unpack_unsigned_float :: (code: u32, mantissa_bits: u32) -> float32 {
    exponent := code >> mantissa_bits;
    one: u32 = 1;
    mantissa := code & ((one << mantissa_bits) - 1);

    if exponent == 31 {
        // Infinity, or NaN with a nonzero mantissa.
        return cast,force(float32) (0x7f800000 | (mantissa << (23 - mantissa_bits)));
    }

    return decode_small_float(code, mantissa_bits);
}

// A channel for the shared-exponent format: 0 to 65408, NaN as 0, in float64 so the arithmetic
// below is exact.
clamp_rgb9e5 :: (x: float32) -> float64 {
    if x <= 0 || x != x return 0;
    return min(cast(float64) x, 65408.0);
}

// `floor(log2(x))` for x of float64 form from a float32; -1000 for 0.
floor_log2 :: (x: float64) -> s32 {
    if x == 0 return -1000;

    bits := cast,force(u64) x;
    exponent := cast(s32) ((bits >> 52) & 0x7ff);

    // A float32 widened to float64 is never subnormal in float64, so the exponent field is enough.
    return exponent - 1023;
}

// 2^exponent as a float64, for exponents from -1022 to 1023.
power_of_two :: (exponent: s32) -> float64 {
    biased: u64 = cast(u64) (exponent + 1023);
    return cast,force(float64) (biased << 52);
}
