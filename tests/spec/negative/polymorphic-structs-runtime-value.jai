// A polymorphic struct is no runtime type until its parameters are given.
#import "Basic";

Box :: struct(T: Type) {
    v: T;
}

main :: () {
    b: Box;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected a type, found a polymorphic struct"
