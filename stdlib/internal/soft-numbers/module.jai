// Software numbers: IEEE binary128 (`float128`), binary16 (`float16`), the x87's 80-bit
// `long double` and `s128`/`u128` operations for targets whose toolchain has no routines for
// them, and the exact rounding Wasi_Runtime's `fma` shares. Runtime_Support hands the
// `float128_*`, `float16_*`, `long_double_*`, `int128_*`, `s128_*` and `u128_*` procedures to
// the compiler, which calls them in place of the native operation.
//
// Nothing here uses `float128`, `float16`, `s128` or `u128` arithmetic: the wide values are pairs
// of `u64`s, low word first, and a half is its `u16` bits, so no operation calls back into this
// module. Every float result is rounded once,
// to nearest with ties to even, through a wide accumulator. `#no_aoc` marks the procedures whose
// unsigned arithmetic wraps on purpose (carries and borrows).

bits_of :: (x: float64) -> u64 #no_context {
    return (cast(*u64) *x).*;
}

from_bits :: (bits: u64) -> float64 #no_context {
    return (cast(*float64) *bits).*;
}

SIGN_BIT: u64 : 0x8000_0000_0000_0000;
FRACTION_BITS: u64 : 0x000f_ffff_ffff_ffff;
IMPLICIT_BIT: u64 : 0x0010_0000_0000_0000;
ONE: u64 : 1;

is_finite :: (x: float64) -> bool #no_context {
    return (bits_of(x) & 0x7ff0_0000_0000_0000) != 0x7ff0_0000_0000_0000;
}

// The exact value of a sum or product is an integer times a power of two, held in a 4096-bit
// accumulator (enough for any two float64 exponents apart), then rounded once at the precision
// and exponent range of the result format.
LIMBS :: 64;
Wide :: [LIMBS] u64;

Fused_Format :: struct {
    precision: s64; // significand bits
    lowest_exponent: s64; // exponent of the least significant bit of the smallest subnormal
    highest_exponent: s64; // exponent of the most significant bit of the largest finite value
}

FLOAT64_FORMAT :: Fused_Format.{ 53, -1074, 1023 };
FLOAT32_FORMAT :: Fused_Format.{ 24, -149, 127 };

// |x| = significand * 2^exponent, for finite nonzero x.
split_float :: (x: float64) -> significand: u64, exponent: s64 #no_context {
    bits := bits_of(x);
    biased := cast(s64) ((bits >> 52) & 0x7ff);
    if biased == 0 return bits & FRACTION_BITS, -1074;
    return (bits & FRACTION_BITS) | IMPLICIT_BIT, biased - 1075;
}

// Adds high:low << shift into `into`.
add_shifted :: (into: *Wide, high: u64, low: u64, shift: s64) #no_context #no_aoc {
    limb := shift / 64;
    bit := cast(u64) (shift % 64);
    pieces: [3] u64;
    pieces[0] = low << bit;
    pieces[1] = high << bit;
    pieces[2] = 0;

    if bit != 0 {
        pieces[1] |= low >> (64 - bit);
        pieces[2] = high >> (64 - bit);
    }

    carry: u64;

    for i: 0..LIMBS - 1 - limb {
        piece := ifx i < 3 then pieces[i] else 0;

        if i >= 3 && carry == 0 break;

        before := into.*[limb + i];
        sum := before + piece;
        next_carry: u64 = ifx sum < before then cast(u64) 1 else 0;
        total := sum + carry;

        if total < sum next_carry = 1;

        into.*[limb + i] = total;
        carry = next_carry;
    }
}

// -1, 0 or 1 as a < b, a == b, a > b.
compare_wide :: (a: *Wide, b: *Wide) -> s64 #no_context {
    for < i: 0..LIMBS - 1 {
        if a.*[i] != b.*[i] return ifx a.*[i] < b.*[i] then -1 else 1;
    }

    return 0;
}

// a -= b, for a >= b.
subtract_wide :: (a: *Wide, b: *Wide) #no_context #no_aoc {
    borrow: u64;

    for i: 0..LIMBS - 1 {
        before := a.*[i];
        difference := before - b.*[i];
        next_borrow: u64 = ifx before < b.*[i] then cast(u64) 1 else 0;

        if difference < borrow next_borrow = 1;

        a.*[i] = difference - borrow;
        borrow = next_borrow;
    }
}

wide_bit :: (a: *Wide, position: s64) -> u64 #no_context {
    if position < 0 || position >= LIMBS * 64 return 0;
    return (a.*[position / 64] >> cast(u64) (position % 64)) & 1;
}

// 64 bits of `a` starting at `position` (>= 0).
wide_bits :: (a: *Wide, position: s64) -> u64 #no_context {
    limb := position / 64;
    if limb >= LIMBS return 0;

    bit := cast(u64) (position % 64);
    result := a.*[limb] >> bit;

    if bit != 0 && limb + 1 < LIMBS result |= a.*[limb + 1] << (64 - bit);

    return result;
}

// Whether any bit of `a` below `position` is set.
any_below :: (a: *Wide, position: s64) -> bool #no_context {
    if position <= 0 return false;

    limb := position / 64;
    if limb >= LIMBS {
        for a.* if it != 0 return true;
        return false;
    }

    for i: 0..limb - 1 if a.*[i] != 0 return true;

    bit := cast(u64) (position % 64);
    if bit == 0 return false;

    return (a.*[limb] & ((ONE << bit) - 1)) != 0;
}

// The float64 holding significand * 2^exponent, which the caller has already rounded to fit.
compose_float :: (negative: bool, significand: u64, exponent: s64) -> float64 #no_context {
    sign := ifx negative then SIGN_BIT else 0;
    if significand == 0 return from_bits(sign);

    m := significand;
    e := exponent;

    while m < IMPLICIT_BIT && e > -1074 {
        m <<= 1;
        e -= 1;
    }

    if m < IMPLICIT_BIT return from_bits(sign | m); // subnormal: e == -1074

    return from_bits(sign | ((cast(u64) (e + 1075)) << 52) | (m & FRACTION_BITS));
}

// A value rounded to a format: significand * 2^exponent, or an overflow to infinity.
Rounded :: struct {
    negative: bool;
    infinite: bool;
    high: u64; // significand, at most 128 bits
    low: u64;
    exponent: s64;
}

// Position of the highest set bit of `a`, -1 when it is zero.
highest_bit :: (a: *Wide) -> s64 #no_context {
    for < i: 0..LIMBS - 1 {
        if a.*[i] != 0 return i * 64 + highest_bit(a.*[i]);
    }

    return -1;
}

