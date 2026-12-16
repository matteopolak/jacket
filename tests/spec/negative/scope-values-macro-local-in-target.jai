// Code inserted into a scope does not see the locals of the macro that inserts it.
into :: (where := #scope_caller) #expand {
    hidden := 1;
    #insert,scope(where) #code { hidden += 1; };
}

main :: () {
    into();
}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `hidden`"
