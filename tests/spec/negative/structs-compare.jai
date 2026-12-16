#import "Basic";

Plain :: struct { v: int; }

main :: () {
    a, b: Plain;
    if a == b print("same\n");
}

// test.mode: "check-fail"
// test.diagnostic_contains: "no `operator ==` for `Plain` and `Plain`"
