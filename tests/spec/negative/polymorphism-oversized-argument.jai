// A polymorphic procedure takes unequal numeric sizes only when the smaller converts into the other's type.
#import "Basic";

widest :: (a: $T, b: T) -> T {
    return ifx a > b then a else b;
}

main :: () {
    small: s8 = 3;
    large: s64 = 7;
    widest(small, large);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "does not match parameter type `s8`"
