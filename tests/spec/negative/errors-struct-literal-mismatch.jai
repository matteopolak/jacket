#import "Basic";

Point :: struct {
    x: int;
    y: int;
}

main :: () {
    p := Point.{ 1, "two" };
    print("%\n", p.x);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type mismatch: expected `s64`, found `string`"
