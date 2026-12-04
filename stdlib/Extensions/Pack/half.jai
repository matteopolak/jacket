// Half-precision floats (IEEE binary16): 1 sign bit, 5 exponent bits, 10 mantissa bits. They hold
// about three decimal digits over a range of 6.1e-5 to 65504 (and smaller, less precise, down to
// 6e-8), which is enough for texture coordinates, normals, colors and many positions at half the
// memory of `float32`. The conversions here are exact IEEE 754: round to nearest, ties to even,
// with subnormals, infinities, signed zeros and NaN, and they do not depend on hardware support.

// A half-precision float, stored as its 16 bits. Make one with [to_half], read it with [to_float].
// It is 2 bytes and has no operators; convert to `float32` to calculate.
//
// ```jai
// h := to_half(1.5);
// assert(h.bits == 0x3e00 && to_float(h) == 1.5);
// ```
Half :: struct {
    bits: u16;
}

// The largest finite half, 65504.
HALF_MAX :: 65504.0;

// The smallest positive half that has full precision, 2^-14.
HALF_SMALLEST_NORMAL :: 6.103515625e-5;

// The smallest positive half, 2^-24. Smaller values lose precision down to it.
HALF_SMALLEST_SUBNORMAL :: 5.9604644775390625e-8;

// Two to four halves in a row, the packed form of a `Vec2`, `Vec3` or `Vec4` (4, 6 or 8 bytes). Fields
// are `x y z w`; `h.e[i]` indexes them. Make one with [to_half] and read it back with [to_float].
//
// ```jai
// #import "Extensions/Linear";
// h := to_half(Vec3.{ 1, 2, 0.5 });
// assert(size_of(Half3) == 6 && h.y.bits == 0x4000 && h.e[2].bits == 0x3800);
// ```
Half_Vec :: struct(N: int) #modify {
    if N < 2 || N > 4 return false, tprint("Pack: a Half_Vec has 2, 3 or 4 elements, not %", N);
    return true, "";
} {
    x: Half;
    y: Half;
    #if N >= 3 z: Half;
    #if N >= 4 w: Half;
    #overlay(x) e: [N] Half;
}

// A vector of 2 half-precision floats.
Half2 :: Half_Vec(2);
// A vector of 3 half-precision floats.
Half3 :: Half_Vec(3);
// A vector of 4 half-precision floats.
Half4 :: Half_Vec(4);

// ---- Conversion ----

// Converts to the nearest half, rounding ties to even.
//
// - A value too large for a half, from 65520 up, becomes infinity.
// - A value too small for full precision becomes a subnormal, and one below half the smallest
//   subnormal becomes zero.
// - The sign of zero is kept. Infinities stay infinite.
// - A NaN stays a NaN: its sign and top mantissa bits are kept and the quiet bit is set.
//
// ```jai
// assert(to_half(1.0).bits == 0x3c00);
// assert(to_half(65519.0).bits == 0x7bff); // the largest value that still rounds to 65504
// assert(to_half(65520.0).bits == 0x7c00); // halfway to 65536: ties to even, which is infinity
// assert(to_half(-0.0).bits == 0x8000);
// assert(to_half(1.0 / 3.0).bits == 0x3555);
// ```
to_half :: (x: float32) -> Half {
    bits := cast,force(u32) x;
    sign := (bits >> 16) & 0x8000;
    magnitude := bits & 0x7fffffff;

    if magnitude > 0x7f800000 {
        // NaN: keep the top payload bits and force the quiet bit so it stays a NaN.
        return .{ cast(u16) (sign | 0x7e00 | ((magnitude >> 13) & 0x1ff)) };
    }

    return .{ cast(u16) (sign | encode_small_float(magnitude, 10)) };
}

// Converts to `float32`. Every half is exactly representable, so this is exact: subnormals,
// signed zeros, infinities and NaN (with its payload) included.
//
// ```jai
// assert(to_float(Half.{ 0x3c00 }) == 1.0);
// assert(to_float(Half.{ 0xc000 }) == -2.0);
// assert(to_float(Half.{ 0x7bff }) == HALF_MAX);
// assert(to_float(Half.{ 0x0001 }) == HALF_SMALLEST_SUBNORMAL);
// ```
to_float :: (h: Half) -> float32 {
    code := cast(u32) h.bits;
    sign := (code & 0x8000) << 16;
    magnitude := code & 0x7fff;

    if magnitude >= 0x7c00 {
        // Infinity or NaN: the payload moves up to the top of the float32 mantissa.
        return cast,force(float32) (sign | 0x7f800000 | ((magnitude & 0x3ff) << 13));
    }

    return cast,force(float32) (sign | cast,force(u32) decode_small_float(magnitude, 10));
}

