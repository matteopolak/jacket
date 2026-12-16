keep :: (caller := #scope_caller) #expand {
    saved := caller;
}

main :: () {
    keep();
}

// test.mode: "check-fail"
// test.diagnostic_contains: "a `Scope` exists only at compile time"
