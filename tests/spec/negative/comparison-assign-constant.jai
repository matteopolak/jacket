// Reassigning a constant is an error.
#import "Basic";

LIMIT :: 5;

main :: () {
    LIMIT = 6;
    print("%\n", LIMIT);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "cannot assign to constant `LIMIT`"
