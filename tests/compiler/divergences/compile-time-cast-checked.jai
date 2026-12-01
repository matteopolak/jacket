// `cast(u64)` of a negative `s64` fails its range check in compile-time code, as it does at run
// time. `cast,no_check(u64)` keeps the bits in both.

#import "Basic";

flip :: (x: s64) -> u64 {
    bits := cast,no_check(u64) x;

    print("cast,no_check(u64) % = % (want 18446744073709551615)\n", x, bits);
    assert(bits == 18446744073709551615);

    print("cast(u64) % should fail its range check\n", x);

    return cast(u64) x;
}

#run flip(-1);

main :: () {}
