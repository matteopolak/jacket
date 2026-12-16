// A Code without braces declares its names in the scope it is inserted into, so inserting it twice
// into one scope declares the name twice.
#import "Basic";

main :: () {
    here :: #scope_current;
    declare :: #code count := 1;

    #insert,scope(here) declare;
    #insert,scope(here) declare;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`count` is already declared in this scope"
