// A constant expression that meets a `u64` is computed in `u64` as a whole.
#import "Basic";

C :: 0xFFFF_FFFF_FFFF_FFFF;

takes :: (v: u64) -> u64 {
    return v;
}

takes_any :: (v: u64, _: $T) -> u64 {
    return v;
}

over :: (v: u64) {}

over :: (v: string) {}

pick :: (v: u64) -> u64 {
    return v;
}

pick :: (v: string) -> u64 {
    return 0;
}

main :: () {
    u: u64 = 0x2000_0000_0000_0000;
    bits := 8;

    print("% % %\n", u > C / 10, C / 10 < u, u <= C >> 4);
    print("% %\n", u & (C >> 4), C >> 4 & u);
    print("% % %\n", takes(C >> 4), takes_any(C / 2, 1), pick(C / 10));

    a: u64 = C / 2;
    a = C / 10;
    print("% ", a);
    a = (C >> 8) + 1;
    b: u64 = C >> (64 - bits);

    print("% %\n", a, b);

    V :: cast(u64) C >> 7;

    print("% %\n", cast(u64) (C / 10), V);

    // Elsewhere the constant is signed.
    s: s64 = C / 2;

    print("% % % %\n", s, C > 0, C / 10, C >> 4);
}

// test.stdout: "true true false\n0 0\n1152921504606846975 9223372036854775807 1844674407370955161\n1844674407370955161 72057594037927936 255\n1844674407370955161 144115188075855871\n0 false 0 -1\n"
// Ours: constant folding follows the type a constant reports
