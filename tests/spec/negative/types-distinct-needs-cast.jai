#import "Basic";

Handle :: #type,distinct u32;

main :: () {
    h: Handle = 1;
    b: u32 = 3;
    h = b;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type mismatch: expected `Handle`, found `u32`"
