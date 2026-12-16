#import "Basic";

narrow :: () -> s32 {
    return 1.5;
}

main :: () {
    narrow();
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type mismatch: expected `s32`, found `float64`"
