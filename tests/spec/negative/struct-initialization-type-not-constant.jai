// The expression before the braces of a struct literal must be a type known when compiling.
#import "Basic";

Vec :: struct {
    x: float;
    y: float;
}

main :: () {
    kind := Vec;
    v := kind.{ 1, 2 };

    print("%\n", v.x);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type must be known at compile time"
