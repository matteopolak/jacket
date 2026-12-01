// The exact C math functions: those LLVM calls for operations wasm has no instruction for
// (`round`, whose halves go away from zero where wasm's `nearest` rounds them to even, and
// `fma`), which jaic emits for `#intrinsic` procedures of those names and for the inline assembly
// it emulates (`roundsd`, `vfmadd...`), plus `floor`, `ceil`, `trunc`, `sqrt`, `fabs`,
// `copysign`, `fmin`, `fmax` and `fmod` for programs that declare them `#foreign` from libm.
// WASI builds link no libm, so they are here, with their float32 forms; the transcendental ones
// are in elementary.jai.
//
// Every result is the exact one rounded once: `fma` and `fmod` through the wide accumulator of
// internal/soft-numbers.

// jailint: allow-file(float_equality): special cases test for exact values

#scope_module

truncate :: (x: float64) -> float64 #intrinsic "llvm.trunc.f64";
nearest_integer :: (x: float64) -> float64 #intrinsic "llvm.nearbyint.f64";

#program_export "round"
wasi_round :: (x: float64) -> float64 #c_call {
    whole := truncate(x);
    // Exact: below 2^52 the difference is a fraction of x's own bits, above it x is whole
    // (NaN and infinities compare false and come back as they are).
    left := x - whole;

    if left >= 0.5 return whole + 1;
    if left <= -0.5 return whole - 1;

    return whole;
}

#program_export "roundf"
wasi_roundf :: (x: float32) -> float32 #c_call {
    return cast(float32) wasi_round(x);
}

// Fused multiply-add: a*b + c is formed exactly in internal/soft-numbers' accumulator, then
// rounded once to nearest, ties to even, at the precision and exponent range of the result type.
fused :: (a: float64, b: float64, c: float64, format: Fused_Format) -> float64 #no_context {
    if !is_finite(a) || !is_finite(b) return a * b + c; // the product is exactly inf or NaN
    if !is_finite(c) return c; // finite + c
    if a == 0 || b == 0 return a * b + c; // exact: a zero product, then one rounding

    product_negative := ((bits_of(a) ^ bits_of(b)) & SIGN_BIT) != 0;
    addend_negative := (bits_of(c) & SIGN_BIT) != 0;

    ma, ea := split_float(a);
    mb, eb := split_float(b);
    high, low := multiply_wide(ma, mb);
    product_exponent := ea + eb;

    mc: u64;
    ec := product_exponent;

    if c != 0 mc, ec = split_float(c);

    base := ifx product_exponent < ec then product_exponent else ec;
    product: Wide;
    addend: Wide;

    add_shifted(*product, high, low, product_exponent - base);
    add_shifted(*addend, 0, mc, ec - base);

    negative, zero := combine(*product, product_negative, *addend, addend_negative);
    if zero return 0; // exact cancellation is +0 when rounding to nearest

    rounded := round_wide(*product, base, negative, format);
    if rounded.infinite return from_bits((ifx negative then SIGN_BIT else 0) | 0x7ff0_0000_0000_0000);

    return compose_float(negative, rounded.low, rounded.exponent);
}

#program_export "fma"
wasi_fma :: (a: float64, b: float64, c: float64) -> float64 #c_call {
    return fused(a, b, c, FLOAT64_FORMAT);
}

// Rounded once, straight to float32 precision: the float64 result is exactly a float32.
#program_export "fmaf"
wasi_fmaf :: (a: float32, b: float32, c: float32) -> float32 #c_call {
    return cast(float32) fused(a, b, c, FLOAT32_FORMAT);
}

// The other exact functions: wasm has instructions for most, and fmod is exact by nature.
floor_instruction :: (x: float64) -> float64 #intrinsic "llvm.floor.f64";
ceil_instruction :: (x: float64) -> float64 #intrinsic "llvm.ceil.f64";
sqrt_instruction :: (x: float64) -> float64 #intrinsic "llvm.sqrt.f64";

#program_export "floor"
wasi_floor :: (x: float64) -> float64 #c_call {
    return floor_instruction(x);
}

