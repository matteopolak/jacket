// `+`, `-` and `*` on every pair of edge values of `s128` and `u128`, to run with
// `Build_Options.arithmetic_overflow_check` set to `.NONFATAL`: each overflowing operation is
// reported once on stderr and the program goes on with the wrapped result.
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

make :: (high: u64, low: u64) -> u128 #no_aoc {
    return ((cast(u128) high) << 64) | cast(u128) low;
}

main :: () {
    checksum: u64;

    for i: 0..15 for j : 0..15 {
        ua := make(HIGHS[i], LOWS[i]);
        ub := make(HIGHS[j], LOWS[j]);
        sa := cast,no_check(s128) ua;
        sb := cast,no_check(s128) ub;

        checksum ^= cast,no_check(u64) (ua + ub);
        checksum ^= cast,no_check(u64) (ua - ub);
        checksum ^= cast,no_check(u64) (ua * ub);
        checksum ^= cast,no_check(u64) ((sa + sb) >> 64);
        checksum ^= cast,no_check(u64) ((sa - sb) >> 64);
        checksum ^= cast,no_check(u64) ((sa * sb) >> 64);
    }

    print("%\n", checksum);
}
// Ours: jaic's s128, u128, float128 and float16 types
