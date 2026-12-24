// A `return` writes each result once, whether by position or by name.
f :: () -> (a: int, b: int) #expand {
    return a = 1, 2;
}

main :: () {
    a, b := f();
}

// test.mode: "check-fail"
// test.diagnostic_contains: "return value 1 is given more than once"