highest_bit :: (word: u64) -> s64 #no_context {
    if word == 0 return -1;
    top := 63;
    while (word >> cast(u64) top) == 0 top -= 1;
    return top;
}

bit_length :: (high: u64, low: u64) -> s64 #no_context {
    if high != 0 return 65 + highest_bit(high);
    return 1 + highest_bit(low);
}

shift_left :: (high: u64, low: u64, count: s64) -> u64, u64 #no_context {
    if count == 0 return high, low;
    if count >= 128 return 0, 0;
    if count >= 64 return low << cast(u64) (count - 64), 0;
    return (high << cast(u64) count) | (low >> cast(u64) (64 - count)), low << cast(u64) count;
}

shift_right :: (high: u64, low: u64, count: s64) -> u64, u64 #no_context {
    if count == 0 return high, low;
    if count >= 128 return 0, 0;
    if count >= 64 return 0, high >> cast(u64) (count - 64);
    return high >> cast(u64) count, (low >> cast(u64) count) | (high << cast(u64) (64 - count));
}

// The full 128-bit product of two u64s, from 32-bit halves.
multiply_wide :: (a: u64, b: u64) -> high: u64, low: u64 #no_context {
    a_low := a & 0xffff_ffff;
    a_high := a >> 32;
    b_low := b & 0xffff_ffff;
    b_high := b >> 32;
    low_low := a_low * b_low;
    high_low := a_high * b_low;
    low_high := a_low * b_high;
    high_high := a_high * b_high;
    // The middle column: each part < 2^64, and their sum with the carry-in is kept in two words.
    middle := (low_low >> 32) + (high_low & 0xffff_ffff) + (low_high & 0xffff_ffff);
    low := (middle << 32) | (low_low & 0xffff_ffff);
    high := high_high + (high_low >> 32) + (low_high >> 32) + (middle >> 32);

    return high, low;
}

// Signed sum of two magnitudes, left in `a`: the sum's sign, and whether it is exactly zero.
combine :: (a: *Wide, a_negative: bool, b: *Wide, b_negative: bool) -> negative: bool, zero: bool #no_context #no_aoc {
    if a_negative == b_negative {
        for i: 0..LIMBS - 1 {
            if b.*[i] != 0 add_shifted(a, 0, b.*[i], i * 64);
        }

        return a_negative, false;
    }

    order := compare_wide(a, b);
    if order == 0 return false, true;

    if order > 0 {
        subtract_wide(a, b);
        return a_negative, false;
    }

    subtract_wide(b, a);
    a.* = b.*;

    return b_negative, false;
}

// value * 2^base rounded to nearest, ties to even, at `format`.
round_wide :: (value: *Wide, base: s64, negative: bool, format: Fused_Format) -> Rounded #no_context #no_aoc {
    result: Rounded;
    result.negative = negative;
    top := highest_bit(value);
    if top < 0 return result;

    // The kept bits end at `lsb`, the exponent of the result's last significand bit.
    lsb := base + top - (format.precision - 1);
    if lsb < format.lowest_exponent lsb = format.lowest_exponent;

    drop := lsb - base;
    high, low: u64;

    if drop <= 0 {
        // Fewer bits than the precision: all of them are kept.
        high, low = shift_left(value.*[1], value.*[0], -drop);
    } else {
        kept := top - drop + 1;
        if kept > 0 {
            low = wide_bits(value, drop);
            high = wide_bits(value, drop + 64);

            if kept < 64 {
                low &= (ONE << cast(u64) kept) - 1;
                high = 0;
            } else if kept < 128 {
                high &= (ONE << cast(u64) (kept - 64)) - 1;
            }
        }

        half := wide_bit(value, drop - 1);
        if half != 0 && (any_below(value, drop - 1) || (low & 1) != 0) {
            low += 1;
            if low == 0 high += 1;
        }

        // Rounding up carried to 2^precision: one place up.
        if bit_length(high, low) > format.precision {
            high, low = shift_right(high, low, 1);
            lsb += 1;
        }
    }

    length := bit_length(high, low);
    if length > 0 && lsb + length - 1 > format.highest_exponent result.infinite = true;

    result.high = high;
    result.low = low;
    result.exponent = lsb;

    return result;
}

// IEEE binary128.

// As it sits in memory: the word order is the target's byte order.
Quad :: struct {
    #if BIG_ENDIAN {
        high: u64;
        low: u64;
    } else {
        low: u64;
        high: u64;
    }
}

QUAD_FORMAT :: Fused_Format.{ 113, -16494, 16383 };
QUAD_FRACTION_HIGH: u64 : 0x0000_ffff_ffff_ffff;
QUAD_IMPLICIT_HIGH: u64 : 0x0001_0000_0000_0000;
QUAD_INFINITY_HIGH: u64 : 0x7fff_0000_0000_0000;
QUAD_QUIET_BIT: u64 : 0x0000_8000_0000_0000;
QUAD_DEFAULT_NAN :: Quad.{ low = 0, high = 0x7fff_8000_0000_0000 };

Quad_Kind :: enum u8 {
    ZERO;
    FINITE;
    INFINITE;
    NAN;
}

// A binary128 taken apart: a finite one is significand * 2^exponent.
Quad_Parts :: struct {
    kind: Quad_Kind;
    negative: bool;
    high: u64;
    low: u64;
    exponent: s64;
}

quad_parts :: (low: u64, high: u64) -> Quad_Parts #no_context {
    parts: Quad_Parts;
    parts.negative = (high & SIGN_BIT) != 0;
    biased := cast(s64) ((high >> 48) & 0x7fff);
    fraction := high & QUAD_FRACTION_HIGH;

    if biased == 0x7fff {
        parts.kind = ifx fraction != 0 || low != 0 then .NAN else .INFINITE;
        return parts;
    }

    parts.low = low;

    if biased == 0 {
        if fraction == 0 && low == 0 return parts;

        parts.kind = .FINITE;
        parts.high = fraction;
        parts.exponent = QUAD_FORMAT.lowest_exponent;

        return parts;
    }

    parts.kind = .FINITE;
    parts.high = fraction | QUAD_IMPLICIT_HIGH;
    parts.exponent = biased - 16495;

    return parts;
}

