// A binary operator cannot take a polymorphic procedure as an operand.
#import "Basic";

f :: (a: $T) -> T {
    return a;
}

main :: () {
    x := f + 1;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type mismatch"
