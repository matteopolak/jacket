where :: (caller := #scope_caller) {}

main :: () {
    where();
}

// test.mode: "check-fail"
// test.diagnostic_contains: "a `Scope` parameter is only allowed on a macro"
