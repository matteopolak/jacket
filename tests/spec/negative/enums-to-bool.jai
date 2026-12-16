#import "Basic";

Rank :: enum {
    FIRST;
    SECOND;
}

main :: () {
    r := Rank.SECOND;
    b: bool = r;
    print("%\n", b);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type mismatch: expected `bool`, found `Rank`"
