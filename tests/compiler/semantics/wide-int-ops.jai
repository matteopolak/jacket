// Every operation on `s128` and `u128` over edge values (zero, one, the limits, values straddling
// 2^64, negatives): each operation prints a checksum of its results over all pairs (or all
// values), and a few results print in full. The expected output comes from Python's integers
// (see crates/jaic-cli/tests/native/wide_scalars.rs, which builds this with Cranelift and LLVM).
#import "Basic";

HIGHS :: u64.[
    0, 0, 0, 0, 0, 0, 0, 1, 1, 0x4000_0000_0000_0000, 0x7fff_ffff_ffff_ffff,
    0x8000_0000_0000_0000, 0xffff_ffff_ffff_ffff, 0xffff_ffff_ffff_ffff, 0xffff_ffff_ffff_ffff,
    0x1234_5678_9abc_def0,
];

LOWS :: u64.[
    0, 1, 2, 7, 10, 0x8000_0000_0000_0000, 0xffff_ffff_ffff_ffff, 0, 1, 0, 0xffff_ffff_ffff_ffff,
    0, 0, 0xffff_ffff_ffff_fff9, 0xffff_ffff_ffff_ffff, 0x0fed_cba9_8765_4321,
];

SHIFTS :: u32.[0, 1, 2, 31, 32, 63, 64, 65, 100, 126, 127, 128, 129, 200, 100000];

S64S :: s64.[0, 1, -1, 5, -5, -0x8000_0000_0000_0000, 0x7fff_ffff_ffff_ffff, 123456789012345, -123456789012345];
U64S :: u64.[0, 1, 5, 0x8000_0000_0000_0000, 0xffff_ffff_ffff_ffff, 0x1234_5678_9abc_def0];

// float64 bit patterns: 0, -0, 0.5, -0.5, 1, -1, 1.5, -1.5, 0.9999999999999999, -7.9, 123456789.99,
// 2^53, 1e18, -1e18, 2^64, 2^100, 2^127 - 2^74, 2^127, -2^127, -(2^127 + 2^75), 2^128 - 2^75,
// 2^128, 1e300, -1e300, infinity, -infinity, NaN.
F64_BITS :: u64.[
    0x0000000000000000, 0x8000000000000000, 0x3fe0000000000000, 0xbfe0000000000000, 0x3ff0000000000000, 0xbff0000000000000, 0x3ff8000000000000, 0xbff8000000000000, 0x3fefffffffffffff, 0xc01f99999999999a, 0x419d6f3457f5c28f, 0x4340000000000000, 0x43abc16d674ec800, 0xc3abc16d674ec800, 0x43f0000000000000, 0x4630000000000000, 0x47dfffffffffffff, 0x47e0000000000000, 0xc7e0000000000000, 0xc7e0000000000001, 0x47efffffffffffff, 0x47f0000000000000, 0x7e37e43c8800759c, 0xfe37e43c8800759c, 0x7ff0000000000000, 0xfff0000000000000, 0x7ff8000000000000
];

PRIME :: 0x0000_0100_0000_01b3;

bit :: (b: bool) -> u64 {
    if b return 1;
    return 0;
}

make :: (high: u64, low: u64) -> u128 {
    return ((cast(u128) high) << 64) | cast(u128) low;
}

unsigned :: (i: int) -> u128 {
    return make(HIGHS[i], LOWS[i]);
}

signed :: (i: int) -> s128 {
    return cast,no_check(s128) make(HIGHS[i], LOWS[i]);
}

fold_word :: (h: *u64, word: u64) #no_aoc {
    h.* = (h.* ^ word) * PRIME;
}

fold_unsigned :: (h: *u64, v: u128) {
    fold_word(h, cast,no_check(u64) v);
    fold_word(h, cast,no_check(u64) (v >> 64));
}

fold_signed :: (h: *u64, v: s128) {
    fold_unsigned(h, cast,no_check(u128) v);
}

report :: (name: string, h: u64) {
    print("% %\n", name, h);
}

float64_bits :: (x: float64) -> u64 {
    return cast,force(u64) x;
}

float32_bits :: (x: float32) -> u64 {
    return cast(u64) cast,force(u32) x;
}

