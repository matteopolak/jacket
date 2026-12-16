#import "Basic";

Rank :: enum {
    FIRST;
    SECOND;
}

Other :: enum {
    ZERO;
    ONE;
}

main :: () {
    r: Rank = Other.ONE;
    print("%\n", r);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type mismatch: expected `Rank`, found `Other`"
