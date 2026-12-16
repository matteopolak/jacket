#import "Basic";

helper :: () {
}

Holder :: struct {
    value: int;
    helper();
}

main :: () {
}

// test.mode: "check-fail"
// test.diagnostic_contains: "an expression cannot stand alone in a struct body"
