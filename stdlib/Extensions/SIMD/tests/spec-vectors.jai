// Results the public specifications give, written out by hand, and the properties they imply:
// the saturation tables of Intel's PADDSB, PADDUSB, PSUBSB and PSUBUSB (and the 16, 32 and 64-bit
// forms of Arm's SQADD, UQADD, SQSUB and UQSUB), the IEEE 754-2019 results for NaN, signed zero and
// infinity in min, max, abs, sqrt and the comparisons, Intel's MINPS and MAXPS operand order, the
// Arm TBL and WebAssembly i8x16.swizzle lookup, PMOVMSKB, PSHUFD, PUNPCKLBW, PALIGNR, and the
// conversion and bit patterns of IEEE 754 binary32 and binary64.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/SIMD";
#import "Math";

// The bytes of `got`'s lanes against the bit patterns `want`.
spec_bits :: (got: Vector($T, $N), want: [N] u64, what: string, loc := #caller_location) -> bool {
    for 0..N - 1 {
        lane := got.lanes[it];
        pattern: u64;

        #if size_of(T) == 1 pattern = (cast(*u8) *lane).*;
        else #if size_of(T) == 2 pattern = (cast(*u16) *lane).*;
        else #if size_of(T) == 4 pattern = (cast(*u32) *lane).*;
        else pattern = (cast(*u64) *lane).*;

        if pattern != want[it] {
            return expect(false, tprint("%: lane % is 0x%, want 0x%", what, it, formatInt(pattern, base = 16), formatInt(want[it], base = 16)), loc);
        }
    }

    return true;
}

spec_values :: (got: Vector($T, $N), want: [N] T, what: string, loc := #caller_location) -> bool {
    for 0..N - 1 {
        if got.lanes[it] != want[it] {
            return expect(false, tprint("%: lane % is %, want %", what, it, got.lanes[it], want[it]), loc);
        }
    }

    return true;
}

// ---- saturation (Intel SDM PADDSB/PADDUSB/PSUBSB/PSUBUSB; Arm SQADD/UQADD/SQSUB/UQSUB) ----

saturation_bytes :: () {
    // PADDSB: 127 + 1 and -128 + -1 stay at the ends; 100 + 100 and -100 + -100 clamp.
    a := s8x16.{ .[127, -128, 100, -100, 127, -128, 0, 1, -1, 64, 63, -64, -65, 127, -128, 5] };
    b := s8x16.{ .[1, -1, 100, -100, -128, 127, 0, 1, -1, 64, 64, -64, -64, 0, 0, -5] };

    spec_values(saturating_add(a, b), .[127, -128, 127, -128, -1, -1, 0, 2, -2, 127, 127, -128, -128, 127, -128, 0], "PADDSB");

    // PSUBSB: -128 - 1 stays; 127 - -1 clamps; 0 - -128 clamps to 127.
    c := s8x16.{ .[-128, 127, 0, 0, 127, -128, 10, -10, 1, -1, 0, 100, -100, 50, -50, 0] };
    d := s8x16.{ .[1, -1, -128, 127, 127, -128, -118, 118, 1, -1, 0, -100, 100, -100, 100, 0] };

    spec_values(saturating_sub(c, d), .[-128, 127, 127, -127, 0, 0, 127, -128, 0, 0, 0, 127, -128, 127, -128, 0], "PSUBSB");

    // PADDUSB: 200 + 100 clamps to 255; PSUBUSB: 5 - 6 clamps to 0.
    e := u8x16.{ .[200, 255, 255, 0, 128, 128, 1, 254, 100, 0, 0, 255, 17, 250, 6, 80] };
    f := u8x16.{ .[100, 1, 255, 0, 127, 128, 255, 1, 155, 255, 1, 0, 17, 5, 5, 80] };

    spec_values(saturating_add(e, f), .[255, 255, 255, 0, 255, 255, 255, 255, 255, 255, 1, 255, 34, 255, 11, 160], "PADDUSB");
    spec_values(saturating_sub(e, f), .[100, 254, 0, 0, 1, 0, 0, 253, 0, 0, 0, 255, 0, 245, 1, 0], "PSUBUSB");
}

