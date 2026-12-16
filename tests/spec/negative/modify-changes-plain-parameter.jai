// A block can change polymorph variables, not a parameter that is not polymorphic.
#import "Basic";

f :: (a: $T, n: int) -> int #modify {
    n = 5;
    return true;
} {
    return n;
}

main :: () {
    f(1, 2);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `n`"
