#import "Basic";

Point :: struct {
    x: int;
}

main :: () {
    p: Point;
    p.z = 1;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type `Point` has no member `z`"