// The binary128 holding a rounded value.
quad_from :: (rounded: Rounded) -> Quad #no_context {
    sign := ifx rounded.negative then SIGN_BIT else 0;
    if rounded.infinite return .{ low = 0, high = sign | QUAD_INFINITY_HIGH };

    high := rounded.high;
    low := rounded.low;
    exponent := rounded.exponent;
    length := bit_length(high, low);

    if length == 0 return .{ low = 0, high = sign };

    // Normalize to 113 bits unless that would go below the smallest exponent (subnormal).
    shift := QUAD_FORMAT.precision - length;
    room := exponent - QUAD_FORMAT.lowest_exponent;

    if shift > room shift = room;

    if shift > 0 {
        high, low = shift_left(high, low, shift);
        exponent -= shift;
    }

    if bit_length(high, low) < QUAD_FORMAT.precision return .{ low = low, high = sign | high };

    return .{ low = low, high = sign | ((cast(u64) (exponent + 16495)) << 48) | (high & QUAD_FRACTION_HIGH) };
}

quiet :: (low: u64, high: u64) -> Quad #no_context {
    return .{ low = low, high = high | QUAD_QUIET_BIT };
}

// Rounds the exact value (high:low) * 2^exponent, which needs at most 128 bits, to binary128.
quad_from_exact :: (negative: bool, high: u64, low: u64, exponent: s64, format := QUAD_FORMAT) -> Quad #no_context {
    value: Wide;
    add_shifted(*value, high, low, 0);
    return quad_from(round_wide(*value, exponent, negative, format));
}

// The sum, product and quotient round once, at `format`: binary128's, or the narrower x87's (the
// result is then a binary128 that holds a value of that format).
quad_add :: (a_low: u64, a_high: u64, b_low: u64, b_high: u64, format := QUAD_FORMAT) -> Quad #no_context {
    a := quad_parts(a_low, a_high);
    b := quad_parts(b_low, b_high);

    if a.kind == .NAN return quiet(a_low, a_high);
    if b.kind == .NAN return quiet(b_low, b_high);

    if a.kind == .INFINITE {
        if b.kind == .INFINITE && a.negative != b.negative return QUAD_DEFAULT_NAN;
        return .{ low = a_low, high = a_high };
    }

    if b.kind == .INFINITE return .{ low = b_low, high = b_high };

    if a.kind == .ZERO {
        // -0 + -0 is -0; +0 + -0 is +0.
        if b.kind == .ZERO return .{ low = 0, high = ifx a.negative && b.negative then SIGN_BIT else 0 };
        return .{ low = b_low, high = b_high };
    }

    if b.kind == .ZERO return .{ low = a_low, high = a_high };

    // An addend more than 116 places below the other's top bit only decides rounding as a
    // nonzero sticky amount: any value below 2^(top - 115) rounds the same, so use 2^(top - 118)
    // and keep the accumulator short.
    a_top := a.exponent + bit_length(a.high, a.low) - 1;
    b_top := b.exponent + bit_length(b.high, b.low) - 1;

    if b_top < a_top - 116 {
        b.high = 0;
        b.low = 1;
        b.exponent = a_top - 118;
    } else if a_top < b_top - 116 {
        a.high = 0;
        a.low = 1;
        a.exponent = b_top - 118;
    }

    base := ifx a.exponent < b.exponent then a.exponent else b.exponent;
    left: Wide;
    right: Wide;

    add_shifted(*left, a.high, a.low, a.exponent - base);
    add_shifted(*right, b.high, b.low, b.exponent - base);
    negative, zero := combine(*left, a.negative, *right, b.negative);
    if zero return .{ low = 0, high = 0 };

    return quad_from(round_wide(*left, base, negative, format));
}

quad_multiply :: (a_low: u64, a_high: u64, b_low: u64, b_high: u64, format := QUAD_FORMAT) -> Quad #no_context {
    a := quad_parts(a_low, a_high);
    b := quad_parts(b_low, b_high);

    if a.kind == .NAN return quiet(a_low, a_high);
    if b.kind == .NAN return quiet(b_low, b_high);

    negative := a.negative != b.negative;
    sign := ifx negative then SIGN_BIT else 0;

    if a.kind == .INFINITE || b.kind == .INFINITE {
        if a.kind == .ZERO || b.kind == .ZERO return QUAD_DEFAULT_NAN;
        return .{ low = 0, high = sign | QUAD_INFINITY_HIGH };
    }

    if a.kind == .ZERO || b.kind == .ZERO return .{ low = 0, high = sign };

    // (a.high:a.low) * (b.high:b.low) as four 64-bit products, each a 128-bit term.
    product: Wide;
    high, low := multiply_wide(a.low, b.low);

    add_shifted(*product, high, low, 0);
    high, low = multiply_wide(a.high, b.low);
    add_shifted(*product, high, low, 64);
    high, low = multiply_wide(a.low, b.high);
    add_shifted(*product, high, low, 64);
    high, low = multiply_wide(a.high, b.high);
    add_shifted(*product, high, low, 128);

    return quad_from(round_wide(*product, a.exponent + b.exponent, negative, format));
}

quad_divide :: (a_low: u64, a_high: u64, b_low: u64, b_high: u64, format := QUAD_FORMAT) -> Quad #no_context #no_aoc {
    a := quad_parts(a_low, a_high);
    b := quad_parts(b_low, b_high);

    if a.kind == .NAN return quiet(a_low, a_high);
    if b.kind == .NAN return quiet(b_low, b_high);

    negative := a.negative != b.negative;
    sign := ifx negative then SIGN_BIT else 0;

    if a.kind == .INFINITE {
        if b.kind == .INFINITE return QUAD_DEFAULT_NAN;
        return .{ low = 0, high = sign | QUAD_INFINITY_HIGH };
    }

    if b.kind == .INFINITE return .{ low = 0, high = sign };

    if b.kind == .ZERO {
        if a.kind == .ZERO return QUAD_DEFAULT_NAN;
        return .{ low = 0, high = sign | QUAD_INFINITY_HIGH };
    }

    if a.kind == .ZERO return .{ low = 0, high = sign };

    // Both significands to exactly 113 bits, then 116 quotient bits by long division:
    // quotient = floor(dividend * 2^115 / divisor), between 2^114 and 2^116.
    a_shift := QUAD_FORMAT.precision - bit_length(a.high, a.low);

    a.high, a.low = shift_left(a.high, a.low, a_shift);
    b_shift := QUAD_FORMAT.precision - bit_length(b.high, b.low);

    b.high, b.low = shift_left(b.high, b.low, b_shift);
    remainder_high, remainder_low := a.high, a.low;
    quotient_high, quotient_low: u64;

    for 1..116 {
        quotient_high, quotient_low = shift_left(quotient_high, quotient_low, 1);

        if remainder_high > b.high || (remainder_high == b.high && remainder_low >= b.low) {
            borrow: u64 = ifx remainder_low < b.low then cast(u64) 1 else 0;
            remainder_low -= b.low;
            remainder_high = remainder_high - b.high - borrow;
            quotient_low |= 1;
        }

        remainder_high, remainder_low = shift_left(remainder_high, remainder_low, 1);
    }

    // A nonzero remainder becomes one more low bit, below every bit that decides rounding.
    quotient_high, quotient_low = shift_left(quotient_high, quotient_low, 1);
    if remainder_high != 0 || remainder_low != 0 quotient_low |= 1;

    exponent := (a.exponent - a_shift) - (b.exponent - b_shift) - 116;

    return quad_from_exact(negative, quotient_high, quotient_low, exponent, format);
}

