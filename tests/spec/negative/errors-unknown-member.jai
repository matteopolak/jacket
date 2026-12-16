#import "Basic";

Point :: struct {
    x: int;
    y: int;
}

main :: () {
    p: Point;
    print("%\n", p.z);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type `Point` has no member `z`"
