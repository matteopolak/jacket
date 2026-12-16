#import "Basic";

main :: () {
    whole := 3;
    fraction: float = whole;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected `float32`, found `s64`"
