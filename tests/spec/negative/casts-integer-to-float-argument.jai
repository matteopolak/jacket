// An argument does not turn an integer variable into a float; only a binary operator does.
takes_float :: (v: float) -> float {
    return v;
}

main :: () {
    count := 3;
    takes_float(count);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "argument of type `s64` does not match parameter type `float32`"
