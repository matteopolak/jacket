// The braces of an `if` open a scope: a name declared inside is gone after it.
#import "Basic";

main :: () {
    if true {
        inside := 1;
    }

    print("%\n", inside);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `inside`"