// -1, 0 or 1 as a < b, a == b, a > b; 2 when either is NaN.
quad_compare :: (a_low: u64, a_high: u64, b_low: u64, b_high: u64) -> s32 #no_context {
    a := quad_parts(a_low, a_high);
    b := quad_parts(b_low, b_high);

    if a.kind == .NAN || b.kind == .NAN return 2;
    if a.kind == .ZERO && b.kind == .ZERO return 0;
    if a.negative != b.negative return cast(s32) ifx a.negative then -1 else 1;

    // Same sign: the bit patterns order the magnitudes.
    a_magnitude := a_high & ~SIGN_BIT;
    b_magnitude := b_high & ~SIGN_BIT;
    order: s32;

    if a_magnitude != b_magnitude order = cast(s32) ifx a_magnitude < b_magnitude then -1 else 1;
    else if a_low != b_low order = cast(s32) ifx a_low < b_low then -1 else 1;

    return ifx a.negative then -order else order;
}

// Toward zero, saturating at the type's bounds; NaN is 0.
quad_to_integer :: (low: u64, high: u64, minimum: s64, maximum: u64) -> negative: bool, magnitude: u64 #no_context #no_aoc {
    parts := quad_parts(low, high);
    if parts.kind == .NAN || parts.kind == .ZERO return false, 0;

    limit := ifx parts.negative then cast,no_check(u64) (-minimum) else maximum;
    if parts.kind == .INFINITE return parts.negative, limit;
    if parts.exponent + bit_length(parts.high, parts.low) > 64 return parts.negative, limit;

    value_high, value_low: u64;

    if parts.exponent >= 0 {
        value_high, value_low = shift_left(parts.high, parts.low, parts.exponent);
    } else {
        value_high, value_low = shift_right(parts.high, parts.low, -parts.exponent);
    }

    if value_high != 0 || value_low > limit return parts.negative, limit;

    return parts.negative, value_low;
}

// Narrowing rounds once, straight to the narrower format.
narrow :: (low: u64, high: u64, format: Fused_Format) -> float64 #no_context {
    parts := quad_parts(low, high);
    sign := ifx parts.negative then SIGN_BIT else 0;

    if parts.kind == {
        case .ZERO; return from_bits(sign);
        case .INFINITE; return from_bits(sign | 0x7ff0_0000_0000_0000);
        case .NAN; return from_bits(sign | 0x7ff8_0000_0000_0000 | ((high & QUAD_FRACTION_HIGH) << 4) | (low >> 60));
        case; // Other members deliberately do nothing.
    }

    value: Wide;

    add_shifted(*value, parts.high, parts.low, 0);
    rounded := round_wide(*value, parts.exponent, parts.negative, format);
    if rounded.infinite return from_bits(sign | 0x7ff0_0000_0000_0000);

    return compose_float(parts.negative, rounded.low, rounded.exponent);
}

// Integer <-> float conversions shared by the 128-bit integer and binary128 routines.

// The two's complement negation of high:low.
negate :: (high: u64, low: u64) -> u64, u64 #no_context #no_aoc {
    negated_low := ~low + 1;
    return ~high + (ifx negated_low == 0 then ONE else 0), negated_low;
}

// The magnitude of a 128-bit integer, and whether it is negative (only when `signed`).
magnitude :: (value: *Words, signed: bool) -> negative: bool, high: u64, low: u64 #no_context {
    if !signed || (value.high & SIGN_BIT) == 0 return false, value.high, value.low;
    high, low := negate(value.high, value.low);
    return true, high, low;
}

// `negative` high:low as a 128-bit integer.
signed_words :: (negative: bool, high: u64, low: u64) -> Words #no_context {
    if !negative return .{ low = low, high = high };
    negated_high, negated_low := negate(high, low);
    return .{ low = negated_low, high = negated_high };
}

// The float64 nearest to the integer high:low rounded at `format` (a float32 format gives a
// float64 that is exactly a float32).
integer_to_float :: (negative: bool, high: u64, low: u64, format: Fused_Format) -> float64 #no_context {
    if high == 0 && low == 0 return 0;

    value: Wide;

    add_shifted(*value, high, low, 0);
    rounded := round_wide(*value, 0, negative, format);
    if rounded.infinite return from_bits((ifx negative then SIGN_BIT else 0) | 0x7ff0_0000_0000_0000);

    return compose_float(negative, rounded.low, rounded.exponent);
}

// The integer part of significand * 2^exponent as a 128-bit integer: toward zero, saturating at
// the bounds of `s128` (`signed`) or `u128`.
saturate :: (negative: bool, significand_high: u64, significand_low: u64, exponent: s64, signed: bool) -> Words #no_context {
    if negative && !signed return .{ low = 0, high = 0 };

    length := bit_length(significand_high, significand_low) + exponent;
    room := ifx signed then 127 else 128;

    if length > room {
        if !signed return .{ low = 0xffff_ffff_ffff_ffff, high = 0xffff_ffff_ffff_ffff };
        if negative return .{ low = 0, high = SIGN_BIT };
        return .{ low = 0xffff_ffff_ffff_ffff, high = 0x7fff_ffff_ffff_ffff };
    }

    high, low: u64;

    if exponent >= 0 {
        high, low = shift_left(significand_high, significand_low, exponent);
    } else {
        high, low = shift_right(significand_high, significand_low, -exponent);
    }

    return signed_words(negative, high, low);
}

