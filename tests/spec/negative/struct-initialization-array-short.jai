#import "Basic";

main :: () {
    a: [3] int = .[1, 2];
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type mismatch: expected `[3] s64`, found `[2] s64`"
