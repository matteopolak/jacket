// Instantiating a polymorphic struct supplies every parameter.
#import "Basic";

Box :: struct(A: int, B: int) {
    v: [A] int;
}

main :: () {
    b: Box(1);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "missing argument for parameter `B`"
