// Ours: jaic's float128 and float16: an untyped float constant is evaluated in the format that
// finally uses it. No stdlib imports and no `main`: crates/jaic/tests/wide_scalars.rs checks it
// at compile time, crates/jaic-cli/tests/native/wide_scalars.rs builds and runs it.

Bits :: struct {
    high: u64;
    low: u64;
}

bits :: (x: float128) -> Bits #no_context {
    words := cast(*u64) *x;
    return .{ words[1], words[0] };
}

is :: (x: float128, high: u64, low: u64) -> bool #no_context {
    b := bits(x);
    return b.high == high && b.low == low;
}

half_bits :: (h: float16) -> u16 #no_context {
    return (cast(*u16) *h).*;
}

pass :: (x: float128) -> float128 #no_context {
    return x;
}

defaulted :: (x: float128 = 0.1) -> float128 #no_context {
    return x;
}

defaulted_named :: (x: float128 = D) -> float128 #no_context {
    return x;
}

baked :: ($x: float128) -> float128 #no_context {
    return x;
}

expanded :: (x: float128) -> float128 #expand {
    return x;
}

returned :: () -> float128 #no_context {
    return C;
}

larger :: (a: $T, b: T) -> T #no_context {
    return ifx a > b then a else b;
}

C :: 0.1;
D :: 0.1 * 3;
NEGATIVE :: -C;
THIRD :: 1.0 / 3;
THREE :: 3;
BIG :: (1 << 60) + 1;
HUGE :: 1.1e4932;
TINY :: 1.0e-4000;
TYPED: float64 : 0.1;
TYPED_FROM_NAME: float64 : C;
TYPED_PRODUCT :: TYPED * 3;
SINGLE: float32 : 0.1;

// A constant keeps both readings: float64 is what it was.
#assert(C == 0.1 && D == 0.1 * 3.0 && D != 0.3);
#assert(type_of(HUGE) == float64);

Quads :: struct {
    member: float128 = C;
    product: float128 = 0.1 * 3;
    other: float128;
}

from_run :: #run pass(C);
RUN_LITERAL: float128 : #run pass(D);
NAMED: float128 : C;

global_direct: float128 = 0.1;
global_named: float128 = D;
global_huge: float128 = HUGE;
global_array: [3] float128 = .[0.1, C, D];
global_struct: Quads = .{ other = C };

TENTH_HIGH :: 0x3ffb_9999_9999_9999;
TENTH_LOW :: 0x9999_9999_9999_999a;
WIDENED_LOW :: 0xa000_0000_0000_0000;
THREE_TENTHS_HIGH :: 0x3ffd_3333_3333_3333;
THREE_TENTHS_LOW :: 0x3333_3333_3333_3334;
WIDENED_THREE_LOW :: 0x4000_0000_0000_0000;

#assert(is(NAMED, TENTH_HIGH, TENTH_LOW));
#assert(is(from_run, TENTH_HIGH, TENTH_LOW));
#assert(is(RUN_LITERAL, THREE_TENTHS_HIGH, THREE_TENTHS_LOW));
#assert(is(cast(float128) C, TENTH_HIGH, TENTH_LOW));
#assert(is(cast(float128) TYPED, TENTH_HIGH, WIDENED_LOW));

