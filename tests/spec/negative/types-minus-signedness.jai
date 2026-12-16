#import "Basic";

main :: () {
    a: u8 = 5;
    b: s8 = 3;
    c := a - b;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type mismatch: expected `u8`, found `s8`"
