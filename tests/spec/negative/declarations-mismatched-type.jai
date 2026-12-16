// The initial value must have the declared type.
#import "Basic";

main :: () {
    count: int = "five";
    print("%\n", count);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type mismatch: expected `s64`, found `string`"
