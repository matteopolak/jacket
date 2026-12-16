// A value is not a view of values: the levels of indirection differ.
#import "Basic";

fill :: (v: [] u8) {}

main :: () {
    x: u8 = 1;
    fill(x);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "does not match"