// 0, or the number of the first check that differs.
check :: () -> s32 #c_call {
    a: float128 = 0.1;
    b: float128 = C;
    d: float128 = D;

    if !is(a, TENTH_HIGH, TENTH_LOW) return 1;
    if !is(b, TENTH_HIGH, TENTH_LOW) return 2;
    if !is(pass(0.1), TENTH_HIGH, TENTH_LOW) return 3;
    if !is(pass(-0.1), 0xbffb_9999_9999_9999, TENTH_LOW) return 4;
    if !is(pass(NEGATIVE), 0xbffb_9999_9999_9999, TENTH_LOW) return 5;
    if !is(pass(-C), 0xbffb_9999_9999_9999, TENTH_LOW) return 6;
    if !is(pass(0.1 * 3), THREE_TENTHS_HIGH, THREE_TENTHS_LOW) return 7;
    if !is(pass(D), THREE_TENTHS_HIGH, THREE_TENTHS_LOW) return 8;
    if !is(d, THREE_TENTHS_HIGH, THREE_TENTHS_LOW) return 9;

    zero := cast(float128) 0;
    if !is(0.1 + zero, TENTH_HIGH, TENTH_LOW) return 10;
    if !is(C + zero, TENTH_HIGH, TENTH_LOW) return 11;
    if !is(cast(float128) -C, 0xbffb_9999_9999_9999, TENTH_LOW) return 12;
    if !is(cast(float128) (0.1 * 3), THREE_TENTHS_HIGH, THREE_TENTHS_LOW) return 13;
    if !is(pass(THIRD), 0x3ffd_5555_5555_5555, 0x5555_5555_5555_5555) return 14;
    if !is(pass(0.1 * 0.1), 0x3ff8_47ae_147a_e147, 0xae14_7ae1_47ae_147c) return 15;

    // A typed constant keeps its float64 or float32 value.
    if !is(pass(TYPED), TENTH_HIGH, WIDENED_LOW) return 16;
    if !is(pass(TYPED_FROM_NAME), TENTH_HIGH, WIDENED_LOW) return 17;
    if !is(pass(TYPED_PRODUCT), THREE_TENTHS_HIGH, WIDENED_THREE_LOW) return 18;
    if !is(pass(TYPED * 3), THREE_TENTHS_HIGH, WIDENED_THREE_LOW) return 19;
    if !is(pass(SINGLE), 0x3ffb_9999_9a00_0000, 0) return 20;
    if !is(cast(float128) cast(float64) 0.1, TENTH_HIGH, WIDENED_LOW) return 21;
    if !is(cast(float128) cast(float64) C, TENTH_HIGH, WIDENED_LOW) return 22;

    // Integer constants beside one.
    if !is(pass(THREE * 0.1), THREE_TENTHS_HIGH, THREE_TENTHS_LOW) return 23;
    if !is(pass(0.1 + THREE), 0x4000_8ccc_cccc_cccc, 0xcccc_cccc_cccc_cccd) return 24;
    if !is(pass(BIG + 0.5), 0x403b_0000_0000_0000, 0x0018_0000_0000_0000) return 25;

    // Past float64's range.
    e: float128 = 1.1e4932;
    if !is(e, 0x7ffe_d962_55da_feb0, 0xebc2_cb70_adcb_8634) return 26;
    if !is(pass(HUGE), 0x7ffe_d962_55da_feb0, 0xebc2_cb70_adcb_8634) return 27;
    if !is(global_huge, 0x7ffe_d962_55da_feb0, 0xebc2_cb70_adcb_8634) return 28;
    if !is(pass(TINY), 0x0c17_387a_e70c_9e70, 0x0b80_4973_2d11_a23d) return 29;

    // A divisor that only float64 reads as zero: each format has its own result.
    f: float128 = 1.0 / 1.0e-400;
    if !is(f, 0x452f_b4ec_7f91_973f, 0xf3cb_1ccf_26fb_c177) return 30;

    overflows: float64 = 1.0 / 1.0e-400;
    if overflows != 0h7FF0_0000_0000_0000 return 64;

    // Defaults, members, literals and arms.
    if !is(defaulted(), TENTH_HIGH, TENTH_LOW) return 31;
    if !is(defaulted_named(), THREE_TENTHS_HIGH, THREE_TENTHS_LOW) return 32;

    q: Quads;
    if !is(q.member, TENTH_HIGH, TENTH_LOW) return 33;
    if !is(q.product, THREE_TENTHS_HIGH, THREE_TENTHS_LOW) return 34;

    literal := Quads.{ member = D, other = 0.1 };
    if !is(literal.member, THREE_TENTHS_HIGH, THREE_TENTHS_LOW) return 35;
    if !is(literal.other, TENTH_HIGH, TENTH_LOW) return 36;
    if !is(global_struct.member, TENTH_HIGH, TENTH_LOW) return 37;
    if !is(global_struct.other, TENTH_HIGH, TENTH_LOW) return 38;

    array := float128.[0.1, C, D];
    if !is(array[0], TENTH_HIGH, TENTH_LOW) || !is(array[1], TENTH_HIGH, TENTH_LOW) return 39;
    if !is(array[2], THREE_TENTHS_HIGH, THREE_TENTHS_LOW) return 40;
    if !is(global_array[1], TENTH_HIGH, TENTH_LOW) || !is(global_array[2], THREE_TENTHS_HIGH, THREE_TENTHS_LOW) return 41;

    yes := true;
    chosen: float128 = ifx yes then C else 0.2;

    if !is(chosen, TENTH_HIGH, TENTH_LOW) return 42;

    constant_arm: float128 = ifx true then D else 0.2;
    if !is(constant_arm, THREE_TENTHS_HIGH, THREE_TENTHS_LOW) return 43;
    if !is(global_direct, TENTH_HIGH, TENTH_LOW) || !is(global_named, THREE_TENTHS_HIGH, THREE_TENTHS_LOW) return 44;

    // Compile-time execution, polymorphs, macros and inserted code.
    if !is(baked(C), TENTH_HIGH, TENTH_LOW) return 45;
    if !is(baked(TYPED), TENTH_HIGH, WIDENED_LOW) return 46;
    if !is(expanded(C), TENTH_HIGH, TENTH_LOW) return 47;

    #insert "inserted: float128 = C;";
    if !is(inserted, TENTH_HIGH, TENTH_LOW) return 48;

    coded: float128 = #insert #code 0.1 * 3;
    if !is(coded, THREE_TENTHS_HIGH, THREE_TENTHS_LOW) return 49;

    // Comparisons with a float128 read the constant as one.
    if a != C || b != 0.1 || d != D return 50;

    // float16: a literal is rounded to the nearest value from its digits.
    h: float16 = C;
    if half_bits(h) != 0x2e66 return 51;

    // Just past halfway between 1 and the next float16.
    ABOVE_TIE :: 1.00048828125000000000000000000000000000001;
    t: float16 = ABOVE_TIE;

    if half_bits(t) != 0x3c01 return 52;

    u: float16 = 1.00048828125000000000000000000000000000001;
    if half_bits(u) != 0x3c01 return 53;

    // float16 arithmetic is float64's, as float32's is, then rounded.
    j: float16 = 0.1 * 3;
    k: float16 = D;

    if half_bits(j) != 0x34cd || half_bits(k) != 0x34cd return 54;

    // float64 and float32 are as before.
    w: float64 = D;
    if w != 0.30000000000000004 return 55;

    s: float32 = C * 3;
    if s != cast(float32) 0.3 return 56;

    big: float64 = HUGE;
    if big != cast(float64) 1.0e400 return 57;

    // Returns, assignments, `xx` and a `$T` that another argument made float128.
    if !is(returned(), TENTH_HIGH, TENTH_LOW) return 58;

    assigned: float128;
    assigned = C;
    if !is(assigned, TENTH_HIGH, TENTH_LOW) return 59;

    assigned += 0.1 * 3;
    if !is(assigned, 0x3ffd_9999_9999_9999, 0x9999_9999_9999_999a) return 60;

    crossed: float128 = xx D;
    if !is(crossed, THREE_TENTHS_HIGH, THREE_TENTHS_LOW) return 61;
    if !is(larger(zero, D), THREE_TENTHS_HIGH, THREE_TENTHS_LOW) return 62;
    if !is(pass(-0.0), 0x8000_0000_0000_0000, 0) return 63;

    return 0;
}
