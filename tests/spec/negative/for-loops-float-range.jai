#import "Basic";

main :: () {
    for 0.5..3.5 {
        print("%\n", it);
    }
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type mismatch: expected `s64`, found `float64`"
