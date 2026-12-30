// A procedure type cannot be polymorphic.
#import "Basic";

g: ($T) -> T;

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "is a pattern, not a value"
