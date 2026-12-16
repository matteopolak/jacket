// Arrays cannot be compared with `==`.
#import "Basic";

main :: () {
    a := int.[1, 2];
    b := int.[1, 2];
    c := a == b;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "arrays cannot be compared"
