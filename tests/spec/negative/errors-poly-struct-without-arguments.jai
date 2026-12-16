#import "Basic";

Box :: struct(T: Type) {
    value: T;
}

main :: () {
    b: Box;
    print("%\n", b.value);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected a type, found a polymorphic struct"
