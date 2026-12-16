#import "Basic";

#run assert(1 + 1 == 3, "arithmetic broke");

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "error during compile-time execution: assertion failed: arithmetic broke"