// float64 to a 128-bit integer: toward zero, saturating, NaN is 0.
float_to_words :: (x: float64, signed: bool) -> Words #no_context {
    bits := bits_of(x);
    negative := (bits & SIGN_BIT) != 0;

    if !is_finite(x) {
        if (bits & FRACTION_BITS) != 0 return .{ low = 0, high = 0 }; // NaN
        return saturate(negative, 0xffff_ffff_ffff_ffff, 0xffff_ffff_ffff_ffff, 128, signed);
    }

    if (bits & ~SIGN_BIT) == 0 return .{ low = 0, high = 0 };

    significand, exponent := split_float(x);

    return saturate(negative, 0, significand, exponent, signed);
}

// The low 128 bits of the product of two 128-bit magnitudes, and whether the full product needs
// more.
multiply_magnitudes :: (a_high: u64, a_low: u64, b_high: u64, b_low: u64) -> high: u64, low: u64, overflow: bool #no_context #no_aoc {
    high, low := multiply_wide(a_low, b_low);
    cross_a_high, cross_a := multiply_wide(a_high, b_low);
    cross_b_high, cross_b := multiply_wide(a_low, b_high);
    overflow := (a_high != 0 && b_high != 0) || cross_a_high != 0 || cross_b_high != 0;
    sum := high + cross_a;

    if sum < high overflow = true;

    total := sum + cross_b;

    if total < sum overflow = true;

    return total, low, overflow;
}

// Unsigned high:low / divisor by long division: the quotient and the remainder.
divide_magnitudes :: (high: u64, low: u64, divisor_high: u64, divisor_low: u64) -> quotient: Words, remainder: Words #no_context #no_aoc {
    if high == 0 && divisor_high == 0 {
        if divisor_low == 0 return .{ low = 0, high = 0 }, .{ low = 0, high = 0 };
        return .{ low = low / divisor_low, high = 0 }, .{ low = low % divisor_low, high = 0 };
    }

    quotient: Words;
    remainder_high, remainder_low: u64;

    for < bit: 0..127 {
        remainder_high, remainder_low = shift_left(remainder_high, remainder_low, 1);
        word := ifx bit >= 64 then high else low;

        remainder_low |= (word >> cast(u64) (bit % 64)) & 1;

        if remainder_high > divisor_high || (remainder_high == divisor_high && remainder_low >= divisor_low) {
            borrow: u64 = ifx remainder_low < divisor_low then ONE else 0;

            remainder_low -= divisor_low;
            remainder_high = remainder_high - divisor_high - borrow;

            if bit >= 64 quotient.high |= ONE << cast(u64) (bit - 64);
            else quotient.low |= ONE << cast(u64) bit;
        }
    }

    return quotient, .{ low = remainder_low, high = remainder_high };
}

// The quotient takes the operands' combined sign, the remainder the dividend's.
divide :: (dst: *Words, a: *Words, b: *Words, signed: bool, remainder: bool) #no_context {
    a_negative, a_high, a_low := magnitude(a, signed);
    b_negative, b_high, b_low := magnitude(b, signed);
    quotient, rest := divide_magnitudes(a_high, a_low, b_high, b_low);

    if remainder dst.* = signed_words(a_negative, rest.high, rest.low);
    else dst.* = signed_words(a_negative != b_negative, quotient.high, quotient.low);
}

// A binary128 to a 128-bit integer: toward zero, saturating, NaN is 0.
quad_to_words :: (low: u64, high: u64, signed: bool) -> Words #no_context {
    parts := quad_parts(low, high);
    if parts.kind == .NAN || parts.kind == .ZERO return .{ low = 0, high = 0 };
    if parts.kind == .INFINITE return saturate(parts.negative, 0xffff_ffff_ffff_ffff, 0xffff_ffff_ffff_ffff, 128, signed);

    return saturate(parts.negative, parts.high, parts.low, parts.exponent, signed);
}

// float64 to binary128 is exact.
extend :: (x: float64) -> Quad #no_context {
    bits := bits_of(x);
    sign := bits & SIGN_BIT;

    if !is_finite(x) {
        // Infinity, or NaN with its payload moved to the top of the wider fraction.
        fraction := bits & FRACTION_BITS;
        return .{ low = fraction << 60, high = sign | QUAD_INFINITY_HIGH | (fraction >> 4) };
    }

    if (bits & ~SIGN_BIT) == 0 return .{ low = 0, high = sign };

    significand, exponent := split_float(x);

    return quad_from_exact(sign != 0, 0, significand, exponent);
}

S64_MIN :: -0x7fff_ffff_ffff_ffff - 1;
S64_MAX :: 0x7fff_ffff_ffff_ffff;

// The entry points the compiler calls, through Runtime_Support. A 16-byte operand or result is
// passed by address.

// An `s128` or `u128` as it sits in memory: the low word first unless the target is big-endian.
Words :: struct {
    #if BIG_ENDIAN {
        high: u64;
        low: u64;
    } else {
        low: u64;
        high: u64;
    }
}

BIG_ENDIAN :: ARCHITECTURE == .S390X || ARCHITECTURE == .POWERPC64;

// The low 128 bits of the product, the same for `s128` and `u128`.
int128_multiply :: (dst: *Words, a: *Words, b: *Words) #c_call #no_aoc {
    high, low := multiply_wide(a.low, b.low);
    dst.* = .{ low = low, high = high + a.high * b.low + a.low * b.high };
}

s128_multiply_overflows :: (a: *Words, b: *Words) -> bool #c_call {
    a_negative, a_high, a_low := magnitude(a, true);
    b_negative, b_high, b_low := magnitude(b, true);
    high, low, overflow := multiply_magnitudes(a_high, a_low, b_high, b_low);

    if overflow return true;

    // A negative product may reach 2^127; a positive one stops below it.
    if a_negative != b_negative return high > SIGN_BIT || (high == SIGN_BIT && low != 0);

    return (high & SIGN_BIT) != 0;
}

u128_multiply_overflows :: (a: *Words, b: *Words) -> bool #c_call {
    _, _, overflow := multiply_magnitudes(a.high, a.low, b.high, b.low);
    return overflow;
}

s128_divide :: (dst: *Words, a: *Words, b: *Words) #c_call {
    divide(dst, a, b, true, false);
}

u128_divide :: (dst: *Words, a: *Words, b: *Words) #c_call {
    divide(dst, a, b, false, false);
}

s128_remainder :: (dst: *Words, a: *Words, b: *Words) #c_call {
    divide(dst, a, b, true, true);
}

u128_remainder :: (dst: *Words, a: *Words, b: *Words) #c_call {
    divide(dst, a, b, false, true);
}