pairs_unsigned :: () #no_aoc {
    sum, difference, product, both, either, differ, compare, quotient, remainder: u64 = 0xcbf2_9ce4_8422_2325;

    for i: 0..15 for j : 0..15 {
        a := unsigned(i);
        b := unsigned(j);

        fold_unsigned(*sum, a + b);
        fold_unsigned(*difference, a - b);
        fold_unsigned(*product, a * b);
        fold_unsigned(*both, a & b);
        fold_unsigned(*either, a | b);
        fold_unsigned(*differ, a ^ b);
        fold_word(*compare, bit(a == b) | (bit(a != b) << 1) | (bit(a < b) << 2) | (bit(a <= b) << 3) | (bit(a > b) << 4) | (bit(a >= b) << 5));

        if b != 0 {
            fold_unsigned(*quotient, a / b);
            fold_unsigned(*remainder, a % b);
        }
    }

    report("u128 +", sum);
    report("u128 -", difference);
    report("u128 *", product);
    report("u128 &", both);
    report("u128 |", either);
    report("u128 ^", differ);
    report("u128 compare", compare);
    report("u128 /", quotient);
    report("u128 %", remainder);
}

pairs_signed :: () #no_aoc {
    sum, difference, product, both, either, differ, compare, quotient, remainder: u64 = 0xcbf2_9ce4_8422_2325;

    for i: 0..15 for j : 0..15 {
        a := signed(i);
        b := signed(j);

        fold_signed(*sum, a + b);
        fold_signed(*difference, a - b);
        fold_signed(*product, a * b);
        fold_signed(*both, a & b);
        fold_signed(*either, a | b);
        fold_signed(*differ, a ^ b);
        fold_word(*compare, bit(a == b) | (bit(a != b) << 1) | (bit(a < b) << 2) | (bit(a <= b) << 3) | (bit(a > b) << 4) | (bit(a >= b) << 5));

        if b != 0 {
            fold_signed(*quotient, a / b);
            fold_signed(*remainder, a % b);
        }
    }

    report("s128 +", sum);
    report("s128 -", difference);
    report("s128 *", product);
    report("s128 &", both);
    report("s128 |", either);
    report("s128 ^", differ);
    report("s128 compare", compare);
    report("s128 /", quotient);
    report("s128 %", remainder);
}

shifts :: () {
    unsigned_left, unsigned_right, signed_left, signed_right: u64 = 0xcbf2_9ce4_8422_2325;

    for i: 0..15 for n : SHIFTS {
        fold_unsigned(*unsigned_left, unsigned(i) << n);
        fold_unsigned(*unsigned_right, unsigned(i) >> n);
        fold_signed(*signed_left, signed(i) << n);
        fold_signed(*signed_right, signed(i) >> n);
    }

    report("u128 <<", unsigned_left);
    report("u128 >>", unsigned_right);
    report("s128 <<", signed_left);
    report("s128 >>", signed_right);
}

unary :: () #no_aoc {
    negate, complement_signed, complement_unsigned: u64 = 0xcbf2_9ce4_8422_2325;

    for i: 0..15 {
        fold_signed(*negate, -signed(i));
        fold_signed(*complement_signed, ~signed(i));
        fold_unsigned(*complement_unsigned, ~unsigned(i));
    }

    report("s128 negate", negate);
    report("s128 ~", complement_signed);
    report("u128 ~", complement_unsigned);
}

conversions :: () {
    low_signed, low_unsigned, from_s64, from_u64: u64 = 0xcbf2_9ce4_8422_2325;
    to_float64_signed, to_float64_unsigned, to_float32_signed, to_float32_unsigned: u64 = 0xcbf2_9ce4_8422_2325;
    from_float64_signed, from_float64_unsigned, from_float32_signed, from_float32_unsigned: u64 = 0xcbf2_9ce4_8422_2325;

    for i: 0..15 {
        fold_word(*low_signed, cast,no_check(u64) signed(i));
        fold_word(*low_unsigned, cast,no_check(u64) unsigned(i));
        fold_word(*to_float64_signed, float64_bits(cast(float64) signed(i)));
        fold_word(*to_float64_unsigned, float64_bits(cast(float64) unsigned(i)));
        fold_word(*to_float32_signed, float32_bits(cast(float32) signed(i)));
        fold_word(*to_float32_unsigned, float32_bits(cast(float32) unsigned(i)));
    }

    for S64S {
        wide: s128 = it;

        fold_signed(*from_s64, wide);
        fold_signed(*from_s64, cast(s128) it);
    }

    for U64S {
        wide: u128 = it;

        fold_unsigned(*from_u64, wide);
        fold_unsigned(*from_u64, cast(u128) it);
    }

    for bits: F64_BITS {
        x := cast,force(float64) bits;
        y := cast(float32) x;

        fold_signed(*from_float64_signed, cast(s128) x);
        fold_unsigned(*from_float64_unsigned, cast(u128) x);
        fold_signed(*from_float32_signed, cast(s128) y);
        fold_unsigned(*from_float32_unsigned, cast(u128) y);
    }

    report("u128 to s64", low_signed);
    report("u128 to u64", low_unsigned);
    report("s64 to s128", from_s64);
    report("u64 to u128", from_u64);
    report("s128 to float64", to_float64_signed);
    report("u128 to float64", to_float64_unsigned);
    report("s128 to float32", to_float32_signed);
    report("u128 to float32", to_float32_unsigned);
    report("float64 to s128", from_float64_signed);
    report("float64 to u128", from_float64_unsigned);
    report("float32 to s128", from_float32_signed);
    report("float32 to u128", from_float32_unsigned);
}

