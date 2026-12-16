// A baked argument must have the parameter's type.
#import "Basic";

multiplier :: (a: float, b: float) -> float {
    return a * b;
}

muller :: #bake_arguments multiplier(b = "hello");

main :: () {
    print("%\n", muller(2));
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type mismatch: expected `float32`, found `string`"