// A shift by 128 or more gives 0, or the sign in every bit for `s128_shift_right`.
int128_shift_left :: (dst: *Words, a: *Words, amount: u64) #c_call {
    count := ifx amount > 128 then 128 else cast(s64) amount;
    high, low := shift_left(a.high, a.low, count);
    dst.* = .{ low = low, high = high };
}

u128_shift_right :: (dst: *Words, a: *Words, amount: u64) #c_call {
    count := ifx amount > 128 then 128 else cast(s64) amount;
    high, low := shift_right(a.high, a.low, count);
    dst.* = .{ low = low, high = high };
}

// For a negative value the arithmetic shift is the logical one between two complements.
s128_shift_right :: (dst: *Words, a: *Words, amount: u64) #c_call {
    count := ifx amount > 128 then 128 else cast(s64) amount;

    if (a.high & SIGN_BIT) == 0 {
        high, low := shift_right(a.high, a.low, count);
        dst.* = .{ low = low, high = high };
    } else {
        high, low := shift_right(~a.high, ~a.low, count);
        dst.* = .{ low = ~low, high = ~high };
    }
}

s128_from_float64 :: (dst: *Words, x: float64) #c_call {
    dst.* = float_to_words(x, true);
}

u128_from_float64 :: (dst: *Words, x: float64) #c_call {
    dst.* = float_to_words(x, false);
}

s128_to_float64 :: (a: *Words) -> float64 #c_call {
    negative, high, low := magnitude(a, true);
    return integer_to_float(negative, high, low, FLOAT64_FORMAT);
}

u128_to_float64 :: (a: *Words) -> float64 #c_call {
    return integer_to_float(false, a.high, a.low, FLOAT64_FORMAT);
}

s128_to_float32 :: (a: *Words) -> float32 #c_call {
    negative, high, low := magnitude(a, true);
    return cast(float32) integer_to_float(negative, high, low, FLOAT32_FORMAT);
}

u128_to_float32 :: (a: *Words) -> float32 #c_call {
    return cast(float32) integer_to_float(false, a.high, a.low, FLOAT32_FORMAT);
}

float128_add :: (dst: *Quad, a: *Quad, b: *Quad) #c_call {
    dst.* = quad_add(a.low, a.high, b.low, b.high);
}

float128_subtract :: (dst: *Quad, a: *Quad, b: *Quad) #c_call {
    dst.* = quad_add(a.low, a.high, b.low, b.high ^ SIGN_BIT);
}

float128_multiply :: (dst: *Quad, a: *Quad, b: *Quad) #c_call {
    dst.* = quad_multiply(a.low, a.high, b.low, b.high);
}

float128_divide :: (dst: *Quad, a: *Quad, b: *Quad) #c_call {
    dst.* = quad_divide(a.low, a.high, b.low, b.high);
}

float128_negate :: (dst: *Quad, a: *Quad) #c_call {
    dst.* = .{ low = a.low, high = a.high ^ SIGN_BIT };
}

// -1, 0 or 1 as a < b, a == b, a > b; 2 when either is NaN.
float128_compare :: (a: *Quad, b: *Quad) -> s32 #c_call {
    return quad_compare(a.low, a.high, b.low, b.high);
}

float128_from_float64 :: (dst: *Quad, x: float64) #c_call {
    dst.* = extend(x);
}

float128_from_float32 :: (dst: *Quad, x: float32) #c_call {
    dst.* = extend(x);
}

float128_from_s64 :: (dst: *Quad, x: s64) #c_call #no_aoc {
    magnitude := ifx x < 0 then 0 - cast,no_check(u64) x else cast(u64) x;
    dst.* = quad_from_exact(x < 0, 0, magnitude, 0);
}

float128_from_u64 :: (dst: *Quad, x: u64) #c_call {
    dst.* = quad_from_exact(false, 0, x, 0);
}

float128_from_s128 :: (dst: *Quad, a: *Words) #c_call {
    negative, high, low := magnitude(a, true);
    dst.* = quad_from_exact(negative, high, low, 0);
}

float128_from_u128 :: (dst: *Quad, a: *Words) #c_call {
    dst.* = quad_from_exact(false, a.high, a.low, 0);
}

float128_to_float64 :: (a: *Quad) -> float64 #c_call {
    return narrow(a.low, a.high, FLOAT64_FORMAT);
}

// The float64 from `narrow` is exactly a float32 here.
float128_to_float32 :: (a: *Quad) -> float32 #c_call {
    return cast(float32) narrow(a.low, a.high, FLOAT32_FORMAT);
}

float128_to_s64 :: (a: *Quad) -> s64 #c_call #no_aoc {
    negative, magnitude := quad_to_integer(a.low, a.high, S64_MIN, cast(u64) S64_MAX);
    if negative return cast,no_check(s64) (0 - magnitude);
    return cast,no_check(s64) magnitude;
}

float128_to_u64 :: (a: *Quad) -> u64 #c_call {
    negative, magnitude := quad_to_integer(a.low, a.high, 0, 0xffff_ffff_ffff_ffff);
    if negative return 0;
    return magnitude;
}

float128_to_s128 :: (dst: *Words, a: *Quad) #c_call {
    dst.* = quad_to_words(a.low, a.high, true);
}

float128_to_u128 :: (dst: *Words, a: *Quad) #c_call {
    dst.* = quad_to_words(a.low, a.high, false);
}

// IEEE binary16 (`float16`). A half widens exactly to float64, and the sum, difference and
// product of two halves are exact there, so each operation computes in float64 and rounds once
// in `half_from_float64`. A quotient is rounded twice, first to 53 bits, which gives the same
// half: 53 is more than twice the half's 11 bits plus two.

FLOAT16_FORMAT :: Fused_Format.{ 11, -24, 15 };