// Every pair of bytes: the sum and difference clamp to the range of the type.
saturation_every_byte_pair :: () {
    for b: 0..255 {
        for start: 0..3 {
            ua: u8x64;
            ub: u8x64;
            sa: Vector(s8, 64);
            sb: Vector(s8, 64);

            for 0..63 {
                x := start * 64 + it;

                ua.lanes[it] = cast(u8) x;
                ub.lanes[it] = cast(u8) b;
                sa.lanes[it] = cast,no_check(s8) x;
                sb.lanes[it] = cast,no_check(s8) b;
            }

            uadd := saturating_add(ua, ub);
            usub := saturating_sub(ua, ub);
            sadd := saturating_add(sa, sb);
            ssub := saturating_sub(sa, sb);

            for 0..63 {
                x := start * 64 + it;
                signed_x := x - ifx x >= 128 then 256 else 0;
                signed_b := b - ifx b >= 128 then 256 else 0;

                want_uadd := ifx x + b > 255 then 255 else x + b;
                want_usub := ifx x < b then 0 else x - b;
                want_sadd := clamp_s8(signed_x + signed_b);
                want_ssub := clamp_s8(signed_x - signed_b);

                if uadd.lanes[it] != want_uadd || usub.lanes[it] != want_usub || sadd.lanes[it] != want_sadd || ssub.lanes[it] != want_ssub {
                    expect(false, tprint("u8/s8 saturation of % and %: got % % % %, want % % % %", x, b, uadd.lanes[it], usub.lanes[it], sadd.lanes[it], ssub.lanes[it], want_uadd, want_usub, want_sadd, want_ssub));
                    return;
                }
            }
        }
    }
}

clamp_s8 :: (x: int) -> s8 {
    if x > 127 return 127;
    if x < -128 return -128;
    return cast(s8) x;
}

saturation_wider_lanes :: () {
    // PADDSW / PADDUSW / PSUBSW / PSUBUSW.
    spec_values(saturating_add(s16x8.{ .[32767, -32768, 30000, -30000, 1, -1, 32767, 0] }, s16x8.{ .[1, -1, 30000, -30000, 1, -1, -32768, 0] }), .[32767, -32768, 32767, -32768, 2, -2, -1, 0], "PADDSW");
    spec_values(saturating_sub(s16x8.{ .[-32768, 32767, 0, 0, -1, 1, 100, -100] }, s16x8.{ .[1, -1, -32768, 32767, 32767, -32768, 100, -100] }), .[-32768, 32767, 32767, -32767, -32768, 32767, 0, 0], "PSUBSW");
    spec_values(saturating_add(u16x8.{ .[65535, 65535, 1, 0, 40000, 32768, 32767, 65534] }, u16x8.{ .[1, 65535, 65534, 0, 40000, 32768, 32768, 1] }), .[65535, 65535, 65535, 0, 65535, 65535, 65535, 65535], "PADDUSW");
    spec_values(saturating_sub(u16x8.{ .[0, 1, 65535, 5, 5, 6, 32768, 100] }, u16x8.{ .[1, 2, 65535, 6, 5, 5, 32769, 99] }), .[0, 0, 0, 0, 0, 1, 0, 1], "PSUBUSW");

    // The 32 and 64-bit forms (Arm SQADD, SQSUB, UQADD, UQSUB on 32-bit and 64-bit elements).
    spec_values(saturating_add(s32x4.{ .[2147483647, -2147483648, 2147483646, -1] }, s32x4.{ .[1, -1, 1, 1] }), .[2147483647, -2147483648, 2147483647, 0], "SQADD s32");
    spec_values(saturating_sub(s32x4.{ .[-2147483648, 2147483647, 0, 0] }, s32x4.{ .[1, -1, -2147483648, 2147483647] }), .[-2147483648, 2147483647, 2147483647, -2147483647], "SQSUB s32");
    spec_values(saturating_add(u32x4.{ .[4294967295, 4294967295, 1, 4000000000] }, u32x4.{ .[1, 4294967295, 4294967294, 294967295] }), .[4294967295, 4294967295, 4294967295, 4294967295], "UQADD u32");
    spec_values(saturating_sub(u32x4.{ .[0, 5, 4294967295, 7] }, u32x4.{ .[1, 6, 4294967295, 6] }), .[0, 0, 0, 1], "UQSUB u32");

    smax: s64 = 9223372036854775807;
    smin: s64 = -9223372036854775807 - 1;

    spec_values(saturating_add(s64x2.{ .[smax, smin] }, s64x2.{ .[1, -1] }), .[smax, smin], "SQADD s64");
    spec_values(saturating_sub(s64x2.{ .[smin, smax] }, s64x2.{ .[1, -1] }), .[smin, smax], "SQSUB s64");
    spec_values(saturating_sub(s64x2.{ .[0, 0] }, s64x2.{ .[smin, smax] }), .[smax, -smax], "0 - MIN clamps");

    umax: u64 = 0xFFFF_FFFF_FFFF_FFFF;

    spec_values(saturating_add(u64x2.{ .[umax, 1] }, u64x2.{ .[1, umax - 1] }), .[umax, umax], "UQADD u64");
    spec_values(saturating_sub(u64x2.{ .[0, umax] }, u64x2.{ .[1, umax] }), .[0, 0], "UQSUB u64");
    spec_values(saturating_sub(u64x2.{ .[umax, 0x8000_0000_0000_0000] }, u64x2.{ .[1, 0x8000_0000_0000_0001] }), .[umax - 1, 0], "UQSUB u64 across the top bit");
}

