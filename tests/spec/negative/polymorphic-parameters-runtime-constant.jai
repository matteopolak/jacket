// A `$` parameter takes a value known at compile time, not a run-time variable.
#import "Basic";

f :: ($N: int) -> int {
    return N;
}

main :: () {
    x := 3;
    f(x);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "must be a compile-time constant"
