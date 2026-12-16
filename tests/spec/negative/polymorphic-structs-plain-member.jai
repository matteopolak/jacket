// A struct without parameters cannot have a polymorphic data member.
#import "Basic";

S :: struct {
    x: $T;
}

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `T`"
