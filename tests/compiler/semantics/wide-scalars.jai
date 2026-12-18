// s128, u128, float128 and float16: folded constants, `#run` and compiled code agree. No stdlib imports
// and no `main`: crates/jaic/tests/wide_scalars.rs checks it at compile time,
// crates/jaic-cli/tests/native/wide_scalars.rs builds and runs it for every target.
add_s128 :: (a: s128, b: s128) -> s128 #no_context {
    return a + b;
}

mul_u128 :: (a: u128, b: u128) -> u128 #no_context {
    return a * b;
}

div_s128 :: (a: s128, b: s128) -> s128 #no_context {
    return a / b;
}

rem_u128 :: (a: u128, b: u128) -> u128 #no_context {
    return a % b;
}

shl_u128 :: (a: u128, n: u32) -> u128 #no_context {
    return a << n;
}

shr_s128 :: (a: s128, n: u32) -> s128 #no_context {
    return a >> n;
}

low_bits :: (a: u128) -> u64 #no_context {
    return cast,no_check(u64) a;
}

widen :: (a: s64) -> s128 #no_context {
    return a;
}

less :: (a: s128, b: s128) -> bool #no_context {
    return a < b;
}

unsigned_less :: (a: u128, b: u128) -> bool #no_context {
    return a < b;
}

complement :: (a: u128) -> u128 #no_context {
    return ~a;
}

negate :: (a: s128) -> s128 #no_context {
    return -a;
}

to_float64 :: (a: u128) -> float64 #no_context {
    return cast(float64) a;
}

from_float64 :: (x: float64) -> s128 #no_context {
    return cast(s128) x;
}

quad_div :: (a: float128, b: float128) -> float128 #no_context {
    return a / b;
}

quad_add :: (a: float128, b: float128) -> float128 #no_context {
    return a + b;
}

quad_less :: (a: float128, b: float128) -> bool #no_context {
    return a < b;
}

quad_to_s128 :: (a: float128) -> s128 #no_context {
    return cast(s128) a;
}

quad_from_u128 :: (a: u128) -> float128 #no_context {
    return cast(float128) a;
}

quad_bits_high :: (a: float128) -> u64 #no_context {
    return (cast(*u64) *a)[1];
}

quad_bits_low :: (a: float128) -> u64 #no_context {
    return (cast(*u64) *a)[0];
}

U128_MAX :: 0xffff_ffff_ffff_ffff_ffff_ffff_ffff_ffff;
S128_MIN: s128 : -170141183460469231731687303715884105727 - 1;
TWO_64: u128 : 18446744073709551616;

FOLD_ADD :: cast(s128) 0x7fff_ffff_ffff_ffff + 1;
RUN_ADD :: #run add_s128(0x7fff_ffff_ffff_ffff, 1);
FOLD_MUL: u128 : TWO_64 * TWO_64 / TWO_64;
RUN_MUL :: #run mul_u128(TWO_64, 3);
FOLD_DIV :: S128_MIN / -1;
RUN_DIV :: #run div_s128(S128_MIN, -1);
RUN_REM :: #run rem_u128(U128_MAX, 10);
RUN_SHL :: #run shl_u128(1, 127);
RUN_SHR :: #run shr_s128(S128_MIN, 200);

half_add :: (a: float16, b: float16) -> float16 #no_context {
    return a + b;
}

half_div :: (a: float16, b: float16) -> float16 #no_context {
    return a / b;
}

half_less :: (a: float16, b: float16) -> bool #no_context {
    return a < b;
}

half_from_float32 :: (x: float32) -> float16 #no_context {
    return cast(float16) x;
}

half_from_float64 :: (x: float64) -> float16 #no_context {
    return cast(float16) x;
}

half_from_s64 :: (n: s64) -> float16 #no_context {
    return cast(float16) n;
}

half_from_quad :: (q: float128) -> float16 #no_context {
    return cast(float16) q;
}

half_to_float32 :: (h: float16) -> float32 #no_context {
    return h;
}

half_to_s64 :: (h: float16) -> s64 #no_context {
    return cast(s64) h;
}

half_to_quad :: (h: float16) -> float128 #no_context {
    return h;
}

half_bits :: (h: float16) -> u16 #no_context {
    return (cast(*u16) *h).*;
}

RUN_THIRD :: #run quad_div(1, 3);
TENTH: float128 : 0.1;

