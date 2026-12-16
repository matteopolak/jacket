#import "Basic";

main :: () {
    a: [2] int;
    b: [2] int;
    if a == b print("same\n");
}

// test.mode: "check-fail"
// test.diagnostic_contains: "arrays cannot be compared with `==`"