// ---- IEEE 754-2019 ----

F32_ONE :: 0x3F80_0000;
F32_NEG_ZERO :: 0x8000_0000;
F32_INF :: 0x7F80_0000;
F32_NEG_INF :: 0xFF80_0000;
F32_NAN :: 0x7FC0_0000;
F64_NEG_ZERO :: 0x8000_0000_0000_0000;
F64_INF :: 0x7FF0_0000_0000_0000;
F64_NAN :: 0x7FF8_0000_0000_0000;

f32_from_bits :: (bits: u32) -> float32 {
    x: float32;
    memcpy(*x, *bits, 4);
    return x;
}

f64_from_bits :: (bits: u64) -> float64 {
    x: float64;
    memcpy(*x, *bits, 8);
    return x;
}

// Intel's MINPS and MAXPS return the second operand when either is a NaN and when both are zeros of
// either sign (Intel SDM, MINPS). min(a, b) takes lanes from `b` unless `a < b`; max unless `a > b`.
min_max_special_values :: () {
    nan := f32_from_bits(F32_NAN);
    neg_zero := f32_from_bits(F32_NEG_ZERO);
    inf := f32_from_bits(F32_INF);
    neg_inf := f32_from_bits(F32_NEG_INF);

    a := f32x4.{ .[nan, 1, 0, neg_zero] };
    b := f32x4.{ .[1, nan, neg_zero, 0] };

    low := min(a, b);
    high := max(a, b);

    // A NaN in the first operand gives the second; a NaN in the second gives that NaN.
    spec_bits(low, .[0x3F80_0000, F32_NAN, F32_NEG_ZERO, 0], "min with NaN and zeros");
    spec_bits(high, .[0x3F80_0000, F32_NAN, F32_NEG_ZERO, 0], "max with NaN and zeros");

    // Infinities order as the extremes.
    spec_bits(min(f32x4.{ .[inf, neg_inf, inf, neg_inf] }, f32x4.{ .[5, 5, inf, neg_inf] }), .[0x40A0_0000, F32_NEG_INF, F32_INF, F32_NEG_INF], "min with infinities");
    spec_bits(max(f32x4.{ .[inf, neg_inf, -5, neg_inf] }, f32x4.{ .[5, 5, neg_inf, 7] }), .[F32_INF, 0x40A0_0000, 0xC0A0_0000, 0x40E0_0000], "max with infinities");

    d_nan := f64_from_bits(F64_NAN);
    d_neg_zero := f64_from_bits(F64_NEG_ZERO);

    spec_bits(min(f64x2.{ .[d_nan, 0] }, f64x2.{ .[2, d_neg_zero] }), .[0x4000_0000_0000_0000, F64_NEG_ZERO], "f64 min with NaN and zeros");
    spec_bits(max(f64x2.{ .[2, d_neg_zero] }, f64x2.{ .[d_nan, 0] }), .[F64_NAN, 0], "f64 max with NaN and zeros");
}

// abs clears the sign bit (IEEE 754-2019 5.5.1), so -0 gives +0 and -inf gives +inf; the most
// negative integer has no positive twin and stays itself, as for PABSB.
abs_special_values :: () {
    neg_zero := f32_from_bits(F32_NEG_ZERO);
    neg_inf := f32_from_bits(F32_NEG_INF);

    spec_bits(abs(f32x4.{ .[neg_zero, neg_inf, -2.5, 3] }), .[0, F32_INF, 0x4020_0000, 0x4040_0000], "abs of floats");
    spec_bits(abs(f64x2.{ .[f64_from_bits(F64_NEG_ZERO), f64_from_bits(F64_INF | F64_NEG_ZERO)] }), .[0, F64_INF], "abs of doubles");

    nan := abs(f32x4.{ .[f32_from_bits(0xFFC0_0000), 0, 0, 0] });

    expect(nan.lanes[0] != nan.lanes[0], "abs of a NaN is a NaN");

    spec_values(abs(s8x16.{ .[-128, 127, -127, -1, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0] }), .[-128, 127, 127, 1, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], "PABSB");
    spec_values(abs(s32x4.{ .[-2147483648, -5, 5, 0] }), .[-2147483648, 5, 5, 0], "PABSD");
    spec_values(abs(s64x2.{ .[-9223372036854775807 - 1, -3] }), .[-9223372036854775807 - 1, 3], "abs of s64");
    spec_values(-s16x8.{ .[-32768, 1, -1, 0, 32767, -32767, 5, -5] }, .[-32768, -1, 1, 0, -32767, 32767, -5, 5], "negation wraps the most negative");
}

