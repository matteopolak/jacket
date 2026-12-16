// Global data cannot hold a polymorphic struct.
#import "Basic";

Box :: struct(T: Type) {
    v: T;
}

p: Box;

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected a type, found a polymorphic struct"
