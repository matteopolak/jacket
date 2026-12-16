// The entry point cannot be polymorphic.
#import "Basic";

main :: (a: $T) {}

// test.mode: "check-fail"
// test.diagnostic_contains: "polymorphic procedure `main`"
