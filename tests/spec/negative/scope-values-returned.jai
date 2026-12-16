// A Scope cannot leave the code it came from: a procedure that returns one is rejected where it is called.
find :: () -> Scope {
    value := 1;
    return #scope_current;
}

main :: () {
    kept :: find();
}

// test.mode: "check-fail"
// test.diagnostic_contains: "a `Scope` exists only at compile time"
