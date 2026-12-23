// A `return` in a macro cannot leave a result without a name unwritten.
few :: () -> (int, int) #expand {
    return 1;
}

main :: () {
    a, b := few();
}

// test.mode: "check-fail"
// test.diagnostic_contains: "missing return value 2 of 2"
