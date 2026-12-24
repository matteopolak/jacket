// A hexadecimal or decimal constant with the high bit set has type s64, and constant
// folding reads it as the negative number that type says it is.
#import "Basic";

C :: 0xFFFF_FFFF_FFFF_FFFF;
D :: 18446744073709551615;
HIGH :: 0x8000_0000_0000_0000;
T: s64 : 0xFFFF_FFFF_FFFF_FFFE;

takes_u64 :: (v: u64) -> u64 {
    return v;
}

takes_float :: (v: float64) -> float64 {
    return v;
}

main :: () {
    print("% % % % %\n", type_of(C), C, type_of(D), D, HIGH);
    print("% % % %\n", C > 0, C / 2, C >> 1, C % 7);
    print("% % % %\n", C == -1, T < 0, -C, -9223372036854775808);
    print("% % % %\n", 0xFFFF_FFFF_FFFF_FFFF > 0, D < 0, C * 1.0, takes_float(C));
    print("% % %\n", HIGH - 1, HIGH / 2, (1 << 63) - 1);

    // Given a u64, a constant keeps its bits.
    u: u64 = C;
    v: u64 = C - 1;
    w: u64 = C & 0xFF;

    print("% % % %\n", u, v, w, takes_u64(C));
    print("% % %\n", u == C, C < u, cast(u64) HIGH);

    x := C;

    print("% %\n", type_of(x), x);
}

// test.stdout: "s64 -1 s64 -1 -9223372036854775808\nfalse 0 -1 -1\ntrue true 1 -9223372036854775808\nfalse true -1 -1\n9223372036854775807 -4611686018427387904 9223372036854775807\n18446744073709551615 18446744073709551614 255 18446744073709551615\ntrue false 9223372036854775808\ns64 -1\n"
// Ours: constant folding follows the type a constant reports
