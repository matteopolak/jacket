#import "Basic";

Pair :: struct(T: Type) {
    a: T;
    b: T;
}

main :: () {
    p: Pair;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected a type, found a polymorphic struct"
