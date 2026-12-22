// A variable cannot take the name of a constant of the same scope.
main :: () {
    f :: 3;
    f := 5;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`f` is already declared in this scope"
