#import "Basic";

#assert size_of(u32) == 8 "u32 is not eight bytes";

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "#assert failed: u32 is not eight bytes"