// sqrt is correctly rounded (IEEE 754-2019 5.4.1): sqrt(-0) is -0, sqrt(+inf) is +inf, and the
// square root of a negative number or a NaN is a NaN.
sqrt_special_values :: () {
    nan := f32_from_bits(F32_NAN);
    neg_zero := f32_from_bits(F32_NEG_ZERO);
    inf := f32_from_bits(F32_INF);

    roots := sqrt(f32x4.{ .[neg_zero, inf, -1, 2] });

    spec_bits(low_half(roots), .[F32_NEG_ZERO, F32_INF], "sqrt of -0 and +inf");
    expect(roots.lanes[2] != roots.lanes[2], "sqrt(-1) is a NaN");
    // sqrt(2) rounds to 0x3FB504F3 in binary32 and 0x3FF6A09E667F3BCD in binary64.
    spec_bits(sqrt(f32x4.{ .[2, 3, 0.25, 0] }), .[0x3FB5_04F3, 0x3FDD_B3D7, 0x3F00_0000, 0], "sqrt of f32");
    spec_bits(sqrt(f64x2.{ .[2, 3] }), .[0x3FF6_A09E_667F_3BCD, 0x3FFB_B67A_E858_4CAA], "sqrt of f64");

    // A subnormal's root is exact when the exponent is even: sqrt(2^-1074) is 2^-537.
    tiny := f64_from_bits(1);

    spec_bits(sqrt(f64x2.{ .[tiny, 4] }), .[0x1E60_0000_0000_0000, 0x4000_0000_0000_0000], "sqrt of the smallest subnormal");

    inf_nan := sqrt(f32x4.{ .[f32_from_bits(F32_NEG_INF), nan, 1, 0] });

    expect(inf_nan.lanes[0] != inf_nan.lanes[0] && inf_nan.lanes[1] != inf_nan.lanes[1], "sqrt(-inf) and sqrt(NaN) are NaNs");
    spec_bits(high_half(inf_nan), .[F32_ONE, 0], "sqrt of 1 and +0");
}

// NaN is unordered: every comparison but != is false for it (IEEE 754-2019 5.11), -0 equals +0,
// and the lanes of a true comparison are all ones (Intel's CMPPS, Arm FCMEQ).
comparison_special_values :: () {
    nan := f32_from_bits(F32_NAN);
    neg_zero := f32_from_bits(F32_NEG_ZERO);
    inf := f32_from_bits(F32_INF);
    neg_inf := f32_from_bits(F32_NEG_INF);

    a := f32x4.{ .[nan, 1, 0, neg_inf] };
    b := f32x4.{ .[nan, nan, neg_zero, inf] };

    expect_equal(to_bits(eq(a, b)), 0b0100, "eq");
    expect_equal(to_bits(ne(a, b)), 0b1011, "ne");
    expect_equal(to_bits(lt(a, b)), 0b1000, "lt");
    expect_equal(to_bits(le(a, b)), 0b1100, "le");
    expect_equal(to_bits(gt(a, b)), 0b0000, "gt");
    expect_equal(to_bits(ge(a, b)), 0b0100, "ge");

    // Against a scalar, the NaN lane is still unordered, and infinity is above every finite number.
    c := f32x4.{ .[nan, inf, neg_inf, 5] };

    expect_equal(to_bits(gt(c, 1000000)), 0b0010, "gt a scalar");
    expect_equal(to_bits(lt(c, 1000000)), 0b1100, "lt a scalar");
    expect_equal(to_bits(ne(c, c)), 0b0001, "x != x holds only for a NaN");

    spec_bits(bitcast(u32x4, eq(f32x4.{ .[1, 2, 3, 4] }, f32x4.{ .[1, 0, 3, 0] })), .[0xFFFF_FFFF, 0, 0xFFFF_FFFF, 0], "float mask lanes are all ones");
    spec_bits(bitcast(u64x2, lt(f64x2.{ .[1, 2] }, f64x2.{ .[2, 1] })), .[0xFFFF_FFFF_FFFF_FFFF, 0], "double mask lanes are all ones");

    // Integer comparisons by signedness: the same bytes order differently.
    expect_equal(to_bits(lt(s8x16.{ .[-1, 0, 127, -128, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0] }, 0)), 0b1001, "signed lt");
    expect_equal(to_bits(lt(u8x16.{ .[255, 0, 127, 128, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0] }, 128)), 0xFFFF & ~0b1001, "unsigned lt");
    expect_equal(to_bits(gt(s64x2.{ .[-1, 1] }, 0)), 0b10, "signed 64-bit gt");
    expect_equal(to_bits(gt(u64x2.{ .[0xFFFF_FFFF_FFFF_FFFF, 1] }, 0)), 0b11, "unsigned 64-bit gt");
}