// Converts each element of a `Vec2`, `Vec3` or `Vec4` to a half.
//
// ```jai
// #import "Extensions/Linear";
// h := to_half(Vec2.{ 0.5, -2 });
// assert(h.x.bits == 0x3800 && h.y.bits == 0xc000);
// ```
to_half :: (v: $V/Vec) -> Half_Vec(V.N) #modify {
    return vector_is_float32(V, 2, 4);
} {
    result: Half_Vec(V.N);

    for 0..V.N - 1 {
        result.e[it] = to_half(v.e[it]);
    }

    return result;
}

// Converts each half of a [Half_Vec] back to a `float32` vector.
//
// ```jai
// #import "Extensions/Linear";
// v := to_float(to_half(Vec3.{ 0.25, 100, -3 }));
// assert(v == Vec3.{ 0.25, 100, -3 });
// ```
to_float :: (h: $H/Half_Vec) -> Vec(H.N, float32) {
    result: Vec(H.N, float32);

    for 0..H.N - 1 {
        result.e[it] = to_float(h.e[it]);
    }

    return result;
}

// Converts `source` to halves in `destination`, which must be at least as long. Returns how many
// were converted.
//
// ```jai
// source := float32.[1, 2, 0.5];
// destination: [3] Half;
// n := to_half(source, destination);
// assert(n == 3 && destination[1].bits == 0x4000);
// ```
to_half :: (source: [] float32, destination: [] Half) -> s64 {
    count := min(source.count, destination.count);

    for 0..count - 1 {
        destination[it] = to_half(source[it]);
    }

    return count;
}

// Converts `source` to `float32` in `destination`, which must be at least as long. Returns how
// many were converted.
//
// ```jai
// source := Half.[.{ 0x3c00 }, .{ 0x4000 }];
// destination: [2] float32;
// n := to_float(source, destination);
// assert(n == 2 && destination[1] == 2.0);
// ```
to_float :: (source: [] Half, destination: [] float32) -> s64 {
    count := min(source.count, destination.count);

    for 0..count - 1 {
        destination[it] = to_float(source[it]);
    }

    return count;
}

#scope_module

// The bits of an unsigned float with 5 exponent bits (bias 15) and `mantissa_bits` mantissa bits,
// for a finite, non-negative `float32` given as its bits (the sign cleared); infinity gives the
// infinity code. Rounds to nearest, ties to even. A carry from the mantissa moves into the
// exponent, and out of the top exponent into infinity, as it should.
encode_small_float :: (magnitude: u32, mantissa_bits: u32) -> u32 {
    one: u32 = 1;
    infinity := (one * 31) << mantissa_bits;

    if magnitude >= 0x7f800000 return infinity;

    exponent := cast(s32) (magnitude >> 23) - 127 + 15;
    mantissa := magnitude & 0x7fffff;
    drop := 23 - mantissa_bits;

    if exponent >= 31 return infinity;

    if exponent >= 1 {
        biased: u32 = cast(u32) exponent;
        code := (biased << mantissa_bits) | (mantissa >> drop);
        rest := mantissa & ((one << drop) - 1);
        halfway := one << (drop - 1);

        if rest > halfway || (rest == halfway && (code & 1) == 1) code += 1;

        return min(code, infinity);
    }

    // Subnormal or zero: the value is `full * 2^(exponent - 15 - 23)`, a whole number of units of the
    // smallest subnormal after shifting right by `shift`.
    shift := cast(s32) drop + 1 - exponent;
    if shift > 25 return 0;

    full := mantissa | 0x800000;

    amount: u32 = cast(u32) shift;
    code := full >> amount;
    rest := full & ((one << amount) - 1);
    halfway := one << (amount - 1);

    if rest > halfway || (rest == halfway && (code & 1) == 1) code += 1;

    return code;
}

// The `float32` bits of the unsigned float (5 exponent bits, `mantissa_bits` mantissa bits) with
// the code `code`, which must not be infinity or NaN.
decode_small_float :: (code: u32, mantissa_bits: u32) -> float32 {
    exponent := code >> mantissa_bits;
    one: u32 = 1;
    mantissa := code & ((one << mantissa_bits) - 1);

    if exponent == 0 {
        // mantissa * 2^(-14 - mantissa_bits), exact in float32.
        unit := cast,force(float32) ((127 - 14 - mantissa_bits) << 23);
        return cast(float32) mantissa * unit;
    }

    return cast,force(float32) (((exponent + 112) << 23) | (mantissa << (23 - mantissa_bits)));
}
