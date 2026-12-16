// The target of `#insert,scope` is a Scope or a Code, not a number.
LIMIT :: 3;

main :: () {
    #insert,scope(LIMIT) #code {};
}

// test.mode: "check-fail"
// test.diagnostic_contains: "#insert,scope(...) needs a Code or a Scope value"
