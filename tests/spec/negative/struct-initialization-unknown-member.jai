#import "Basic";

Vec :: struct {
    x: float;
    y: float;
}

main :: () {
    v := Vec.{ z = 1 };
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type `Vec` has no member `z`"
