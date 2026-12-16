// Two entries of one overload list may not take the same parameter types.
#import "Basic";

f :: (a: int) -> int {
    return 1;
}

f :: (a: int) -> int {
    return 2;
}

main :: () {
    f(1);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "identical parameter types"
