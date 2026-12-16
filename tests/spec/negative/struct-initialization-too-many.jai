#import "Basic";

Vec :: struct {
    x: float;
    y: float;
}

main :: () {
    v := Vec.{ 1, 2, 3 };
}

// test.mode: "check-fail"
// test.diagnostic_contains: "too many values for `Vec`"
