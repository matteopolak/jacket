// The target of `#insert,scope` is a Scope or a Code; a variable is neither.
main :: () {
    target := 3;
    #insert,scope(target) #code {};
}

// test.mode: "check-fail"
// test.diagnostic_contains: "#insert,scope(...) needs a Code or a Scope value"
