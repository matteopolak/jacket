// test: only(.LINUX,.MACOS,.WINDOWS)
// `multiply_64bits_with_overflow` returns the full 128-bit product of two u64 values; edge values and a spread of
// pseudo-random pairs match a schoolbook product built from 32-bit halves written out in this file.
#import "Basic";

reference :: (a: u64, b: u64) -> (high: u64, low: u64) {
    a0 := a & 0xffffffff;
    a1 := a >> 32;
    b0 := b & 0xffffffff;
    b1 := b >> 32;
    p00 := a0 * b0;
    p01 := a0 * b1;
    p10 := a1 * b0;
    p11 := a1 * b1;
    middle := (p00 >> 32) + (p01 & 0xffffffff) + (p10 & 0xffffffff);

    return p11 + (p01 >> 32) + (p10 >> 32) + (middle >> 32), (middle << 32) | (p00 & 0xffffffff);
}

check :: (a: u64, b: u64, high: u64, low: u64) {
    h, l := multiply_64bits_with_overflow(a, b);
    assert(h == high && l == low, "% * %: got (%, %), want (%, %)", a, b, h, l, high, low);

    h, l = multiply_64bits_with_overflow(b, a);
    assert(h == high && l == low);
}

// Evaluated by the interpreter while compiling.
at_compile_time :: () {
    high, low := multiply_64bits_with_overflow(0xffffffffffffffff, 0xffffffffffffffff);
    assert(high == 0xfffffffffffffffe && low == 1);
}

#run at_compile_time();

main :: () {
    MAX :: 0xffffffffffffffff;

    check(0, 0, 0, 0);
    check(0, MAX, 0, 0);
    check(1, 1, 0, 1);
    check(1, MAX, 0, MAX);
    check(2, MAX, 1, 0xfffffffffffffffe);
    check(MAX, MAX, 0xfffffffffffffffe, 1);
    check(0x8000000000000000, 2, 1, 0);
    check(0x8000000000000000, 0x8000000000000000, 0x4000000000000000, 0);
    check(0x100000000, 0x100000000, 1, 0);
    check(0xffffffff, 0xffffffff, 0, 0xfffffffe00000001);
    check(0x6c845af5633f, 0x6c845af5633f, 0x2dfff12c, 0xf91cf5f7690fc981);

    state: u64 = 0x9e3779b97f4a7c15;

    for 0..999 {
        state = state * 6364136223846793005 + 1442695040888963407;
        a := state;

        state = state * 6364136223846793005 + 1442695040888963407;
        b := state >> (cast(u64) it % 64);

        high, low := reference(a, b);

        check(a, b, high, low);
    }
}
// Cites: [@daseinphaos/rematch, modules/Rematch/match.jai:915]
