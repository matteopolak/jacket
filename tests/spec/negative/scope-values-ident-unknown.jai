// `#scope_ident` names a declaration that exists.
main :: () {
    where :: #scope_ident(missing);
    #insert,scope(where) #code {};
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`missing` is not declared in this scope or any scope enclosing it"
