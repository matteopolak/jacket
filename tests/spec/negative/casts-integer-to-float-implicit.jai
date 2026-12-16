// An integer variable is not turned into a float implicitly.
#import "Basic";

main :: () {
    count := 3;
    value: float = count;
    print("%\n", value);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type mismatch: expected `float32`, found `s64`"
