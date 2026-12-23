// A `return` in a macro owes the values its results have no names for.
nothing :: () -> int #expand {
    return;
}

main :: () {
    value := nothing();
}

// test.mode: "check-fail"
// test.diagnostic_contains: "missing return value"
