// Jai has no increment operator.
#import "Basic";

main :: () {
    x := 1;
    x + +;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected expression"
