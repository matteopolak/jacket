main :: () {
    here := #scope_caller;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "#scope_caller is only valid as the default of a macro parameter"
