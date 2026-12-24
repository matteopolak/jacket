// A constant computed from a high-bit `s64` is the same value named or written in place: an
// unsigned type takes the arithmetic on the numbers written, however many names are between.
#import "Basic";

// Named before what they are computed from.
TWICE :: AGAIN;
AGAIN :: TENTH;
TENTH :: MAX / 10;
MAX :: 0xFFFF_FFFF_FFFF_FFFF;
MASK :: 0xFFFF_0000_0000_0000;
TOP :: MASK >> 48;
BIT :: 1 << 63;
NEXT :: BIT >> 1;
WRAP :: MAX + 1;
INVERSE :: ~TENTH;

Holder :: struct {
    a: u64 = TENTH;
    b: u64 = MAX / 10;
}

Unsigned :: enum u64 {
    NAMED :: TWICE;
    PLACE :: MAX / 10;
}

takes :: (v: u64) -> u64 {
    return v;
}

kind :: (v: u64) -> int {
    if v == {
        case TENTH;
            return 1;
        case TOP;
            return 2;
        case;
            return 3;
    }
}

main :: () {
    named: u64 = TENTH;
    place: u64 = MAX / 10;

    print("% % % %\n", named, place, takes(TWICE), takes(AGAIN) == place);

    y: u64 = TOP;
    z: u64 = NEXT;

    print("% % % %\n", y, takes(MASK >> 48), z, takes(BIT >> 1));

    h: Holder;

    print("% %\n", h.a == h.b, h.a);
    print("% %\n", cast(u64) Unsigned.NAMED, cast(u64) Unsigned.PLACE);
    print("% % %\n", kind(takes(MAX / 10)), kind(TENTH), kind(0xFFFF));

    low: u32 = xx (MAX >> 32);
    also: u32 = xx (0xFFFF_FFFF_FFFF_FFFF >> 32);

    print("% % %\n", low, also, cast(u32) (MAX >> 32));
    print("% %\n", cast(s128) (0xFFFF_FFFF_FFFF_FFFF + 1), cast(s128) WRAP);

    u: u64 = 1 << 62;

    print("% % % %\n", u > TENTH, TENTH < u, u & TOP, cast(u64) INVERSE);

    // Computed with and observed as `s64`, which the constants say they are.
    array: [TENTH + 2] u8;
    s: s64 = TENTH;

    print("% % % % % %\n", array.count, s, TENTH > 0, MAX > 0, TOP, WRAP);
    print("%\n", cast(float64) TWICE);
    mixed();
}

of_type :: (x: $T) {
    print("% % ", type_of(x), x);
}

mixed :: () {
    wide: u64 = 5;
    narrow: u32 = 5;

    // Beside an unsigned operand, the second number; beside an `s64`, the first.
    print("% % %\n", TENTH + wide, narrow + TENTH == narrow + MAX / 10, narrow < TENTH);

    signed: s64 = 5;
    named := TENTH;

    print("% %\n", signed + TENTH, named);
    of_type(TENTH);

    #if TENTH > 0 print("positive\n");
    else print("zero\n");
}

// test.stdout: "1844674407370955161 1844674407370955161 1844674407370955161 true\n65535 65535 4611686018427387904 4611686018427387904\ntrue 1844674407370955161\n1844674407370955161 1844674407370955161\n1 1 2\n4294967295 4294967295 4294967295\n18446744073709551616 18446744073709551616\ntrue true 0 16602069666338596454\n2 0 false false -1 0\n0\n1844674407370955166 true true\n5 0\ns64 0 zero\n"
// Ours: a constant keeps the value it would have written in place