wide_s :: (n: s64) -> s128 {
    return n;
}

to_s128 :: (x: float64) -> s128 {
    return cast(s128) x;
}

to_u128 :: (x: float64) -> u128 {
    return cast(u128) x;
}

// Results in full, from the places an operation most often goes wrong.
spot_checks :: () #no_aoc {
    minimum := signed(11);
    maximum := signed(10);
    all_ones := unsigned(14);
    one := wide_s(1);
    minus_one := wide_s(-1);
    two := wide_s(2);

    print("% % %\n", minimum, maximum, all_ones);
    print("% % %\n", minimum / minus_one, minimum % minus_one, -minimum);
    print("% % %\n", wide_s(-7) / two, wide_s(-7) % two, wide_s(7) / -two);
    print("% % %\n", all_ones / unsigned(4), all_ones % unsigned(4), all_ones / all_ones);
    print("% % %\n", maximum + one, all_ones + unsigned(1), maximum * two);
    print("% % %\n", all_ones * all_ones, minimum * minimum, unsigned(7) * unsigned(7));
    print("% % %\n", unsigned(1) << 127, unsigned(1) << 128, minimum >> 127);
    print("% % %\n", all_ones >> 127, all_ones >> 128, wide_s(-5) >> 1);
    from_all_ones := float64_bits(cast(float64) all_ones);
    from_minimum := float64_bits(cast(float64) minimum);
    from_maximum := float32_bits(cast(float32) maximum);

    print("% % %\n", formatInt(from_all_ones, base = 16), formatInt(from_minimum, base = 16), formatInt(from_maximum, base = 16));
    print("% % %\n", to_s128(-1.0e40), to_u128(-1.5), to_u128(1.0e40));
}

main :: () {
    pairs_unsigned();
    pairs_signed();
    shifts();
    unary();
    conversions();
    spot_checks();
}

// Ours: jaic's s128, u128, float128 and float16 types
//= stdout
//| u128 + 13301172376857036934
//| u128 - 13549897208464422039
//| u128 * 4970958308846177607
//| u128 & 17161448696933121345
//| u128 | 16754938690881902933
//| u128 ^ 5184342797544675037
//| u128 compare 7607159734979847045
//| u128 / 15733357511790790187
//| u128 % 584762004836759596
//| s128 + 13301172376857036934
//| s128 - 13549897208464422039
//| s128 * 4970958308846177607
//| s128 & 17161448696933121345
//| s128 | 16754938690881902933
//| s128 ^ 5184342797544675037
//| s128 compare 11580980003740044077
//| s128 / 5231311632321279390
//| s128 % 12329649984385585344
//| u128 << 4354617749702457871
//| u128 >> 1730948638077750869
//| s128 << 4354617749702457871
//| s128 >> 10779085868244650741
//| s128 negate 1870481010489179176
//| s128 ~ 4794765157427648869
//| u128 ~ 4794765157427648869
//| u128 to s64 3775614531748998273
//| u128 to u64 3775614531748998273
//| s64 to s128 5346370689996417913
//| u64 to u128 1196631988708684893
//| s128 to float64 10113395597847490696
//| u128 to float64 16288956586879283336
//| s128 to float32 941191476597300137
//| u128 to float32 8150824236623403945
//| float64 to s128 1424658918650955208
//| float64 to u128 5883641644302690485
//| float32 to s128 13657498900412837298
//| float32 to u128 14753242971685788423
//| -170141183460469231731687303715884105728 170141183460469231731687303715884105727 340282366920938463463374607431768211455
//| -170141183460469231731687303715884105728 0 -170141183460469231731687303715884105728
//| -3 -1 -3
//| 34028236692093846346337460743176821145 5 1
//| -170141183460469231731687303715884105728 0 -2
//| 1 0 0
//| 170141183460469231731687303715884105728 0 -1
//| 1 0 -3
//| 47f0000000000000 c7e0000000000000 7f000000
//| -170141183460469231731687303715884105728 0 340282366920938463463374607431768211455
