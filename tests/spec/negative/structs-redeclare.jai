#import "Basic";

Point :: struct {
    x: int;
}

Point :: struct {
    y: int;
}

main :: () {
    p: Point;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`Point` is already declared in this scope"
