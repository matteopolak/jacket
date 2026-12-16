#import "Basic";

untyped :: (x) -> int {
    return 1;
}

main :: () {
    untyped(1);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `x`"
