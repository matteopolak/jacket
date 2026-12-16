#import "Basic";

Narrow :: struct {
    #assert size_of(s64) <= 4;
    value: s64;
}

main :: () {
    n: Narrow;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "#assert failed: `size_of(s64) <= 4` is false"
