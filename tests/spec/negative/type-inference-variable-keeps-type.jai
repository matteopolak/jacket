#import "Basic";

main :: () {
    x := 5;
    y: u8 = x;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type mismatch: expected `u8`, found `s64`"