#assert(size_of(s128) == 16 && align_of(s128) == 16);
#assert(size_of(u128) == 16 && align_of(u128) == 16);
#assert(size_of(float128) == 16 && align_of(float128) == 16);
#assert(FOLD_ADD == RUN_ADD && FOLD_ADD == 0x8000_0000_0000_0000);
#assert(FOLD_MUL == 0); // 2^128 wraps to 0 before the division.
#assert(RUN_MUL == TWO_64 * 3);
#assert(FOLD_DIV == RUN_DIV && FOLD_DIV == S128_MIN);
#assert(RUN_REM == 5);
#assert(RUN_SHL == 0x8000_0000_0000_0000_0000_0000_0000_0000);
#assert(RUN_SHR == -1);
#assert(U128_MAX == ~cast(u128) 0);
#assert(quad_bits_high(RUN_THIRD) == 0x3ffd_5555_5555_5555 && quad_bits_low(RUN_THIRD) == 0x5555_5555_5555_5555);
#assert(quad_bits_high(TENTH) == 0x3ffb_9999_9999_9999 && quad_bits_low(TENTH) == 0x9999_9999_9999_999a);
#assert(cast(float64) TENTH == 0.1);
// A decimal literal under a cast to a wide float holds that format's nearest value too.
#assert(quad_bits_high(cast(float128) 0.1) == 0x3ffb_9999_9999_9999 && quad_bits_low(cast(float128) 0.1) == 0x9999_9999_9999_999a);
RUN_HALF_THIRD :: #run half_div(1, 3);
HALF_TIE: float16 : cast(float16) cast(float32) 1.00048828125;

#assert(size_of(float16) == 2 && align_of(float16) == 2);
#assert(half_bits(RUN_HALF_THIRD) == 0x3555);
#assert(half_bits(HALF_TIE) == 0x3c00); // halfway: ties to even
#assert(cast(float32) HALF_TIE == 1);

// `0h` bit patterns: the digit count gives the type (4 float16, 8 float32, 16 float64, 32
// float128) and the bits are kept exactly, including denormals and NaN payloads.
bits32 :: (x: float32) -> u32 #no_context {
    return (cast(*u32) *x).*;
}

bits64 :: (x: float64) -> u64 #no_context {
    return (cast(*u64) *x).*;
}

HEX_HALF :: 0h3C00;
HEX_HALF_DENORMAL :: 0h0001;
HEX_HALF_NAN :: 0h7D55; // signaling: the payload survives folding
HEX_SINGLE_DENORMAL :: 0h0000_0001;
HEX_DOUBLE_DENORMAL :: 0h8000_0000_0000_0001;
HEX_DOUBLE_NAN :: 0h7FF8_0000_DEAD_BEEF;
HEX_QUAD :: 0h3FFF_0000_0000_0000_0000_0000_0000_0000;
HEX_QUAD_DENORMAL :: 0h0000_0000_0000_0000_0000_0000_0000_0001;
HEX_QUAD_NAN :: 0h7FFF_8000_0000_0000_0000_0000_0000_0DAD;
#assert(type_of(HEX_HALF) == float16);
#assert(type_of(HEX_SINGLE_DENORMAL) == float32);
#assert(type_of(HEX_DOUBLE_DENORMAL) == float64);
#assert(type_of(HEX_QUAD) == float128);
#assert(half_bits(HEX_HALF) == 0x3c00);
#assert(half_bits(HEX_HALF_DENORMAL) == 1);
#assert(half_bits(HEX_HALF_NAN) == 0x7d55);
#assert(bits32(HEX_SINGLE_DENORMAL) == 1);
#assert(bits64(HEX_DOUBLE_DENORMAL) == 0x8000_0000_0000_0001);
#assert(bits64(HEX_DOUBLE_NAN) == 0x7ff8_0000_dead_beef);
#assert(quad_bits_high(HEX_QUAD) == 0x3fff_0000_0000_0000 && quad_bits_low(HEX_QUAD) == 0);
#assert(quad_bits_high(HEX_QUAD_DENORMAL) == 0 && quad_bits_low(HEX_QUAD_DENORMAL) == 1);
#assert(quad_bits_high(HEX_QUAD_NAN) == 0x7fff_8000_0000_0000 && quad_bits_low(HEX_QUAD_NAN) == 0xdad);

