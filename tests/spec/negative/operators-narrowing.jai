// A binary operator checks the operands' types: an `s64` result does not fit a `u8` without a cast.
#import "Basic";

main :: () {
    x: u8 = 1;
    y: s64 = 2;
    w: u8 = x - y;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected `u8`, found `s64`"
