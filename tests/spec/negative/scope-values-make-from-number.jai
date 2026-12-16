// `#scope_make` takes the Scope that is to be the parent.
main :: () {
    inner :: #scope_make(5);
    #insert,scope(inner) #code {};
}

// test.mode: "check-fail"
// test.diagnostic_contains: "this needs a `Scope`, but this is s64"
