// A polymorphic struct has no size before its parameters are known.
#import "Basic";

Box :: struct(T: Type) {
    v: T;
}

main :: () {
    n := size_of(Box);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "has no size until every parameter is given"