// The half nearest `x`, ties to even: from 65520 up it is infinity, up to 2^-25 zero. A NaN
// keeps its sign and top payload bits and is made quiet.
half_from_float64 :: (x: float64) -> u16 #no_context {
    bits := bits_of(x);
    sign := cast(u16) ((bits >> 48) & 0x8000);
    magnitude := bits & ~SIGN_BIT;

    if magnitude >= 0x7ff0_0000_0000_0000 {
        if magnitude == 0x7ff0_0000_0000_0000 return sign | 0x7c00;
        return sign | 0x7e00 | cast(u16) ((magnitude >> 42) & 0x3ff);
    }

    exponent := cast(s64) (magnitude >> 52) - 1023;

    if exponent > 15 return sign | 0x7c00;
    if exponent < -25 return sign;

    // The half's last bit is 2^unit: 10 bits below the leading one, or 2^-24 for a subnormal.
    significand := (magnitude & FRACTION_BITS) | IMPLICIT_BIT;
    unit := ifx exponent < -14 then -24 else exponent - 10;
    shift := unit - (exponent - 52);
    rounded := significand >> shift;
    tail := significand & ((ONE << shift) - 1);
    halfway := ONE << (shift - 1);

    if tail > halfway || (tail == halfway && (rounded & 1) != 0) rounded += 1;

    // A normal `rounded` holds the leading one, which adds one to the exponent field; a carry
    // out of the significand moves to the next exponent, up to infinity.
    encoded := rounded;
    if exponent >= -14 encoded += cast(u64) (exponent + 14) << 10;
    if encoded >= 0x7c00 return sign | 0x7c00;

    return sign | cast(u16) encoded;
}

// The value of half `bits`, exactly.
half_to_float64 :: (bits: u16) -> float64 #no_context {
    sign := (cast(u64) (bits & 0x8000)) << 48;
    exponent := cast(u64) ((bits >> 10) & 0x1f);
    fraction := cast(u64) (bits & 0x3ff);

    if exponent == 0x1f return from_bits(sign | 0x7ff0_0000_0000_0000 | (fraction << 42));

    if exponent == 0 {
        // A subnormal: `fraction` units of 2^-24.
        magnitude := cast(float64) fraction * 0h3E70000000000000;
        return from_bits(sign | bits_of(magnitude));
    }

    return from_bits(sign | ((exponent + 1008) << 52) | (fraction << 42));
}

float16_add :: (dst: *u16, a: *u16, b: *u16) #c_call {
    dst.* = half_from_float64(half_to_float64(a.*) + half_to_float64(b.*));
}

float16_subtract :: (dst: *u16, a: *u16, b: *u16) #c_call {
    dst.* = half_from_float64(half_to_float64(a.*) - half_to_float64(b.*));
}

float16_multiply :: (dst: *u16, a: *u16, b: *u16) #c_call {
    dst.* = half_from_float64(half_to_float64(a.*) * half_to_float64(b.*));
}

float16_divide :: (dst: *u16, a: *u16, b: *u16) #c_call {
    dst.* = half_from_float64(half_to_float64(a.*) / half_to_float64(b.*));
}

float16_negate :: (dst: *u16, a: *u16) #c_call {
    dst.* = a.* ^ 0x8000;
}

// -1, 0 or 1 for the order, 2 when either is NaN.
float16_compare :: (a: *u16, b: *u16) -> s32 #c_call {
    x, y := half_to_float64(a.*), half_to_float64(b.*);
    if x < y return -1;
    if x > y return 1;
    // jailint: allow(float_equality): IEEE equality is the comparison being implemented
    if x == y return 0;

    return 2;
}

float16_from_float64 :: (dst: *u16, x: float64) #c_call {
    dst.* = half_from_float64(x);
}

// Widening to float64 is exact, so this rounds once.
float16_from_float32 :: (dst: *u16, x: float32) #c_call {
    dst.* = half_from_float64(x);
}

// An integer past 2^53 rounds on its way to float64, but every such value is far past the
// largest half, so it still becomes infinity.
float16_from_s64 :: (dst: *u16, x: s64) #c_call {
    dst.* = half_from_float64(cast(float64) x);
}

float16_from_u64 :: (dst: *u16, x: u64) #c_call {
    dst.* = half_from_float64(cast(float64) x);
}

float16_from_s128 :: (dst: *u16, a: *Words) #c_call {
    dst.* = half_from_float64(s128_to_float64(a));
}

float16_from_u128 :: (dst: *u16, a: *Words) #c_call {
    dst.* = half_from_float64(u128_to_float64(a));
}

float16_to_float64 :: (a: *u16) -> float64 #c_call {
    return half_to_float64(a.*);
}

float16_to_float32 :: (a: *u16) -> float32 #c_call {
    return cast(float32) half_to_float64(a.*);
}

// `narrow` rounds once, straight to a half's precision and range; the float64 it gives is a
// half, which `half_from_float64` encodes exactly.
float128_to_float16 :: (dst: *u16, a: *Quad) #c_call {
    dst.* = half_from_float64(narrow(a.low, a.high, FLOAT16_FORMAT));
}

// The x87's 80 bits: a significand with its leading bit written out, then the sign and exponent.
Long_Double_Bits :: struct {
    significand: u64;
    sign_exponent: u16;
}

// An x87 value has binary128's exponent range and bias, and its significand fits in binary128's
// fraction, so it is exactly that binary128, which `narrow` rounds once.
long_double_to_float16 :: (dst: *u16, a: *Long_Double_Bits) #c_call {
    fraction := a.significand & ~SIGN_BIT;
    high := ((cast(u64) a.sign_exponent) << 48) | (fraction >> 15);
    dst.* = half_from_float64(narrow(fraction << 49, high, FLOAT16_FORMAT));
}

// The x87's format: 64 significand bits, binary128's exponent range.
X87_FORMAT :: Fused_Format.{ 64, -16445, 16383 };

// What the x87 gives for an invalid operation: the negative quiet NaN with the empty payload.
X87_DEFAULT_NAN :: Quad.{ low = 0, high = 0xffff_8000_0000_0000 };

// An x87 value as the binary128 that holds it exactly. A pseudo-denormal (zero exponent field,
// leading bit set) is the smallest normal's range, so it takes that exponent.
x87_widen :: (a: *Long_Double_Bits) -> Quad #no_context {
    fraction := a.significand & ~SIGN_BIT;
    sign_exponent := cast(u64) a.sign_exponent;

    if (sign_exponent & 0x7fff) == 0 && (a.significand & SIGN_BIT) != 0 sign_exponent |= 1;

    return .{ low = fraction << 49, high = (sign_exponent << 48) | (fraction >> 15) };
}

// Whether the x87 rejects `a` as an operand: a nonzero exponent field with the leading bit clear
// (an unnormal, a pseudo-NaN or a pseudo-infinity).
x87_unsupported :: (a: *Long_Double_Bits) -> bool #no_context {
    return (a.sign_exponent & 0x7fff) != 0 && (a.significand & SIGN_BIT) == 0;
}

