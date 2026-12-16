// The same declaration inserted twice into one scope declares its name twice.
main :: () {
    declare :: #code count := 1;

    #insert declare;
    #insert declare;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`count` is already declared in this scope"
