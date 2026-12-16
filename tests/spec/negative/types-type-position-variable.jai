#import "Basic";

main :: () {
    t := int;
    v: t = 3;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type must be known at compile time"