// A binary128 holding a value of the x87's format, as the x87 writes it: the leading bit of the
// significand is written out unless the value is zero or subnormal.
x87_store :: (dst: *Long_Double_Bits, value: Quad) #no_context {
    biased := (value.high >> 48) & 0x7fff;
    fraction := ((value.high & QUAD_FRACTION_HIGH) << 15) | (value.low >> 49);

    dst.significand = fraction | ifx biased != 0 then SIGN_BIT else 0;
    dst.sign_exponent = cast(u16) (value.high >> 48);
}

is_nan :: (value: Quad) -> bool #no_context {
    return quad_parts(value.low, value.high).kind == .NAN;
}

// With two NaN operands the x87 gives the one with the larger significand, quieted; for equal
// significands, the positive one.
x87_nan_operands :: (a: Quad, b: Quad) -> Quad, Quad #no_context {
    if !is_nan(a) || !is_nan(b) return a, b;

    a_fraction := a.high & QUAD_FRACTION_HIGH;
    b_fraction := b.high & QUAD_FRACTION_HIGH;

    if b_fraction > a_fraction || (b_fraction == a_fraction && b.low > a.low) return b, b;

    // The same significand: the positive one.
    if b_fraction == a_fraction && b.low == a.low && (a.high & SIGN_BIT) != 0 return b, b;

    return a, a;
}

// `operation`: 0 adds, 1 multiplies, 2 divides.
x87_arithmetic :: (dst: *Long_Double_Bits, a: *Long_Double_Bits, b: *Long_Double_Bits, operation: s64, negate_b: bool) #no_context {
    if x87_unsupported(a) || x87_unsupported(b) {
        x87_store(dst, X87_DEFAULT_NAN);
        return;
    }

    left, right := x87_nan_operands(x87_widen(a), x87_widen(b));
    inputs_nan := is_nan(left) || is_nan(right);

    if negate_b && !is_nan(right) right.high ^= SIGN_BIT;

    result: Quad;

    if operation == {
        case 0; result = quad_add(left.low, left.high, right.low, right.high, X87_FORMAT);
        case 1; result = quad_multiply(left.low, left.high, right.low, right.high, X87_FORMAT);
        case; result = quad_divide(left.low, left.high, right.low, right.high, X87_FORMAT);
    }

    if !inputs_nan && is_nan(result) result = X87_DEFAULT_NAN;

    x87_store(dst, result);
}

long_double_add :: (dst: *Long_Double_Bits, a: *Long_Double_Bits, b: *Long_Double_Bits) #c_call {
    x87_arithmetic(dst, a, b, 0, false);
}

long_double_subtract :: (dst: *Long_Double_Bits, a: *Long_Double_Bits, b: *Long_Double_Bits) #c_call {
    x87_arithmetic(dst, a, b, 0, true);
}

long_double_multiply :: (dst: *Long_Double_Bits, a: *Long_Double_Bits, b: *Long_Double_Bits) #c_call {
    x87_arithmetic(dst, a, b, 1, false);
}

long_double_divide :: (dst: *Long_Double_Bits, a: *Long_Double_Bits, b: *Long_Double_Bits) #c_call {
    x87_arithmetic(dst, a, b, 2, false);
}

long_double_negate :: (dst: *Long_Double_Bits, a: *Long_Double_Bits) #c_call {
    dst.* = .{ significand = a.significand, sign_exponent = a.sign_exponent ^ 0x8000 };
}

// -1, 0 or 1 as a < b, a == b, a > b; 2 when either is NaN.
long_double_compare :: (a: *Long_Double_Bits, b: *Long_Double_Bits) -> s32 #c_call {
    left := x87_widen(a);
    right := x87_widen(b);

    return quad_compare(left.low, left.high, right.low, right.high);
}

// Loading a float quiets a signalling NaN.
x87_from_float64 :: (dst: *Long_Double_Bits, x: float64) #no_context {
    value := extend(x);
    if is_nan(value) value = quiet(value.low, value.high);

    x87_store(dst, value);
}

long_double_from_float64 :: (dst: *Long_Double_Bits, x: float64) #c_call {
    x87_from_float64(dst, x);
}

long_double_from_float32 :: (dst: *Long_Double_Bits, x: float32) #c_call {
    x87_from_float64(dst, x);
}

long_double_from_s64 :: (dst: *Long_Double_Bits, x: s64) #c_call #no_aoc {
    magnitude := ifx x < 0 then 0 - cast,no_check(u64) x else cast(u64) x;
    x87_store(dst, quad_from_exact(x < 0, 0, magnitude, 0, X87_FORMAT));
}

long_double_from_u64 :: (dst: *Long_Double_Bits, x: u64) #c_call {
    x87_store(dst, quad_from_exact(false, 0, x, 0, X87_FORMAT));
}

long_double_from_s128 :: (dst: *Long_Double_Bits, a: *Words) #c_call {
    negative, high, low := magnitude(a, true);
    x87_store(dst, quad_from_exact(negative, high, low, 0, X87_FORMAT));
}

long_double_from_u128 :: (dst: *Long_Double_Bits, a: *Words) #c_call {
    x87_store(dst, quad_from_exact(false, a.high, a.low, 0, X87_FORMAT));
}

long_double_to_float64 :: (a: *Long_Double_Bits) -> float64 #c_call {
    value := x87_widen(a);
    return narrow(value.low, value.high, FLOAT64_FORMAT);
}

long_double_to_float32 :: (a: *Long_Double_Bits) -> float32 #c_call {
    value := x87_widen(a);
    return cast(float32) narrow(value.low, value.high, FLOAT32_FORMAT);
}

long_double_to_s64 :: (a: *Long_Double_Bits) -> s64 #c_call #no_aoc {
    value := x87_widen(a);
    negative, magnitude := quad_to_integer(value.low, value.high, S64_MIN, cast(u64) S64_MAX);
    if negative return cast,no_check(s64) (0 - magnitude);
    return cast,no_check(s64) magnitude;
}

long_double_to_u64 :: (a: *Long_Double_Bits) -> u64 #c_call {
    value := x87_widen(a);
    negative, magnitude := quad_to_integer(value.low, value.high, 0, 0xffff_ffff_ffff_ffff);
    if negative return 0;
    return magnitude;
}

long_double_to_s128 :: (dst: *Words, a: *Long_Double_Bits) #c_call {
    value := x87_widen(a);
    dst.* = quad_to_words(value.low, value.high, true);
}

long_double_to_u128 :: (dst: *Words, a: *Long_Double_Bits) #c_call {
    value := x87_widen(a);
    dst.* = quad_to_words(value.low, value.high, false);
}
