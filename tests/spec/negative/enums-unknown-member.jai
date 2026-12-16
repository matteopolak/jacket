#import "Basic";

Rank :: enum {
    FIRST;
    SECOND;
}

main :: () {
    r := Rank.THIRD;
    print("%\n", r);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "enum `Rank` has no member `THIRD`"
