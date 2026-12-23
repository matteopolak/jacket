// In a macro too, naming one result in a `return` does not supply a result that has no name.
few :: () -> (int, b: int) #expand {
    return b = 2;
}

main :: () {
    a, b := few();
}

// test.mode: "check-fail"
// test.diagnostic_contains: "missing return value 1 of 2"