// The compiled calls against the folded constants: 0, or the number of the first that differs.
check :: () -> s32 #c_call {
    if add_s128(0x7fff_ffff_ffff_ffff, 1) != FOLD_ADD return 1;
    if mul_u128(TWO_64, 3) != RUN_MUL return 2;
    if div_s128(S128_MIN, -1) != S128_MIN return 3;
    if rem_u128(U128_MAX, 10) != 5 return 4;
    if shl_u128(1, 127) != RUN_SHL return 5;
    if shl_u128(1, 128) != 0 return 6;
    if shr_s128(S128_MIN, 200) != -1 return 7;
    if low_bits(U128_MAX) != 0xffff_ffff_ffff_ffff return 8;
    if widen(-5) != -5 return 9;
    if !less(S128_MIN, 0) return 10;
    if unsigned_less(U128_MAX, 0) return 11;
    if complement(0) != U128_MAX return 12;
    if negate(S128_MIN) != S128_MIN return 13;
    if to_float64(TWO_64) != 18446744073709551616.0 return 14;
    if from_float64(-1.0e40) != S128_MIN return 15;
    if from_float64(-7.9) != -7 return 16;

    third := quad_div(1, 3);
    if quad_bits_high(third) != 0x3ffd_5555_5555_5555 || quad_bits_low(third) != 0x5555_5555_5555_5555 return 17;

    // 1 + 2^-100 is not 1 in binary128.
    tiny: float128 = 1;
    for 1..100 tiny = quad_div(tiny, 2);
    if !quad_less(1, quad_add(1, tiny)) return 18;
    if quad_to_s128(quad_from_u128(TWO_64)) != cast(s128) TWO_64 return 19;
    if quad_to_s128(quad_div(-1, 0)) != S128_MIN return 20;

    // float16
    if half_bits(half_div(1, 3)) != 0x3555 return 21;
    if half_bits(half_from_float32(cast(float32) 1.00048828125)) != 0x3c00 return 22;
    if half_bits(half_from_float32(cast(float32) 1.00146484375)) != 0x3c02 return 23;
    if half_bits(half_from_float64(65520)) != 0x7c00 return 24;
    if half_to_float32(half_from_float64(0.1)) != 0.0999755859375 return 25;
    if half_bits(half_add(65504, 65504)) != 0x7c00 return 26;
    if half_to_s64(half_from_s64(-2049)) != -2048 return 27;

    // 1 + 2^-11 + 2^-60 is just past halfway, so it rounds up; through float64 it would be
    // exactly halfway and round down.
    q: float128 = 1;
    step: float128 = 1;

    for 1..11 step = quad_div(step, 2);

    q = quad_add(q, step);
    for 12..60 step = quad_div(step, 2);

    q = quad_add(q, step);
    if half_bits(half_from_quad(q)) != 0x3c01 return 28;
    if !half_less(half_from_float32(-0.5), half_from_float32(0.25)) return 29;
    if half_to_quad(half_from_float32(0.5)) != 0.5 return 30;
    if half_bits(half_from_float32(0h33000000)) != 0 return 31; // 2^-25 ties to zero

    // `0h` literals keep their width's type and exact bits, also when a variable takes the type.
    inferred_double := 0h8000_0000_0000_0001;
    if bits64(inferred_double) != 0x8000_0000_0000_0001 return 32;

    inferred_single := 0h3F80_0000;
    if bits32(inferred_single) != 0x3f80_0000 return 33;
    if half_bits(HEX_HALF) != 0x3c00 || half_bits(HEX_HALF_DENORMAL) != 1 return 34;
    if bits32(HEX_SINGLE_DENORMAL) != 1 return 35;
    if bits64(HEX_DOUBLE_DENORMAL) != 0x8000_0000_0000_0001 || bits64(HEX_DOUBLE_NAN) != 0x7ff8_0000_dead_beef return 36;
    if quad_bits_high(HEX_QUAD) != 0x3fff_0000_0000_0000 || quad_bits_low(HEX_QUAD) != 0 return 37;
    if quad_bits_high(HEX_QUAD_DENORMAL) != 0 || quad_bits_low(HEX_QUAD_DENORMAL) != 1 return 38;
    if quad_bits_high(HEX_QUAD_NAN) != 0x7fff_8000_0000_0000 || quad_bits_low(HEX_QUAD_NAN) != 0xdad return 39;

    inferred_quad := 0h3FFF_0000_0000_0000_0000_0000_0000_0001;
    if quad_bits_low(inferred_quad) != 1 return 40;

    inferred_half := 0h3C01;
    if half_bits(inferred_half) != 0x3c01 return 41;

    return 0;
}
// Ours: jaic's s128, u128, float128 and float16 types
