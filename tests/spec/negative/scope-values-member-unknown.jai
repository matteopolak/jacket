peek :: (caller := #scope_caller) #expand {
    x := caller.missing;
}

main :: () {
    value := 1;
    peek();
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`missing` is not declared in the given `Scope` or any scope enclosing it"