// ---- PMOVMSKB and mask widths ----

mask_bytes_and_bits :: () {
    // PMOVMSKB gives one bit per byte, the lowest lane in the lowest bit.
    text := "key: value, \"quoted\"";
    chunk := load(u8x16, text, 0);

    expect_equal(to_bits(eq(chunk, #char ":")), 1 << 3, "colon");
    expect_equal(to_bits(eq(chunk, #char "e")), (1 << 1) | (1 << 9), "e");
    expect_equal(to_bits(eq(chunk, #char " ")), (1 << 4) | (1 << 11), "space");

    // The wider byte vectors extend the same layout: 32 and 64 lanes.
    long := "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdeX";

    expect_equal(to_bits(eq(load(u8x64, long, 0), #char "X")), cast(u64) 1 << 63, "the 64th byte");
    expect_equal(to_bits(eq(load(u8x32, long, 0), #char "0")), 0x0001_0001, "32 lanes");

    // 16-bit masks keep the lane order and set whole lanes.
    expect_equal(to_bits(gt(u16x8.{ .[1, 65535, 0, 2, 3, 0, 9, 65535] }, 1)), 0b1101_1010, "16-bit lanes");
    spec_bits(bitcast(u16x8, gt(u16x8.{ .[1, 65535, 0, 2, 3, 0, 9, 65535] }, 1)), .[0, 0xFFFF, 0, 0xFFFF, 0xFFFF, 0, 0xFFFF, 0xFFFF], "16-bit mask lanes");
}

// any, all and none read masks of every size and position: one set lane, one clear lane.
mask_reductions_at_every_position :: () {
    spec_positions(u8, 2);
    spec_positions(u8, 4);
    spec_positions(u8, 8);
    spec_positions(u8, 16);
    spec_positions(u8, 32);
    spec_positions(u8, 64);
    spec_positions(u16, 2);
    spec_positions(u16, 4);
    spec_positions(u16, 16);
    spec_positions(u16, 32);
    spec_positions(u32, 2);
    spec_positions(u32, 4);
    spec_positions(u32, 8);
    spec_positions(u64, 2);
    spec_positions(u64, 8);
    spec_positions(float32, 4);
    spec_positions(float64, 2);
    spec_positions(float64, 8);
}

spec_positions :: ($T: Type, $N: int) {
    M :: Mask(T, N);
    full: u64 = ifx N == 64 then ~cast(u64) 0 else ((cast(u64) 1) << N) - 1;

    for lane: 0..N - 1 {
        one := mask_from_bits(M, (cast(u64) 1) << lane);
        all_but := mask_from_bits(M, full & ~((cast(u64) 1) << lane));

        expect(any(one) && !all(one) && !none(one), tprint("one set lane at % of % lanes of % bytes", lane, N, size_of(T)));
        expect(any(all_but) && !all(all_but) && !none(all_but), tprint("one clear lane at % of % lanes of % bytes", lane, N, size_of(T)));
        expect(first_true(one) == lane && last_true(one) == lane && count_true(one) == 1, tprint("the one set lane % of %", lane, N));
        expect(count_true(all_but) == N - 1, tprint("count_true with lane % of % clear", lane, N));
    }

    nothing := mask_from_bits(M, 0);
    everything := mask_from_bits(M, full);

    expect(!any(nothing) && !all(nothing) && none(nothing) && first_true(nothing) == -1 && last_true(nothing) == -1 && count_true(nothing) == 0, tprint("an empty mask of % lanes of % bytes", N, size_of(T)));
    expect(any(everything) && all(everything) && !none(everything) && first_true(everything) == 0 && last_true(everything) == N - 1 && count_true(everything) == N, tprint("a full mask of % lanes of % bytes", N, size_of(T)));
}

// ---- lookup (Arm TBL, WebAssembly i8x16.swizzle) ----

// An index of 16 or more gives 0, unlike PSHUFB, which looks only at the low four bits and the top
// one: here 0x10 to 0x7F also give 0.
lookup_out_of_range :: () {
    table := u8x16.{ .[10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25] };

    spec_values(lookup(table, u8x16.{ .[0, 15, 16, 17, 31, 32, 127, 128, 255, 1, 2, 3, 4, 5, 6, 7] }), .[10, 25, 0, 0, 0, 0, 0, 0, 0, 11, 12, 13, 14, 15, 16, 17], "TBL out of range");
    spec_values(lookup(table, splat(u8x16, 0x80)), splat(u8x16, 0).lanes, "an index with the top bit set");
    spec_values(lookup(table, splat(u8x16, 0x10)), splat(u8x16, 0).lanes, "an index of 16 does not wrap to 0");

    // A wide vector looks every 16 bytes up in the same table.
    wide := lookup(table, u8x32.{ .[15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31] });

    for 0..15 expect(wide[it] == 25 - it, tprint("wide lookup lane %", it));
    for 16..31 expect(wide[it] == 0, tprint("wide lookup lane % is out of range", it));

    // Narrower vectors than the table work the same way.
    narrow := lookup(table, Vector(u8, 4).{ .[3, 16, 0, 255] });

    spec_values(narrow, .[13, 0, 10, 0], "a lookup of 4 lanes");
}

// The classification at the heart of simdjson (Langdale and Lemire, "Parsing Gigabytes of JSON per
// Second"): look the low nibble and the high nibble up and keep the bits both tables share.
hex_digit_class :: () {
    low: u8x16;
    high: u8x16;

    for 0..15 {
        low[it] = (ifx it <= 9 then cast(u8) 1 else 0) | (ifx it >= 1 && it <= 6 then cast(u8) 2 else 0);
    }

    high[3] = 1;
    high[4] = 2;
    high[6] = 2;

    for start: 0..3 {
        bytes: u8x64;
        for 0..63 bytes[it] = cast(u8) (start * 64 + it);

        classes := lookup(low, bytes & 0x0F) & lookup(high, bytes >> 4);

        for 0..63 {
            c := cast(u8) (start * 64 + it);
            is_hex := (c >= #char "0" && c <= #char "9") || (c >= #char "a" && c <= #char "f") || (c >= #char "A" && c <= #char "F");

            if !expect((classes[it] != 0) == is_hex, tprint("hex digit class of byte %", c)) return;
        }
    }
}

// ---- rearranging, in the vocabulary of the instructions ----

shuffle_like_instructions :: () {
    d := u32x4.{ .[10, 20, 30, 40] };

    // PSHUFD with _MM_SHUFFLE(0, 1, 2, 3) (0x1B) reverses the four dwords; 0xE4 is the identity and
    // 0x00 broadcasts the lowest.
    spec_values(shuffle(d, .[3, 2, 1, 0]), .[40, 30, 20, 10], "PSHUFD 0x1B");
    spec_values(shuffle(d, .[0, 1, 2, 3]), .[10, 20, 30, 40], "PSHUFD 0xE4");
    spec_values(shuffle(d, .[0, 0, 0, 0]), .[10, 10, 10, 10], "PSHUFD 0x00");

    // PUNPCKLBW and PUNPCKHBW interleave the low and the high eight bytes of two vectors.
    a := indices(u8x16);
    b := a + 100;

    spec_values(shuffle(a, b, .[0, 16, 1, 17, 2, 18, 3, 19, 4, 20, 5, 21, 6, 22, 7, 23]), .[0, 100, 1, 101, 2, 102, 3, 103, 4, 104, 5, 105, 6, 106, 7, 107], "PUNPCKLBW");
    spec_values(shuffle(a, b, .[8, 24, 9, 25, 10, 26, 11, 27, 12, 28, 13, 29, 14, 30, 15, 31]), .[8, 108, 9, 109, 10, 110, 11, 111, 12, 112, 13, 113, 14, 114, 15, 115], "PUNPCKHBW");

    // Arm UZP1 and UZP2 take the even and the odd lanes of two vectors.
    spec_values(shuffle(d, d + 1, .[0, 2, 4, 6]), .[10, 30, 11, 31], "UZP1");
    spec_values(shuffle(d, d + 1, .[1, 3, 5, 7]), .[20, 40, 21, 41], "UZP2");

    // PALIGNR(cur, prev, k) shifts the concatenation cur:prev right by k bytes; window(prev, cur, k)
    // is the same bytes: the end of the previous block, then the start of the current.
    prev := indices(u8x16);
    cur := prev + 16;

    spec_values(window(prev, cur, 3), .[3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18], "PALIGNR 3");
    spec_values(window(prev, cur, 15), .[15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30], "PALIGNR 15");

    // Reversing eight bytes at a time (Arm REV64) is a shuffle of each half; reverse() reverses all.
    spec_values(reverse(u16x8.{ .[1, 2, 3, 4, 5, 6, 7, 8] }), .[8, 7, 6, 5, 4, 3, 2, 1], "reverse of u16x8");
    spec_values(shuffle(u8x16.{ .[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15] }, .[7, 6, 5, 4, 3, 2, 1, 0, 15, 14, 13, 12, 11, 10, 9, 8]), .[7, 6, 5, 4, 3, 2, 1, 0, 15, 14, 13, 12, 11, 10, 9, 8], "REV64 on bytes");
}

// ---- conversions and bit patterns ----

// Float to integer truncates toward zero (Arm FCVTZS, Intel CVTTPS2DQ); integer to float rounds to
// nearest, ties to even (IEEE 754-2019 5.4.1, SCVTF, CVTDQ2PS).
conversion_values :: () {
    spec_values(convert(s32x4, f32x4.{ .[1.9, -1.9, 0.99, -0.5] }), .[1, -1, 0, 0], "FCVTZS truncates toward zero");
    spec_values(convert(s32x4, f32x4.{ .[2147483520, -2147483648, 100.99, -100.99] }), .[2147483520, -2147483648, 100, -100], "the f32 values at the s32 limits");
    spec_values(convert(u32x4, f32x4.{ .[4294967040, 0.9, 255.5, 65536] }), .[4294967040, 0, 255, 65536], "float to u32");
    spec_values(convert(s64x2, f64x2.{ .[-9.9, 4611686018427387904] }), .[-9, 4611686018427387904], "double to s64");

    // 2^24 + 1 is not a float: it rounds to even. 2^24 + 3 sits between 2^24 + 2 and 2^24 + 4 and
    // rounds to the even one.
    spec_bits(convert(f32x4, s32x4.{ .[16777216, 16777217, 16777219, -16777217] }), .[0x4B80_0000, 0x4B80_0000, 0x4B80_0002, 0xCB80_0000], "SCVTF rounds to nearest even");
    spec_bits(convert(f32x4, u32x4.{ .[4294967295, 16777217, 0, 2147483648] }), .[0x4F80_0000, 0x4B80_0000, 0, 0x4F00_0000], "UCVTF to binary32");
    spec_bits(convert(f64x2, u64x2.{ .[0xFFFF_FFFF_FFFF_FFFF, (1 << 53) + 1] }), .[0x43F0_0000_0000_0000, 0x4340_0000_0000_0000], "UCVTF to binary64");
    spec_bits(convert(f64x2, s64x2.{ .[-9223372036854775807 - 1, 0] }), .[0xC3E0_0000_0000_0000, 0], "SCVTF of the most negative s64");

    // Between float widths.
    spec_bits(convert(f32x2, f64x2.{ .[1.0e39, 16777217] }), .[F32_INF, 0x4B80_0000], "FCVT narrows: overflow is infinity, ties go to even");
    spec_bits(convert(f64x2, f32x2.{ .[f32_from_bits(F32_NEG_ZERO), f32_from_bits(F32_INF)] }), .[F64_NEG_ZERO, F64_INF], "FCVT widens exactly");

    // Integers narrow by keeping the low bits, and widen by the signedness of the source.
    spec_values(convert(Vector(s8, 4), s32x4.{ .[-129, 128, 255, 256] }), .[127, -128, -1, 0], "narrowing s32 to s8");
    spec_values(convert(s32x4, Vector(s8, 4).{ .[-1, -128, 127, 0] }), .[-1, -128, 127, 0], "sign extension");
    spec_values(convert(u32x4, Vector(u8, 4).{ .[255, 128, 1, 0] }), .[255, 128, 1, 0], "zero extension");
    spec_values(convert(u32x4, Vector(s8, 4).{ .[-1, -128, 127, 0] }), .[0xFFFF_FFFF, 0xFFFF_FF80, 127, 0], "s8 to u32 sign extends then reinterprets");
    spec_values(convert(s64x2, u32x2.{ .[0xFFFF_FFFF, 1] }), .[4294967295, 1], "u32 to s64 zero extends");
    spec_values(convert(u64x2, s32x2.{ .[-1, 7] }), .[0xFFFF_FFFF_FFFF_FFFF, 7], "s32 to u64 sign extends");
}

f32x2 :: Vector(float32, 2);
u32x2 :: Vector(u32, 2);
s32x2 :: Vector(s32, 2);

// The bit patterns of IEEE 754-2019 binary32 and binary64, and the byte order of lanes in memory.
bit_patterns :: () {
    spec_bits(f32x4.{ .[1, -2, 0.1, f32_from_bits(F32_INF)] }, .[0x3F80_0000, 0xC000_0000, 0x3DCC_CCCD, 0x7F80_0000], "binary32 patterns");
    spec_bits(f64x2.{ .[1, -2] }, .[0x3FF0_0000_0000_0000, 0xC000_0000_0000_0000], "binary64 patterns");
    spec_bits(f64x2.{ .[0.1, PI64] }, .[0x3FB9_9999_9999_999A, 0x4009_21FB_5444_2D18], "binary64 patterns of 0.1 and pi");

    back := bitcast(f32x4, u32x4.{ .[0x3F80_0000, 0xC000_0000, 0x7F80_0000, 0x8000_0000] });

    expect(back[0] == 1 && back[1] == -2 && back[2] == f32_from_bits(F32_INF) && back[3] == 0, "bitcast from patterns");
    expect_equal(bitcast(u32x4, back).lanes[3], 0x8000_0000, "-0.0 keeps its sign bit through bitcast");
    expect_equal(bitcast(s64x2, f64x2.{ .[0, 1] }).lanes[1], 0x3FF0_0000_0000_0000, "bitcast of 1.0 to s64");

    // Same-size lane types swap without moving a lane; a narrower lane type shows the bytes.
    spec_values(bitcast(s16x8, u16x8.{ .[65535, 32768, 32767, 1, 0, 2, 3, 4] }), .[-1, -32768, 32767, 1, 0, 2, 3, 4], "u16 to s16");

    #if ARCHITECTURE != .S390X && ARCHITECTURE != .POWERPC64 {
        // Little-endian: the first byte of a lane is its low byte.
        spec_values(bitcast(u8x16, u32x4.{ .[0x0403_0201, 0x0807_0605, 0x0C0B_0A09, 0x100F_0E0D] }), .[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16], "little-endian bytes of a u32 lane");
        spec_values(bitcast(u16x8, u8x16.{ .[1, 0, 2, 0, 0, 1, 255, 255, 0, 0, 0, 0, 0, 0, 0, 0] }), .[1, 2, 256, 65535, 0, 0, 0, 0], "u16 lanes of bytes");
    }
}

// ---- popcount, count leading and trailing zeros (Hacker's Delight, chapter 5) ----

known_bit_counts :: () {
    expect_equal(bit_count(0xFFFF_FFFF_FFFF_FFFF), 64);
    expect_equal(bit_count(0x8000_0000_0000_0000), 1);
    expect_equal(bit_count(0x0F0F_0F0F_0F0F_0F0F), 32);
    expect_equal(bit_count(0x1234_5678_9ABC_DEF0), 32);
    expect_equal(bit_count(0x5555_5555_5555_5555), 32);
    expect_equal(bit_count(0x0000_0000_0000_0007), 3);

    expect_equal(leading_zeros(0), 64);
    expect_equal(leading_zeros(1), 63);
    expect_equal(leading_zeros(0xFF), 56);
    expect_equal(leading_zeros(0x0000_0001_0000_0000), 31);
    expect_equal(leading_zeros(0x8000_0000_0000_0000), 0);
    expect_equal(leading_zeros(0xFFFF_FFFF_FFFF_FFFF), 0);

    expect_equal(trailing_zeros(0), 64);
    expect_equal(trailing_zeros(1), 0);
    expect_equal(trailing_zeros(0xF0), 4);
    expect_equal(trailing_zeros(0x0000_0001_0000_0000), 32);
    expect_equal(trailing_zeros(0x8000_0000_0000_0000), 63);
    expect_equal(trailing_zeros(0xFFFF_FFFF_FFFF_FFFF), 0);
}

// A procedure per topic, so a failure names it.
saturation_of_bytes :: () {
    saturation_bytes();
} @test
saturation_of_every_byte_pair :: () {
    saturation_every_byte_pair();
} @test
saturation_of_wider_lanes :: () {
    saturation_wider_lanes();
} @test
min_max_of_special_values :: () {
    min_max_special_values();
} @test
abs_of_special_values :: () {
    abs_special_values();
} @test
sqrt_of_special_values :: () {
    sqrt_special_values();
} @test
comparisons_of_special_values :: () {
    comparison_special_values();
} @test
masks_to_bytes_and_bits :: () {
    mask_bytes_and_bits();
} @test
masks_at_every_position :: () {
    mask_reductions_at_every_position();
} @test
lookup_of_out_of_range_indices :: () {
    lookup_out_of_range();
} @test
lookup_hex_classification :: () {
    hex_digit_class();
} @test
shuffles_like_instructions :: () {
    shuffle_like_instructions();
} @test
conversions_of_known_values :: () {
    conversion_values();
} @test
bit_patterns_of_floats :: () {
    bit_patterns();
} @test
bit_counts_of_known_values :: () {
    known_bit_counts();
} @test
