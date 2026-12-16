#import "Basic";

Bits :: union {
    i: s32;
    f: float;
}

main :: () {
    b := Bits.{ i = 1, f = 2 };
}

// test.mode: "check-fail"
// test.diagnostic_contains: "this value overlaps another in the literal of union Bits"