#program_export "floorf"
wasi_floorf :: (x: float32) -> float32 #c_call {
    return cast(float32) floor_instruction(x);
}

#program_export "ceil"
wasi_ceil :: (x: float64) -> float64 #c_call {
    return ceil_instruction(x);
}

#program_export "ceilf"
wasi_ceilf :: (x: float32) -> float32 #c_call {
    return cast(float32) ceil_instruction(x);
}

#program_export "trunc"
wasi_trunc :: (x: float64) -> float64 #c_call {
    return truncate(x);
}

#program_export "truncf"
wasi_truncf :: (x: float32) -> float32 #c_call {
    return cast(float32) truncate(x);
}

#program_export "sqrt"
wasi_sqrt :: (x: float64) -> float64 #c_call {
    return sqrt_instruction(x);
}

// The float64 square root of a float32 rounds to the same float32 as a direct one would.
#program_export "sqrtf"
wasi_sqrtf :: (x: float32) -> float32 #c_call {
    return cast(float32) sqrt_instruction(x);
}

#program_export "fabs"
wasi_fabs :: (x: float64) -> float64 #c_call {
    return from_bits(bits_of(x) & ~SIGN_BIT);
}

#program_export "fabsf"
wasi_fabsf :: (x: float32) -> float32 #c_call {
    return cast(float32) wasi_fabs(x);
}

#program_export "copysign"
wasi_copysign :: (x: float64, sign: float64) -> float64 #c_call {
    return from_bits((bits_of(x) & ~SIGN_BIT) | (bits_of(sign) & SIGN_BIT));
}

#program_export "copysignf"
wasi_copysignf :: (x: float32, sign: float32) -> float32 #c_call {
    return cast(float32) wasi_copysign(x, sign);
}

// A NaN argument gives the other one; of two zeros, fmin takes -0 and fmax +0.
#program_export "fmin"
wasi_fmin :: (a: float64, b: float64) -> float64 #c_call {
    if a != a return b;
    if b != b return a;
    if a == b return from_bits(bits_of(a) | bits_of(b));
    return ifx a < b then a else b;
}

#program_export "fminf"
wasi_fminf :: (a: float32, b: float32) -> float32 #c_call {
    return cast(float32) wasi_fmin(a, b);
}

#program_export "fmax"
wasi_fmax :: (a: float64, b: float64) -> float64 #c_call {
    if a != a return b;
    if b != b return a;
    if a == b return from_bits(bits_of(a) & bits_of(b));
    return ifx a > b then a else b;
}

#program_export "fmaxf"
wasi_fmaxf :: (a: float32, b: float32) -> float32 #c_call {
    return cast(float32) wasi_fmax(a, b);
}

// x - n*y for the n that truncates x/y, which is always exact: the significands' remainder is
// carried down one exponent step at a time.
#program_export "fmod"
wasi_fmod :: (x: float64, y: float64) -> float64 #c_call {
    if !is_finite(x) || y != y || y == 0 return (x * y) / (x * y); // NaN
    if !is_finite(y) || x == 0 return x;

    negative := (bits_of(x) & SIGN_BIT) != 0;
    mx, ex := split_float(x);
    my, ey := split_float(y);

    while mx < IMPLICIT_BIT {
        mx <<= 1;
        ex -= 1;
    }

    while my < IMPLICIT_BIT {
        my <<= 1;
        ey -= 1;
    }

    if ex < ey || (ex == ey && mx < my) return x; // |x| < |y|

    remainder := mx % my;

    for 1..ex - ey {
        remainder <<= 1;
        if remainder >= my remainder -= my;
    }

    if remainder == 0 return from_bits(ifx negative then SIGN_BIT else 0);

    value: Wide;

    add_shifted(*value, 0, remainder, 0);
    rounded := round_wide(*value, ey, negative, FLOAT64_FORMAT);

    return compose_float(negative, rounded.low, rounded.exponent);
}

#program_export "fmodf"
wasi_fmodf :: (x: float32, y: float32) -> float32 #c_call {
    return cast(float32) wasi_fmod(x, y);
}
