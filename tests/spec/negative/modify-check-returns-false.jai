// `#modify check(T)` of a `bool` procedure rejects the call when it returns false.
never :: (T: Type) -> bool {
    return false;
}

f :: (x: $T) #modify never(T) {
}

main :: () {
    f(1);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "#modify rejected the arguments"
