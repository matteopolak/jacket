#import "Basic";

Left :: struct { v: int; }
Right :: struct { v: int; }

main :: () {
    l: Left;
    r: Right = l;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type mismatch: expected `Right`, found `Left`"
